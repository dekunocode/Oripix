use core::mem::ManuallyDrop;

use crate::decoded::{DecodedFrame, decode_to_rgba_frame, is_animated_gif, parse_metadata_policy};
use crate::jpeg_codec::{decode_jpeg_to_frame, encode_frame_to_jpeg};
use crate::perceptual::{ImageAnalysis, PerceptualEvaluator, analyze_frame};
use crate::png_codec::{
    compress_png, encode_frame_to_png, encode_indexed_to_png_bytes, has_apng_actl,
    indexed_to_rgba, quantize_frame_rgba,
};
use crate::tiff_codec::{compress_tiff, encode_frame_to_tiff};
use crate::types::{
    ColorTypeCode, CompressRequest, CompressResult, DECISION_FAST_PREVIEW_ESTIMATE,
    DECISION_FORMAT_AUTO_SELECTED, DECISION_METRIC_COMPUTED,
    DECISION_PNG_FALLBACK_LOSSLESS_QUALITY, DECISION_PNG_LOW_COLORS_LOSSLESS,
    DECISION_SMART_USED, DECISION_TEXT_GUARD_APPLIED, DECISION_WEBP_CHOSE_LOSSLESS, ImageFormat,
    JpegOptions, MetadataPolicy, PngOptions, SMART_MODE_FAST_PREVIEW, StatusCode,
    TEXT_GUARD_FORCE_ON, TEXT_GUARD_OFF, WebPOptions,
};
use crate::webp_codec::{
    compress_webp, decode_webp_to_frame, encode_frame_to_webp, is_animated_webp,
};
use crate::{free_result_buffers, is_cancelled, make_error_result, report_progress};

fn make_cancelled(out_fmt: ImageFormat) -> CompressResult {
    CompressResult {
        status: StatusCode::ErrCancelled as i32,
        detected_format: out_fmt as u32,
        ..CompressResult::default()
    }
}

fn check_cancelled(req: &CompressRequest, stage: u32, percent: u8) -> bool {
    is_cancelled(req) || report_progress(req, stage, percent)
}

fn resolve_target_and_guard(req: &CompressRequest, analysis: ImageAnalysis) -> (f32, bool) {
    let target_raw = if req.smart.target_ssim2 <= 0.0 {
        83.0
    } else {
        req.smart.target_ssim2.clamp(50.0, 98.0)
    };

    let text_guard_active = match req.smart.text_guard {
        TEXT_GUARD_FORCE_ON => true,
        TEXT_GUARD_OFF => false,
        _ => analysis.is_ui_or_text_like,
    };

    let effective_target = if text_guard_active {
        (target_raw + 3.0).min(95.0)
    } else {
        target_raw
    };

    (effective_target, text_guard_active)
}

fn resolve_quality_bounds(req: &CompressRequest, effective_target: f32) -> (f32, f32) {
    let q_low = if req.smart.min_quality > 0.0 {
        req.smart.min_quality.clamp(10.0, 95.0)
    } else if effective_target >= 88.0 {
        76.0
    } else if effective_target >= 80.0 {
        62.0
    } else {
        48.0
    };

    let q_high = if req.smart.max_quality > 0.0 {
        req.smart.max_quality.clamp(q_low, 100.0)
    } else {
        95.0
    };

    (q_low, q_high)
}

#[allow(clippy::too_many_arguments)]
fn build_success_result(
    input_len: usize,
    output: Vec<u8>,
    same_format: bool,
    req: &CompressRequest,
    out_fmt: ImageFormat,
    width: u32,
    height: u32,
    original_ct: ColorTypeCode,
    output_ct: ColorTypeCode,
    palette_colors: u16,
    selected_colors: u16,
    achieved_ssim2: f32,
    selected_quality: f32,
    decision_flags: u32,
) -> CompressResult {
    if same_format && req.fallback_if_larger != 0 && output.len() >= input_len {
        return CompressResult {
            status: StatusCode::FallbackOriginal as i32,
            detected_format: out_fmt as u32,
            width,
            height,
            original_color_type: original_ct as u32,
            output_color_type: original_ct as u32,
            palette_colors,
            selected_colors,
            achieved_ssim2: 100.0,
            selected_quality,
            decision_flags: decision_flags | DECISION_METRIC_COMPUTED,
            ..CompressResult::default()
        };
    }

    let mut manual = ManuallyDrop::new(output);
    CompressResult {
        status: StatusCode::Ok as i32,
        detected_format: out_fmt as u32,
        output_ptr: manual.as_mut_ptr(),
        output_len: manual.len(),
        output_cap: manual.capacity(),
        error_msg_ptr: core::ptr::null_mut(),
        error_msg_len: 0,
        error_msg_cap: 0,
        width,
        height,
        original_color_type: original_ct as u32,
        output_color_type: output_ct as u32,
        palette_colors,
        selected_colors,
        achieved_ssim2,
        selected_quality,
        decision_flags: decision_flags | DECISION_METRIC_COMPUTED,
    }
}

pub fn compress_smart(
    input: &[u8],
    in_fmt: ImageFormat,
    out_fmt: ImageFormat,
    req: &CompressRequest,
) -> CompressResult {
    if check_cancelled(req, 0, 0) {
        return make_cancelled(out_fmt);
    }

    let fast_preview = req.smart.mode == SMART_MODE_FAST_PREVIEW;
    let fast_flag = if fast_preview {
        DECISION_FAST_PREVIEW_ESTIMATE
    } else {
        0
    };

    // Animated & lossless-only container short-circuits
    if in_fmt == ImageFormat::Gif && out_fmt == ImageFormat::Gif && is_animated_gif(input) {
        return CompressResult {
            status: StatusCode::FallbackOriginal as i32,
            detected_format: ImageFormat::Gif as u32,
            achieved_ssim2: 100.0,
            decision_flags: DECISION_SMART_USED | DECISION_METRIC_COMPUTED | fast_flag,
            ..CompressResult::default()
        };
    }

    if in_fmt == ImageFormat::WebP && out_fmt == ImageFormat::WebP && is_animated_webp(input) {
        let mut res = compress_webp(input, req);
        res.achieved_ssim2 = 100.0;
        res.decision_flags |= DECISION_SMART_USED | DECISION_METRIC_COMPUTED | fast_flag;
        return res;
    }

    if in_fmt == ImageFormat::Png && out_fmt == ImageFormat::Png && has_apng_actl(input) {
        let mut res = compress_png(input, req);
        if res.status == StatusCode::Ok as i32
            || res.status == StatusCode::FallbackLossless as i32
            || res.status == StatusCode::FallbackOriginal as i32
        {
            res.achieved_ssim2 = 100.0;
            res.decision_flags |= DECISION_SMART_USED | DECISION_METRIC_COMPUTED | fast_flag;
        }
        return res;
    }

    if out_fmt == ImageFormat::Tiff {
        if in_fmt == ImageFormat::Tiff {
            let mut res = compress_tiff(input, req);
            if res.status == StatusCode::Ok as i32
                || res.status == StatusCode::FallbackOriginal as i32
            {
                res.achieved_ssim2 = 100.0;
                res.decision_flags |= DECISION_SMART_USED | DECISION_METRIC_COMPUTED | fast_flag;
            }
            return res;
        }

        let frame = match decode_to_rgba_frame(input, in_fmt) {
            Ok(f) => f,
            Err(msg) => return make_error_result(StatusCode::ErrDecodeFailed, &msg),
        };
        if check_cancelled(req, 2, 50) {
            return make_cancelled(out_fmt);
        }
        let output = match encode_frame_to_tiff(&frame, req.options.tiff) {
            Ok(b) => b,
            Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
        };
        let out_ct = if frame.has_alpha {
            ColorTypeCode::Rgba
        } else {
            ColorTypeCode::Rgb
        };
        return build_success_result(
            input.len(),
            output,
            false,
            req,
            ImageFormat::Tiff,
            frame.width,
            frame.height,
            frame.original_color_type,
            out_ct,
            0,
            0,
            100.0,
            0.0,
            DECISION_SMART_USED | fast_flag,
        );
    }

    let frame = match decode_to_rgba_frame(input, in_fmt) {
        Ok(f) => f,
        Err(msg) => return make_error_result(StatusCode::ErrDecodeFailed, &msg),
    };

    if check_cancelled(req, 1, 15) {
        return make_cancelled(out_fmt);
    }

    compress_smart_frame(input, in_fmt, out_fmt, &frame, req, false)
}

pub(crate) fn compress_smart_frame(
    input: &[u8],
    in_fmt: ImageFormat,
    out_fmt: ImageFormat,
    frame: &DecodedFrame,
    req: &CompressRequest,
    resized: bool,
) -> CompressResult {
    let fast_preview = req.smart.mode == SMART_MODE_FAST_PREVIEW;
    let fast_flag = if fast_preview {
        DECISION_FAST_PREVIEW_ESTIMATE
    } else {
        0
    };

    let analysis = analyze_frame(frame);
    let (effective_target, text_guard_active) = resolve_target_and_guard(req, analysis);
    let mut base_flags = DECISION_SMART_USED | fast_flag;
    if text_guard_active {
        base_flags |= DECISION_TEXT_GUARD_APPLIED;
    }

    let policy = parse_metadata_policy(req.metadata_policy);
    let effective_in_fmt = if resized { ImageFormat::Auto } else { in_fmt };

    if req.smart.format_auto_select != 0 && req.output_format == ImageFormat::Auto as u32 {
        return compress_auto_select_format(
            input,
            effective_in_fmt,
            frame,
            req,
            policy,
            analysis,
            effective_target,
            text_guard_active,
            fast_preview,
            base_flags,
        );
    }

    match out_fmt {
        ImageFormat::Jpeg => compress_jpeg_smart(
            input,
            effective_in_fmt,
            frame,
            req,
            policy,
            effective_target,
            text_guard_active,
            fast_preview,
            base_flags,
        ),
        ImageFormat::WebP => compress_webp_smart(
            input,
            effective_in_fmt,
            frame,
            req,
            policy,
            analysis,
            effective_target,
            fast_preview,
            base_flags,
        ),
        ImageFormat::Png => compress_png_smart(
            input,
            effective_in_fmt,
            frame,
            req,
            policy,
            analysis,
            effective_target,
            fast_preview,
            base_flags,
        ),
        ImageFormat::Tiff => {
            let output = match encode_frame_to_tiff(frame, req.options.tiff) {
                Ok(b) => b,
                Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
            };
            let out_ct = if frame.has_alpha {
                ColorTypeCode::Rgba
            } else {
                ColorTypeCode::Rgb
            };
            build_success_result(
                input.len(),
                output,
                false,
                req,
                ImageFormat::Tiff,
                frame.width,
                frame.height,
                frame.original_color_type,
                out_ct,
                0,
                0,
                100.0,
                0.0,
                base_flags,
            )
        }
        _ => make_error_result(
            StatusCode::ErrUnsupportedFormat,
            "Unsupported smart optimization output format",
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn compress_auto_select_format(
    input: &[u8],
    in_fmt: ImageFormat,
    frame: &DecodedFrame,
    req: &CompressRequest,
    policy: MetadataPolicy,
    analysis: ImageAnalysis,
    effective_target: f32,
    text_guard_active: bool,
    fast_preview: bool,
    base_flags: u32,
) -> CompressResult {
    let candidates: [ImageFormat; 2] =
        if frame.has_alpha || analysis.unique_colors_capped <= 256 {
            [ImageFormat::WebP, ImageFormat::Png]
        } else {
            [ImageFormat::WebP, ImageFormat::Jpeg]
        };

    let mut best_res: Option<CompressResult> = None;
    let mut first_err: Option<CompressResult> = None;

    for cand_fmt in candidates {
        let trial_req = CompressRequest {
            struct_size: req.struct_size,
            abi_version: req.abi_version,
            input_format: req.input_format,
            output_format: cand_fmt as u32,
            metadata_policy: req.metadata_policy,
            fallback_if_larger: 0,
            _pad: req._pad,
            options: req.options,
            smart: req.smart,
            cancel_flag: req.cancel_flag,
            progress_cb: req.progress_cb,
            user_data: req.user_data,
        };

        let mut res = match cand_fmt {
            ImageFormat::Jpeg => compress_jpeg_smart(
                input,
                in_fmt,
                frame,
                &trial_req,
                policy,
                effective_target,
                text_guard_active,
                fast_preview,
                base_flags,
            ),
            ImageFormat::WebP => compress_webp_smart(
                input,
                in_fmt,
                frame,
                &trial_req,
                policy,
                analysis,
                effective_target,
                fast_preview,
                base_flags,
            ),
            ImageFormat::Png => compress_png_smart(
                input,
                in_fmt,
                frame,
                &trial_req,
                policy,
                analysis,
                effective_target,
                fast_preview,
                base_flags,
            ),
            _ => continue,
        };

        if res.status == StatusCode::ErrCancelled as i32 {
            if let Some(mut b) = best_res {
                unsafe { free_result_buffers(&mut b) };
            }
            if let Some(mut e) = first_err {
                unsafe { free_result_buffers(&mut e) };
            }
            return res;
        }

        let is_valid = (res.status == StatusCode::Ok as i32
            || res.status == StatusCode::FallbackLossless as i32)
            && !res.output_ptr.is_null()
            && res.output_len > 0;

        if is_valid {
            if best_res
                .as_ref()
                .is_none_or(|b| res.output_len < b.output_len)
            {
                if let Some(mut prev) = best_res.replace(res) {
                    unsafe { free_result_buffers(&mut prev) };
                }
            } else {
                unsafe { free_result_buffers(&mut res) };
            }
        } else if first_err.is_none() {
            first_err = Some(res);
        } else {
            unsafe { free_result_buffers(&mut res) };
        }
    }

    let Some(mut winner) = best_res else {
        return first_err.unwrap_or_else(|| {
            make_error_result(
                StatusCode::ErrEncodeFailed,
                "All auto-select format candidates failed",
            )
        });
    };

    if let Some(mut e) = first_err {
        unsafe { free_result_buffers(&mut e) };
    }

    if winner.detected_format == in_fmt as u32
        && req.fallback_if_larger != 0
        && winner.output_len >= input.len()
    {
        let width = winner.width;
        let height = winner.height;
        let orig_ct = winner.original_color_type;
        let flags = winner.decision_flags;
        unsafe { free_result_buffers(&mut winner) };
        return CompressResult {
            status: StatusCode::FallbackOriginal as i32,
            detected_format: in_fmt as u32,
            width,
            height,
            original_color_type: orig_ct,
            output_color_type: orig_ct,
            achieved_ssim2: 100.0,
            decision_flags: flags | DECISION_FORMAT_AUTO_SELECTED | DECISION_METRIC_COMPUTED,
            ..CompressResult::default()
        };
    }

    winner.decision_flags |= DECISION_FORMAT_AUTO_SELECTED;
    winner
}

struct JpegSearchOutcome {
    best: Option<(f32, f32)>,
    highest_tested: Option<(f32, f32)>,
}

fn eval_jpeg_candidate(
    frame: &DecodedFrame,
    evaluator: &PerceptualEvaluator,
    quality: f32,
    chroma: u8,
) -> Result<f32, CompressResult> {
    let trial_opts = JpegOptions {
        quality,
        progressive: 0,
        chroma_subsampling: chroma,
        optimize_coding: 0,
        _pad: 0,
    };
    let encoded = encode_frame_to_jpeg(frame, trial_opts, MetadataPolicy::StripAll)
        .map_err(|msg| make_error_result(StatusCode::ErrEncodeFailed, &msg))?;
    let decoded = decode_jpeg_to_frame(&encoded)
        .map_err(|msg| make_error_result(StatusCode::ErrDecodeFailed, &msg))?;
    evaluator
        .evaluate_rgba(&decoded.rgba)
        .map_err(|msg| make_error_result(StatusCode::ErrEncodeFailed, &msg))
}

#[allow(clippy::too_many_arguments)]
fn search_jpeg_quality(
    frame: &DecodedFrame,
    evaluator: &PerceptualEvaluator,
    req: &CompressRequest,
    chroma: u8,
    q_low_init: f32,
    q_high_init: f32,
    effective_target: f32,
    max_steps: usize,
) -> Result<JpegSearchOutcome, CompressResult> {
    let mut low = q_low_init;
    let mut high = q_high_init;
    let mut best: Option<(f32, f32)> = None;
    let mut highest_tested: Option<(f32, f32)> = None;

    for step in 0..max_steps {
        if low > high {
            break;
        }
        let pct = (20 + (step * 60 / max_steps.max(1))) as u8;
        if check_cancelled(req, 2, pct) {
            return Err(make_cancelled(ImageFormat::Jpeg));
        }

        let mid = ((low + high) * 0.5).round().clamp(10.0, 100.0);
        let score = eval_jpeg_candidate(frame, evaluator, mid, chroma)?;

        if highest_tested.is_none_or(|(hq, _)| mid > hq) {
            highest_tested = Some((mid, score));
        }

        if score >= effective_target {
            best = Some((mid, score));
            if mid <= low + 0.5 || (high - low) <= 1.5 {
                break;
            }
            high = mid - 1.0;
        } else {
            if mid >= high - 0.5 || (high - low) <= 1.5 {
                break;
            }
            low = mid + 1.0;
        }
    }

    Ok(JpegSearchOutcome {
        best,
        highest_tested,
    })
}

#[allow(clippy::too_many_arguments)]
fn compress_jpeg_smart(
    input: &[u8],
    in_fmt: ImageFormat,
    frame: &DecodedFrame,
    req: &CompressRequest,
    policy: MetadataPolicy,
    effective_target: f32,
    text_guard_active: bool,
    fast_preview: bool,
    base_flags: u32,
) -> CompressResult {
    let evaluator = match PerceptualEvaluator::new(frame, fast_preview) {
        Ok(ev) => ev,
        Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
    };

    let (q_low_init, q_high_init) = resolve_quality_bounds(req, effective_target);
    let initial_chroma = if text_guard_active {
        2
    } else {
        req.options.jpeg.chroma_subsampling
    };

    let max_steps = if fast_preview { 4usize } else { 6usize };
    let first = match search_jpeg_quality(
        frame,
        &evaluator,
        req,
        initial_chroma,
        q_low_init,
        q_high_init,
        effective_target,
        max_steps,
    ) {
        Ok(out) => out,
        Err(early) => return early,
    };

    let mut final_chroma = initial_chroma;
    let (best_q, best_score) = if let Some(b) = first.best {
        b
    } else {
        let initial_fallback = if let Some((hq, hs)) = first.highest_tested
            && (q_high_init - hq).abs() <= 0.5
        {
            (hq, hs)
        } else {
            match eval_jpeg_candidate(frame, &evaluator, q_high_init, initial_chroma) {
                Ok(score) => (q_high_init, score),
                Err(early) => return early,
            }
        };

        if initial_chroma < 2 {
            let promoted = match search_jpeg_quality(
                frame,
                &evaluator,
                req,
                2,
                q_low_init,
                q_high_init,
                effective_target,
                4,
            ) {
                Ok(out) => out,
                Err(early) => return early,
            };

            if let Some(b444) = promoted.best {
                final_chroma = 2;
                b444
            } else {
                let fallback_444 = if let Some((hq, hs)) = promoted.highest_tested
                    && (q_high_init - hq).abs() <= 0.5
                {
                    (hq, hs)
                } else {
                    match eval_jpeg_candidate(frame, &evaluator, q_high_init, 2) {
                        Ok(score) => (q_high_init, score),
                        Err(early) => return early,
                    }
                };
                if fallback_444.1 > initial_fallback.1 {
                    final_chroma = 2;
                    fallback_444
                } else {
                    initial_fallback
                }
            }
        } else {
            initial_fallback
        }
    };

    if check_cancelled(req, 3, 90) {
        return make_cancelled(ImageFormat::Jpeg);
    }

    let final_opts = JpegOptions {
        quality: best_q,
        progressive: if fast_preview {
            0
        } else {
            req.options.jpeg.progressive
        },
        chroma_subsampling: final_chroma,
        optimize_coding: if fast_preview { 0 } else { 1 },
        _pad: 0,
    };
    let output = match encode_frame_to_jpeg(frame, final_opts, policy) {
        Ok(b) => b,
        Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
    };

    if check_cancelled(req, 4, 100) {
        return make_cancelled(ImageFormat::Jpeg);
    }

    build_success_result(
        input.len(),
        output,
        in_fmt == ImageFormat::Jpeg,
        req,
        ImageFormat::Jpeg,
        frame.width,
        frame.height,
        frame.original_color_type,
        ColorTypeCode::Rgb,
        0,
        0,
        best_score,
        best_q,
        base_flags,
    )
}

#[allow(clippy::too_many_arguments)]
fn compress_webp_smart(
    input: &[u8],
    in_fmt: ImageFormat,
    frame: &DecodedFrame,
    req: &CompressRequest,
    policy: MetadataPolicy,
    analysis: ImageAnalysis,
    effective_target: f32,
    fast_preview: bool,
    base_flags: u32,
) -> CompressResult {
    let out_ct = if frame.has_alpha {
        ColorTypeCode::Rgba
    } else {
        ColorTypeCode::Rgb
    };

    if req.options.webp.lossless != 0 {
        let output = match encode_frame_to_webp(frame, req.options.webp, policy) {
            Ok(b) => b,
            Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
        };
        return build_success_result(
            input.len(),
            output,
            in_fmt == ImageFormat::WebP,
            req,
            ImageFormat::WebP,
            frame.width,
            frame.height,
            frame.original_color_type,
            out_ct,
            0,
            0,
            100.0,
            100.0,
            base_flags | DECISION_WEBP_CHOSE_LOSSLESS,
        );
    }

    let evaluator = match PerceptualEvaluator::new(frame, fast_preview) {
        Ok(ev) => ev,
        Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
    };

    let (q_low_init, q_high_init) = resolve_quality_bounds(req, effective_target);
    let max_steps = if fast_preview { 4usize } else { 6usize };
    let mut low = q_low_init;
    let mut high = q_high_init;
    let mut best: Option<(f32, f32)> = None;
    let mut highest_tested: Option<(f32, f32)> = None;

    for step in 0..max_steps {
        if low > high {
            break;
        }
        let pct = (20 + (step * 55 / max_steps.max(1))) as u8;
        if check_cancelled(req, 2, pct) {
            return make_cancelled(ImageFormat::WebP);
        }

        let mid = ((low + high) * 0.5).round().clamp(10.0, 100.0);
        let trial_opts = WebPOptions {
            lossless: 0,
            method: 2,
            _pad: [0; 2],
            quality: mid,
        };
        let encoded = match encode_frame_to_webp(frame, trial_opts, MetadataPolicy::StripAll) {
            Ok(b) => b,
            Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
        };
        let decoded = match decode_webp_to_frame(&encoded) {
            Ok(f) => f,
            Err(msg) => return make_error_result(StatusCode::ErrDecodeFailed, &msg),
        };
        let score = match evaluator.evaluate_rgba(&decoded.rgba) {
            Ok(s) => s,
            Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
        };

        if highest_tested.is_none_or(|(hq, _)| mid > hq) {
            highest_tested = Some((mid, score));
        }

        if score >= effective_target {
            best = Some((mid, score));
            if mid <= low + 0.5 || (high - low) <= 1.5 {
                break;
            }
            high = mid - 1.0;
        } else {
            if mid >= high - 0.5 || (high - low) <= 1.5 {
                break;
            }
            low = mid + 1.0;
        }
    }

    let (best_q, best_score) = if let Some(b) = best {
        b
    } else if let Some((hq, hs)) = highest_tested
        && (q_high_init - hq).abs() <= 0.5
    {
        (hq, hs)
    } else {
        let fallback_opts = WebPOptions {
            lossless: 0,
            method: 2,
            _pad: [0; 2],
            quality: q_high_init,
        };
        let encoded = match encode_frame_to_webp(frame, fallback_opts, MetadataPolicy::StripAll) {
            Ok(b) => b,
            Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
        };
        let decoded = match decode_webp_to_frame(&encoded) {
            Ok(f) => f,
            Err(msg) => return make_error_result(StatusCode::ErrDecodeFailed, &msg),
        };
        let score = match evaluator.evaluate_rgba(&decoded.rgba) {
            Ok(s) => s,
            Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
        };
        (q_high_init, score)
    };

    if check_cancelled(req, 3, 85) {
        return make_cancelled(ImageFormat::WebP);
    }

    let final_opts = WebPOptions {
        lossless: 0,
        method: if fast_preview {
            2
        } else {
            req.options.webp.method.min(6)
        },
        _pad: [0; 2],
        quality: best_q,
    };
    let mut final_bytes = match encode_frame_to_webp(frame, final_opts, policy) {
        Ok(b) => b,
        Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
    };
    let mut final_score = best_score;
    let mut final_q = best_q;
    let mut flags = base_flags;

    // For low-color or UI/text graphics in accurate mode, prefer lossless WebP if size is comparable (+10%)
    if !fast_preview && (analysis.unique_colors_capped <= 256 || analysis.is_ui_or_text_like) {
        let lossless_opts = WebPOptions {
            lossless: 1,
            method: 4,
            _pad: [0; 2],
            quality: 100.0,
        };
        if let Ok(lossless_bytes) = encode_frame_to_webp(frame, lossless_opts, policy)
            && lossless_bytes.len().saturating_mul(100) <= final_bytes.len().saturating_mul(110)
        {
            final_bytes = lossless_bytes;
            final_score = 100.0;
            final_q = 100.0;
            flags |= DECISION_WEBP_CHOSE_LOSSLESS;
        }
    }

    if check_cancelled(req, 4, 100) {
        return make_cancelled(ImageFormat::WebP);
    }

    build_success_result(
        input.len(),
        final_bytes,
        in_fmt == ImageFormat::WebP,
        req,
        ImageFormat::WebP,
        frame.width,
        frame.height,
        frame.original_color_type,
        out_ct,
        0,
        0,
        final_score,
        final_q,
        flags,
    )
}

fn run_lossless_png_path(
    input: &[u8],
    in_fmt: ImageFormat,
    frame: &DecodedFrame,
    req: &CompressRequest,
    fast_preview: bool,
    flags: u32,
) -> CompressResult {
    let mut lossless_req = CompressRequest {
        struct_size: req.struct_size,
        abi_version: req.abi_version,
        input_format: req.input_format,
        output_format: req.output_format,
        metadata_policy: req.metadata_policy,
        fallback_if_larger: req.fallback_if_larger,
        _pad: req._pad,
        options: req.options,
        smart: req.smart,
        cancel_flag: req.cancel_flag,
        progress_cb: req.progress_cb,
        user_data: req.user_data,
    };
    lossless_req.options.png.lossy_enabled = 0;
    if fast_preview {
        lossless_req.options.png.optimization_level =
            lossless_req.options.png.optimization_level.min(1);
        lossless_req.options.png.zopfli_enabled = 0;
    }

    if in_fmt == ImageFormat::Png {
        let mut res = compress_png(input, &lossless_req);
        if res.status == StatusCode::Ok as i32
            || res.status == StatusCode::FallbackLossless as i32
            || res.status == StatusCode::FallbackOriginal as i32
        {
            res.achieved_ssim2 = 100.0;
            res.decision_flags |= flags | DECISION_METRIC_COMPUTED;
        }
        res
    } else {
        let (output, out_ct, palette_colors) = match encode_frame_to_png(frame, &lossless_req) {
            Ok(tuple) => tuple,
            Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
        };
        build_success_result(
            input.len(),
            output,
            false,
            req,
            ImageFormat::Png,
            frame.width,
            frame.height,
            frame.original_color_type,
            out_ct,
            palette_colors,
            0,
            100.0,
            0.0,
            flags,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn compress_png_smart(
    input: &[u8],
    in_fmt: ImageFormat,
    frame: &DecodedFrame,
    req: &CompressRequest,
    policy: MetadataPolicy,
    analysis: ImageAnalysis,
    effective_target: f32,
    fast_preview: bool,
    base_flags: u32,
) -> CompressResult {
    let lossless_requested = req.options.png.lossy_enabled == 0;
    if lossless_requested {
        return run_lossless_png_path(input, in_fmt, frame, req, fast_preview, base_flags);
    }

    if analysis.unique_colors_capped <= 256 {
        return run_lossless_png_path(
            input,
            in_fmt,
            frame,
            req,
            fast_preview,
            base_flags | DECISION_PNG_LOW_COLORS_LOSSLESS,
        );
    }

    let evaluator = match PerceptualEvaluator::new(frame, fast_preview) {
        Ok(ev) => ev,
        Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
    };

    let width = frame.width as usize;
    let height = frame.height as usize;
    let dithering = req.options.png.dithering_level.clamp(0.0, 1.0);

    if check_cancelled(req, 2, 25) {
        return make_cancelled(ImageFormat::Png);
    }

    // Evaluate 256-color quantization first without running oxipng
    let (pal_256, idx_256) = match quantize_frame_rgba(&frame.rgba, width, height, 256, dithering) {
        Ok(res) => res,
        Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
    };
    let rgba_256 = indexed_to_rgba(&pal_256, &idx_256);
    let score_256 = match evaluator.evaluate_rgba(&rgba_256) {
        Ok(s) => s,
        Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
    };

    if score_256 < effective_target {
        return run_lossless_png_path(
            input,
            in_fmt,
            frame,
            req,
            fast_preview,
            base_flags | DECISION_PNG_FALLBACK_LOSSLESS_QUALITY,
        );
    }

    const CANDIDATES: [u16; 8] = [16, 32, 48, 64, 96, 128, 192, 256];
    let mut best_colors = 256u16;
    let mut best_score = score_256;
    let mut best_palette = pal_256;
    let mut best_indices = idx_256;

    // Binary search across indices 0..=6 (16..=192)
    let mut low = 0usize;
    let mut high = CANDIDATES.len() - 2; // 6
    let mut step = 0usize;
    while low <= high {
        let pct = (35 + (step * 15)).min(75) as u8;
        if check_cancelled(req, 2, pct) {
            return make_cancelled(ImageFormat::Png);
        }
        step += 1;

        let mid = (low + high) / 2;
        let cand_colors = CANDIDATES[mid];
        let (pal, idx) =
            match quantize_frame_rgba(&frame.rgba, width, height, cand_colors, dithering) {
                Ok(res) => res,
                Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
            };
        let rgba_cand = indexed_to_rgba(&pal, &idx);
        let score = match evaluator.evaluate_rgba(&rgba_cand) {
            Ok(s) => s,
            Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
        };

        if score >= effective_target {
            best_colors = cand_colors;
            best_score = score;
            best_palette = pal;
            best_indices = idx;
            if mid == 0 {
                break;
            }
            high = mid - 1;
        } else {
            low = mid + 1;
        }
    }

    if check_cancelled(req, 3, 85) {
        return make_cancelled(ImageFormat::Png);
    }

    let final_png_opts = if fast_preview {
        PngOptions {
            lossy_enabled: 1,
            optimization_level: 1,
            zopfli_enabled: 0,
            _pad0: 0,
            max_colors: best_colors,
            _pad1: 0,
            dithering_level: dithering,
        }
    } else {
        PngOptions {
            max_colors: best_colors,
            ..req.options.png
        }
    };

    let (output, out_ct, palette_colors) = match encode_indexed_to_png_bytes(
        frame.width,
        frame.height,
        best_palette,
        best_indices,
        final_png_opts,
        policy,
        (in_fmt == ImageFormat::Png).then_some(input),
        frame.icc_profile.as_deref(),
        frame.exif.as_deref(),
    ) {
        Ok(tuple) => tuple,
        Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
    };

    if check_cancelled(req, 4, 100) {
        return make_cancelled(ImageFormat::Png);
    }

    build_success_result(
        input.len(),
        output,
        in_fmt == ImageFormat::Png,
        req,
        ImageFormat::Png,
        frame.width,
        frame.height,
        frame.original_color_type,
        out_ct,
        palette_colors,
        best_colors,
        best_score,
        0.0,
        base_flags,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::free_result_buffers;
    use crate::types::{ABI_VERSION, AllFormatOptions, SmartOptions, TiffOptions};
    use core::ffi::c_void;
    use core::ptr;
    use png::{BitDepth as PngBitDepth, ColorType as PngColorType, Compression, Encoder};

    fn smart_request(out_fmt: ImageFormat, mode: u8, target_ssim2: f32) -> CompressRequest {
        CompressRequest {
            struct_size: size_of::<CompressRequest>() as u32,
            abi_version: ABI_VERSION,
            input_format: ImageFormat::Auto as u32,
            output_format: out_fmt as u32,
            metadata_policy: MetadataPolicy::KeepColorProfile as u32,
            fallback_if_larger: 1,
            _pad: [0; 3],
            options: AllFormatOptions {
                png: PngOptions {
                    lossy_enabled: 1,
                    optimization_level: 2,
                    zopfli_enabled: 0,
                    _pad0: 0,
                    max_colors: 256,
                    _pad1: 0,
                    dithering_level: 1.0,
                },
                jpeg: JpegOptions {
                    quality: 82.0,
                    progressive: 1,
                    chroma_subsampling: 0,
                    optimize_coding: 1,
                    _pad: 0,
                },
                webp: WebPOptions {
                    lossless: 0,
                    method: 4,
                    _pad: [0; 2],
                    quality: 82.0,
                },
                tiff: TiffOptions {
                    compression: 0,
                    deflate_level: 6,
                    _pad: [0; 2],
                },
            },
            smart: SmartOptions {
                mode,
                compute_metric: 1,
                text_guard: 0,
                format_auto_select: 0,
                target_ssim2,
                min_quality: 0.0,
                max_quality: 0.0,
                target_size_bytes: 0,
                max_long_edge: 0,
            },
            cancel_flag: ptr::null(),
            progress_cb: None,
            user_data: ptr::null_mut(),
        }
    }

    fn photo_like_frame(w: u32, h: u32) -> DecodedFrame {
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let fx = x as f32 / w.max(1) as f32;
                let fy = y as f32 / h.max(1) as f32;
                let wave = ((fx * 14.0).sin() * (fy * 11.0).cos() * 45.0) as i32;
                let r = (110 + (fx * 110.0) as i32 + wave).clamp(0, 255) as u8;
                let g = (90 + (fy * 120.0) as i32 - wave / 2).clamp(0, 255) as u8;
                let b = (130 + ((fx - fy) * 60.0) as i32 + wave / 3).clamp(0, 255) as u8;
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        DecodedFrame {
            width: w,
            height: h,
            rgba,
            has_alpha: false,
            original_color_type: ColorTypeCode::Rgb,
            icc_profile: None,
            exif: None,
        }
    }

    fn encode_png_from_rgba(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut enc = Encoder::new(&mut buf, w, h);
            enc.set_color(PngColorType::Rgba);
            enc.set_depth(PngBitDepth::Eight);
            enc.set_compression(Compression::Fast);
            let mut writer = enc.write_header().unwrap();
            writer.write_image_data(rgba).unwrap();
        }
        buf
    }

    #[test]
    fn smart_jpeg_achieves_target_and_shrinks_high_quality_jpeg() {
        let frame = photo_like_frame(128, 128);
        let high_q = encode_frame_to_jpeg(
            &frame,
            JpegOptions {
                quality: 99.0,
                progressive: 0,
                chroma_subsampling: 2,
                optimize_coding: 0,
                _pad: 0,
            },
            MetadataPolicy::StripAll,
        )
        .unwrap();

        let req = smart_request(ImageFormat::Auto, 2, 82.0);
        let mut res = crate::compress_image(&high_q, &req);
        assert_eq!(res.status, StatusCode::Ok as i32);
        assert_eq!(res.detected_format, ImageFormat::Jpeg as u32);
        assert!(res.output_len < high_q.len());
        assert!(res.selected_quality > 0.0 && res.selected_quality <= 95.0);
        assert_ne!(res.decision_flags & DECISION_SMART_USED, 0);
        assert_ne!(res.decision_flags & DECISION_METRIC_COMPUTED, 0);
        assert!(res.achieved_ssim2 >= 80.0, "got {}", res.achieved_ssim2);
        unsafe { free_result_buffers(&mut res) };
    }

    #[test]
    fn smart_webp_shrinks_and_chooses_lossless_for_low_color_ui() {
        let frame = photo_like_frame(96, 96);
        let high_webp = encode_frame_to_webp(
            &frame,
            WebPOptions {
                lossless: 1,
                method: 2,
                _pad: [0; 2],
                quality: 100.0,
            },
            MetadataPolicy::StripAll,
        )
        .unwrap();

        let req = smart_request(ImageFormat::Auto, 2, 82.0);
        let mut res = crate::compress_image(&high_webp, &req);
        assert_eq!(res.status, StatusCode::Ok as i32);
        assert_eq!(res.detected_format, ImageFormat::WebP as u32);
        assert!(res.output_len < high_webp.len());
        assert!(res.achieved_ssim2 >= 80.0);
        unsafe { free_result_buffers(&mut res) };

        // Low-color UI graphic -> should choose WebP Lossless automatically in Accurate mode
        let w = 96u32;
        let h = 96u32;
        let mut ui_rgba = vec![255u8; (w * h * 4) as usize];
        for y in 16..80 {
            for x in 16..80 {
                let i = ((y * w + x) * 4) as usize;
                ui_rgba[i] = if (x + y) % 16 < 8 { 20 } else { 230 };
                ui_rgba[i + 1] = 80;
                ui_rgba[i + 2] = 200;
            }
        }
        let ui_png = encode_png_from_rgba(w, h, &ui_rgba);
        let req_ui = smart_request(ImageFormat::WebP, 2, 85.0);
        let mut res_ui = crate::compress_image(&ui_png, &req_ui);
        assert_eq!(res_ui.status, StatusCode::Ok as i32);
        assert_ne!(res_ui.decision_flags & DECISION_WEBP_CHOSE_LOSSLESS, 0);
        assert!((res_ui.achieved_ssim2 - 100.0).abs() < 0.01);
        unsafe { free_result_buffers(&mut res_ui) };
    }

    #[test]
    fn smart_png_handles_low_color_lossless_and_quality_fallback() {
        // 1. Low-color PNG (<= 256 colors) -> direct lossless
        let w = 64u32;
        let h = 64u32;
        let mut low_rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let v = (((x / 8) + (y / 8)) * 16) as u8;
                low_rgba[i] = v;
                low_rgba[i + 1] = 255 - v;
                low_rgba[i + 2] = 128;
                low_rgba[i + 3] = 255;
            }
        }
        let low_png = encode_png_from_rgba(w, h, &low_rgba);
        let req_low = smart_request(ImageFormat::Auto, 2, 83.0);
        let mut res_low = crate::compress_image(&low_png, &req_low);
        assert!(
            res_low.status == StatusCode::Ok as i32
                || res_low.status == StatusCode::FallbackOriginal as i32
        );
        assert_ne!(res_low.decision_flags & DECISION_PNG_LOW_COLORS_LOSSLESS, 0);
        assert!((res_low.achieved_ssim2 - 100.0).abs() < 0.01);
        unsafe { free_result_buffers(&mut res_low) };

        // 2. High-color noisy photo-like PNG with strict target (96.0) -> falls back to lossless PNG
        let photo = photo_like_frame(96, 96);
        let photo_png = encode_png_from_rgba(96, 96, &photo.rgba);
        let req_strict = smart_request(ImageFormat::Auto, 2, 96.0);
        let mut res_strict = crate::compress_image(&photo_png, &req_strict);
        assert!(
            res_strict.status == StatusCode::Ok as i32
                || res_strict.status == StatusCode::FallbackOriginal as i32
        );
        assert_ne!(
            res_strict.decision_flags & DECISION_PNG_FALLBACK_LOSSLESS_QUALITY,
            0
        );
        unsafe { free_result_buffers(&mut res_strict) };

        // 3. ~300-color image (base palette + tiny +/-1..2 variations) -> quantizes cleanly to Indexed
        let mut grad_rgba = Vec::with_capacity(96 * 96 * 4);
        for y in 0..96u32 {
            for x in 0..96u32 {
                let band = (y / 8) as u8;
                let base_r = band.saturating_mul(20);
                let base_g = ((x / 12) as u8).saturating_mul(28);
                let base_b = 120u8;
                let jitter = if y < 64 { ((x % 4) * 2) as u8 } else { 0 };
                grad_rgba.extend_from_slice(&[
                    base_r.saturating_add(jitter),
                    base_g,
                    base_b,
                    255,
                ]);
            }
        }
        let grad_png = encode_png_from_rgba(96, 96, &grad_rgba);
        let req_bal = smart_request(ImageFormat::Auto, 2, 75.0);
        let mut res_bal = crate::compress_image(&grad_png, &req_bal);
        assert_eq!(res_bal.status, StatusCode::Ok as i32);
        assert_eq!(
            res_bal.output_color_type,
            ColorTypeCode::Indexed as u32,
            "status={}, flags={}, score={}, selected_colors={}",
            res_bal.status,
            res_bal.decision_flags,
            res_bal.achieved_ssim2,
            res_bal.selected_colors
        );
        assert!(res_bal.selected_colors >= 16 && res_bal.selected_colors <= 256);
        assert!(res_bal.achieved_ssim2 >= 75.0);
        unsafe { free_result_buffers(&mut res_bal) };
    }

    #[test]
    fn smart_search_respects_cancellation_callback() {
        unsafe extern "C" fn cancel_on_search(
            stage: u32,
            _percent: u8,
            _user_data: *mut c_void,
        ) -> u8 {
            if stage == 2 { 1 } else { 0 }
        }

        let frame = photo_like_frame(96, 96);
        let jpg = encode_frame_to_jpeg(
            &frame,
            JpegOptions {
                quality: 96.0,
                progressive: 0,
                chroma_subsampling: 2,
                optimize_coding: 0,
                _pad: 0,
            },
            MetadataPolicy::StripAll,
        )
        .unwrap();

        let mut req = smart_request(ImageFormat::Auto, 2, 83.0);
        req.progress_cb = Some(cancel_on_search);
        let mut res = crate::compress_image(&jpg, &req);
        assert_eq!(res.status, StatusCode::ErrCancelled as i32);
        unsafe { free_result_buffers(&mut res) };
    }

    #[test]
    fn smart_format_auto_select_picks_smallest_and_avoids_jpeg_for_alpha() {
        // 1. Opaque photo PNG -> auto-selects WebP or JPEG smaller than original PNG
        let photo = photo_like_frame(96, 96);
        let photo_png = encode_png_from_rgba(96, 96, &photo.rgba);
        let mut req_opaque = smart_request(ImageFormat::Auto, 2, 78.0);
        req_opaque.smart.format_auto_select = 1;
        let mut res_opaque = crate::compress_image(&photo_png, &req_opaque);
        assert_eq!(res_opaque.status, StatusCode::Ok as i32);
        assert_ne!(res_opaque.decision_flags & DECISION_FORMAT_AUTO_SELECTED, 0);
        assert!(
            res_opaque.detected_format == ImageFormat::WebP as u32
                || res_opaque.detected_format == ImageFormat::Jpeg as u32
        );
        assert!(res_opaque.output_len < photo_png.len());
        unsafe { free_result_buffers(&mut res_opaque) };

        // 2. Transparent RGBA PNG -> must NOT choose JPEG
        let mut alpha_rgba = photo.rgba;
        for (idx, px) in alpha_rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            px[3] = ((idx * 17) % 220 + 20) as u8;
        }
        let alpha_png = encode_png_from_rgba(96, 96, &alpha_rgba);
        let mut req_alpha = smart_request(ImageFormat::Auto, 2, 80.0);
        req_alpha.smart.format_auto_select = 1;
        let mut res_alpha = crate::compress_image(&alpha_png, &req_alpha);
        assert_eq!(res_alpha.status, StatusCode::Ok as i32);
        assert_ne!(res_alpha.decision_flags & DECISION_FORMAT_AUTO_SELECTED, 0);
        assert_ne!(res_alpha.detected_format, ImageFormat::Jpeg as u32);
        assert!(
            res_alpha.detected_format == ImageFormat::WebP as u32
                || res_alpha.detected_format == ImageFormat::Png as u32
        );
        unsafe { free_result_buffers(&mut res_alpha) };
    }
}
