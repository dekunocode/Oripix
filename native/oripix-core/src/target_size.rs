use core::mem::ManuallyDrop;

use crate::decoded::{
    DecodedFrame, decode_to_rgba_frame, has_meaningful_alpha, is_animated_gif,
    parse_metadata_policy,
};
use crate::jpeg_codec::{decode_jpeg_to_frame, encode_frame_to_jpeg};
use crate::perceptual::{analyze_frame, compute_single_score};
use crate::png_codec::{
    encode_frame_to_png, encode_indexed_to_png_bytes, has_apng_actl, quantize_frame_rgba,
};
use crate::smart;
use crate::tiff_codec::encode_frame_to_tiff;
use crate::types::{
    ColorTypeCode, CompressRequest, CompressResult, DECISION_FAST_PREVIEW_ESTIMATE,
    DECISION_FORMAT_AUTO_SELECTED, DECISION_METRIC_COMPUTED, DECISION_RESIZED,
    DECISION_SMART_USED, DECISION_TARGET_SIZE_UNREACHABLE, DECISION_TARGET_SIZE_USED, ImageFormat,
    JpegOptions, MetadataPolicy, PngOptions, SMART_MODE_FAST_PREVIEW, SMART_MODE_OFF, StatusCode,
    WebPOptions,
};
use crate::webp_codec::{decode_webp_to_frame, encode_frame_to_webp, is_animated_webp};
use crate::{is_cancelled, make_error_result, report_progress};

const MIN_QUALITY: u32 = 10;
const MAX_QUALITY: u32 = 96;

/// Computes aspect-ratio-preserving target dimensions when the longest edge exceeds `max_long_edge`.
/// Returns `None` if no resize is needed (or `max_long_edge == 0`).
pub fn compute_resized_dimensions(
    width: u32,
    height: u32,
    max_long_edge: u32,
) -> Option<(u32, u32)> {
    if max_long_edge == 0 || width == 0 || height == 0 {
        return None;
    }
    let long_edge = width.max(height);
    if long_edge <= max_long_edge {
        return None;
    }
    let (new_w, new_h) = if width >= height {
        let nw = max_long_edge;
        let nh = ((u64::from(height) * u64::from(max_long_edge) + u64::from(width) / 2)
            / u64::from(width))
        .max(1) as u32;
        (nw, nh)
    } else {
        let nh = max_long_edge;
        let nw = ((u64::from(width) * u64::from(max_long_edge) + u64::from(height) / 2)
            / u64::from(height))
        .max(1) as u32;
        (nw, nh)
    };
    Some((new_w, new_h))
}

/// Resizes `frame` with Lanczos3 if its long edge exceeds `max_long_edge`.
pub fn resize_frame_if_needed(
    frame: DecodedFrame,
    max_long_edge: u32,
) -> Result<(DecodedFrame, bool), String> {
    let Some((new_w, new_h)) = compute_resized_dimensions(frame.width, frame.height, max_long_edge)
    else {
        return Ok((frame, false));
    };

    let src_img = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba)
        .ok_or_else(|| "Invalid RGBA buffer dimensions for resize".to_string())?;
    let resized = image::imageops::resize(
        &src_img,
        new_w,
        new_h,
        image::imageops::FilterType::Lanczos3,
    );
    let rgba = resized.into_raw();
    let has_alpha = has_meaningful_alpha(&rgba);

    Ok((
        DecodedFrame {
            width: new_w,
            height: new_h,
            rgba,
            has_alpha,
            original_color_type: frame.original_color_type,
            icc_profile: frame.icc_profile,
            exif: frame.exif,
        },
        true,
    ))
}

fn check_cancelled(req: &CompressRequest, stage: u32, percent: u8) -> bool {
    is_cancelled(req) || report_progress(req, stage, percent)
}

fn make_cancelled(out_fmt: ImageFormat) -> CompressResult {
    CompressResult {
        status: StatusCode::ErrCancelled as i32,
        detected_format: out_fmt as u32,
        ..CompressResult::default()
    }
}

struct TargetCandidate {
    format: ImageFormat,
    bytes: Vec<u8>,
    output_color: ColorTypeCode,
    palette_colors: u16,
    selected_colors: u16,
    selected_quality: f32,
    unreachable: bool,
    ssim2: Option<f32>,
}

fn encode_jpeg_at(
    frame: &DecodedFrame,
    quality: u32,
    req: &CompressRequest,
    policy: MetadataPolicy,
    fast_preview: bool,
) -> Result<Vec<u8>, String> {
    let opts = JpegOptions {
        quality: quality as f32,
        progressive: if fast_preview {
            0
        } else {
            req.options.jpeg.progressive
        },
        chroma_subsampling: req.options.jpeg.chroma_subsampling,
        optimize_coding: if fast_preview { 0 } else { 1 },
        _pad: 0,
    };
    encode_frame_to_jpeg(frame, opts, policy)
}

fn search_jpeg_target_size(
    frame: &DecodedFrame,
    req: &CompressRequest,
    policy: MetadataPolicy,
    target_bytes: usize,
    fast_preview: bool,
) -> Result<TargetCandidate, CompressResult> {
    if check_cancelled(req, 2, 20) {
        return Err(make_cancelled(ImageFormat::Jpeg));
    }

    let max_bytes = encode_jpeg_at(frame, MAX_QUALITY, req, policy, fast_preview)
        .map_err(|msg| make_error_result(StatusCode::ErrEncodeFailed, &msg))?;
    if max_bytes.len() <= target_bytes {
        return Ok(TargetCandidate {
            format: ImageFormat::Jpeg,
            bytes: max_bytes,
            output_color: ColorTypeCode::Rgb,
            palette_colors: 0,
            selected_colors: 0,
            selected_quality: MAX_QUALITY as f32,
            unreachable: false,
            ssim2: None,
        });
    }

    if check_cancelled(req, 2, 30) {
        return Err(make_cancelled(ImageFormat::Jpeg));
    }

    let min_bytes = encode_jpeg_at(frame, MIN_QUALITY, req, policy, fast_preview)
        .map_err(|msg| make_error_result(StatusCode::ErrEncodeFailed, &msg))?;
    if min_bytes.len() > target_bytes {
        return Ok(TargetCandidate {
            format: ImageFormat::Jpeg,
            bytes: min_bytes,
            output_color: ColorTypeCode::Rgb,
            palette_colors: 0,
            selected_colors: 0,
            selected_quality: MIN_QUALITY as f32,
            unreachable: true,
            ssim2: None,
        });
    }

    let mut low = MIN_QUALITY + 1;
    let mut high = MAX_QUALITY - 1;
    let mut best_q = MIN_QUALITY;
    let mut best_bytes = min_bytes;
    let mut step = 0usize;

    while low <= high {
        let pct = (35 + step * 8).min(85) as u8;
        if check_cancelled(req, 2, pct) {
            return Err(make_cancelled(ImageFormat::Jpeg));
        }
        step += 1;
        let mid = low + (high - low) / 2;
        let bytes = encode_jpeg_at(frame, mid, req, policy, fast_preview)
            .map_err(|msg| make_error_result(StatusCode::ErrEncodeFailed, &msg))?;
        if bytes.len() <= target_bytes {
            best_q = mid;
            best_bytes = bytes;
            low = mid + 1;
        } else {
            if mid == 0 {
                break;
            }
            high = mid - 1;
        }
    }

    Ok(TargetCandidate {
        format: ImageFormat::Jpeg,
        bytes: best_bytes,
        output_color: ColorTypeCode::Rgb,
        palette_colors: 0,
        selected_colors: 0,
        selected_quality: best_q as f32,
        unreachable: false,
        ssim2: None,
    })
}

fn encode_webp_at(
    frame: &DecodedFrame,
    quality: u32,
    method: u8,
    policy: MetadataPolicy,
) -> Result<Vec<u8>, String> {
    let opts = WebPOptions {
        lossless: 0,
        method,
        _pad: [0; 2],
        quality: quality as f32,
    };
    encode_frame_to_webp(frame, opts, policy)
}

fn search_webp_target_size(
    frame: &DecodedFrame,
    req: &CompressRequest,
    policy: MetadataPolicy,
    target_bytes: usize,
    fast_preview: bool,
) -> Result<TargetCandidate, CompressResult> {
    let out_ct = if frame.has_alpha {
        ColorTypeCode::Rgba
    } else {
        ColorTypeCode::Rgb
    };
    let method = if fast_preview {
        2
    } else {
        req.options.webp.method.clamp(2, 4)
    };

    if check_cancelled(req, 2, 20) {
        return Err(make_cancelled(ImageFormat::WebP));
    }

    let max_bytes = encode_webp_at(frame, MAX_QUALITY, method, policy)
        .map_err(|msg| make_error_result(StatusCode::ErrEncodeFailed, &msg))?;
    if max_bytes.len() <= target_bytes {
        return Ok(TargetCandidate {
            format: ImageFormat::WebP,
            bytes: max_bytes,
            output_color: out_ct,
            palette_colors: 0,
            selected_colors: 0,
            selected_quality: MAX_QUALITY as f32,
            unreachable: false,
            ssim2: None,
        });
    }

    if check_cancelled(req, 2, 30) {
        return Err(make_cancelled(ImageFormat::WebP));
    }

    let min_bytes = encode_webp_at(frame, MIN_QUALITY, method, policy)
        .map_err(|msg| make_error_result(StatusCode::ErrEncodeFailed, &msg))?;
    if min_bytes.len() > target_bytes {
        return Ok(TargetCandidate {
            format: ImageFormat::WebP,
            bytes: min_bytes,
            output_color: out_ct,
            palette_colors: 0,
            selected_colors: 0,
            selected_quality: MIN_QUALITY as f32,
            unreachable: true,
            ssim2: None,
        });
    }

    let mut low = MIN_QUALITY + 1;
    let mut high = MAX_QUALITY - 1;
    let mut best_q = MIN_QUALITY;
    let mut best_bytes = min_bytes;
    let mut step = 0usize;

    while low <= high {
        let pct = (35 + step * 8).min(85) as u8;
        if check_cancelled(req, 2, pct) {
            return Err(make_cancelled(ImageFormat::WebP));
        }
        step += 1;
        let mid = low + (high - low) / 2;
        let bytes = encode_webp_at(frame, mid, method, policy)
            .map_err(|msg| make_error_result(StatusCode::ErrEncodeFailed, &msg))?;
        if bytes.len() <= target_bytes {
            best_q = mid;
            best_bytes = bytes;
            low = mid + 1;
        } else {
            if mid == 0 {
                break;
            }
            high = mid - 1;
        }
    }

    Ok(TargetCandidate {
        format: ImageFormat::WebP,
        bytes: best_bytes,
        output_color: out_ct,
        palette_colors: 0,
        selected_colors: 0,
        selected_quality: best_q as f32,
        unreachable: false,
        ssim2: None,
    })
}

fn search_png_target_size(
    frame: &DecodedFrame,
    req: &CompressRequest,
    policy: MetadataPolicy,
    target_bytes: usize,
    fast_preview: bool,
) -> Result<TargetCandidate, CompressResult> {
    const COLOR_STEPS: [u16; 8] = [16, 32, 48, 64, 96, 128, 192, 256];
    let dithering = req.options.png.dithering_level.clamp(0.0, 1.0);
    let opt_level = if fast_preview {
        1
    } else {
        req.options.png.optimization_level.clamp(1, 3)
    };

    let encode_colors = |colors: u16| -> Result<(Vec<u8>, ColorTypeCode, u16), String> {
        let (pal, idx) = quantize_frame_rgba(
            &frame.rgba,
            frame.width as usize,
            frame.height as usize,
            colors,
            dithering,
        )?;
        let png_opts = PngOptions {
            lossy_enabled: 1,
            optimization_level: opt_level,
            zopfli_enabled: 0,
            _pad0: 0,
            max_colors: colors,
            _pad1: 0,
            dithering_level: dithering,
        };
        encode_indexed_to_png_bytes(
            frame.width,
            frame.height,
            pal,
            idx,
            png_opts,
            policy,
            None,
            frame.icc_profile.as_deref(),
            frame.exif.as_deref(),
        )
    };

    if check_cancelled(req, 2, 25) {
        return Err(make_cancelled(ImageFormat::Png));
    }

    // If lossless-only or low-color (<=256 colors), try lossless PNG first to avoid unnecessary quantization
    let analysis = analyze_frame(frame);
    if req.options.png.lossy_enabled == 0 || analysis.unique_colors_capped <= 256 {
        let mut lossless_req = CompressRequest {
            struct_size: req.struct_size,
            abi_version: req.abi_version,
            input_format: req.input_format,
            output_format: ImageFormat::Png as u32,
            metadata_policy: req.metadata_policy,
            fallback_if_larger: 0,
            _pad: req._pad,
            options: req.options,
            smart: req.smart,
            cancel_flag: req.cancel_flag,
            progress_cb: req.progress_cb,
            user_data: req.user_data,
        };
        lossless_req.options.png.lossy_enabled = 0;
        lossless_req.options.png.optimization_level = opt_level;
        lossless_req.options.png.zopfli_enabled = 0;
        if let Ok((bytes, out_ct, pal)) = encode_frame_to_png(frame, &lossless_req)
            && (bytes.len() <= target_bytes || req.options.png.lossy_enabled == 0)
        {
            let unreachable = bytes.len() > target_bytes;
            return Ok(TargetCandidate {
                format: ImageFormat::Png,
                bytes,
                output_color: out_ct,
                palette_colors: pal,
                selected_colors: 0,
                selected_quality: 100.0,
                unreachable,
                ssim2: Some(100.0),
            });
        }
    }

    // Try highest palette (256 colors) first
    let (max_bytes, max_ct, max_pal) = encode_colors(256)
        .map_err(|msg| make_error_result(StatusCode::ErrEncodeFailed, &msg))?;
    if max_bytes.len() <= target_bytes {
        return Ok(TargetCandidate {
            format: ImageFormat::Png,
            bytes: max_bytes,
            output_color: max_ct,
            palette_colors: max_pal,
            selected_colors: 256,
            selected_quality: 0.0,
            unreachable: false,
            ssim2: None,
        });
    }

    if check_cancelled(req, 2, 40) {
        return Err(make_cancelled(ImageFormat::Png));
    }

    // Try lowest palette (16 colors) to detect unreachable early
    let (min_bytes, min_ct, min_pal) = encode_colors(COLOR_STEPS[0])
        .map_err(|msg| make_error_result(StatusCode::ErrEncodeFailed, &msg))?;
    if min_bytes.len() > target_bytes {
        return Ok(TargetCandidate {
            format: ImageFormat::Png,
            bytes: min_bytes,
            output_color: min_ct,
            palette_colors: min_pal,
            selected_colors: COLOR_STEPS[0],
            selected_quality: 0.0,
            unreachable: true,
            ssim2: None,
        });
    }

    let mut low = 1usize;
    let mut high = COLOR_STEPS.len() - 2;
    let mut best_colors = COLOR_STEPS[0];
    let mut best = (min_bytes, min_ct, min_pal);

    while low <= high {
        if check_cancelled(req, 2, 65) {
            return Err(make_cancelled(ImageFormat::Png));
        }
        let mid = low + (high - low) / 2;
        let c = COLOR_STEPS[mid];
        let res = encode_colors(c)
            .map_err(|msg| make_error_result(StatusCode::ErrEncodeFailed, &msg))?;
        if res.0.len() <= target_bytes {
            best_colors = c;
            best = res;
            low = mid + 1;
        } else {
            if mid == 0 {
                break;
            }
            high = mid - 1;
        }
    }

    Ok(TargetCandidate {
        format: ImageFormat::Png,
        bytes: best.0,
        output_color: best.1,
        palette_colors: best.2,
        selected_colors: best_colors,
        selected_quality: 0.0,
        unreachable: false,
        ssim2: None,
    })
}

fn evaluate_candidate_ssim2(
    frame: &DecodedFrame,
    cand: &TargetCandidate,
    fast_preview: bool,
) -> Option<f32> {
    let decoded = match cand.format {
        ImageFormat::Jpeg => decode_jpeg_to_frame(&cand.bytes).ok()?,
        ImageFormat::WebP => decode_webp_to_frame(&cand.bytes).ok()?,
        ImageFormat::Png => decode_to_rgba_frame(&cand.bytes, ImageFormat::Png).ok()?,
        ImageFormat::Tiff => return Some(100.0),
        _ => return None,
    };
    compute_single_score(frame, &decoded.rgba, fast_preview).ok()
}

/// Entry point when either `req.smart.target_size_bytes > 0` or `req.smart.max_long_edge > 0`.
pub fn compress_with_resize_or_target(
    input: &[u8],
    in_fmt: ImageFormat,
    out_fmt: ImageFormat,
    req: &CompressRequest,
) -> Option<CompressResult> {
    let target_bytes = req.smart.target_size_bytes as usize;
    let max_long_edge = req.smart.max_long_edge;

    if target_bytes == 0 && max_long_edge == 0 {
        return None;
    }

    if check_cancelled(req, 0, 0) {
        return Some(make_cancelled(out_fmt));
    }

    if (in_fmt == ImageFormat::Gif && out_fmt == ImageFormat::Gif && is_animated_gif(input))
        || (in_fmt == ImageFormat::WebP && out_fmt == ImageFormat::WebP && is_animated_webp(input))
        || (in_fmt == ImageFormat::Png && out_fmt == ImageFormat::Png && has_apng_actl(input))
    {
        return None;
    }

    let raw_frame = match decode_to_rgba_frame(input, in_fmt) {
        Ok(f) => f,
        Err(msg) => return Some(make_error_result(StatusCode::ErrDecodeFailed, &msg)),
    };

    if check_cancelled(req, 1, 12) {
        return Some(make_cancelled(out_fmt));
    }

    let (frame, resized) = match resize_frame_if_needed(raw_frame, max_long_edge) {
        Ok(res) => res,
        Err(msg) => return Some(make_error_result(StatusCode::ErrEncodeFailed, &msg)),
    };

    // Resize-only path (no target byte limit)
    if target_bytes == 0 {
        if !resized {
            // No resize needed and no target size -> let standard pipeline handle it directly
            return None;
        }
        return Some(encode_resized_without_target(
            input, in_fmt, out_fmt, &frame, req,
        ));
    }

    let fast_preview = req.smart.mode == SMART_MODE_FAST_PREVIEW;
    let policy = parse_metadata_policy(req.metadata_policy);

    let mut base_flags = DECISION_SMART_USED | DECISION_TARGET_SIZE_USED;
    if fast_preview {
        base_flags |= DECISION_FAST_PREVIEW_ESTIMATE;
    }
    if resized {
        base_flags |= DECISION_RESIZED;
    }

    let auto_select =
        req.smart.format_auto_select != 0 && req.output_format == ImageFormat::Auto as u32;

    let winner = if auto_select {
        base_flags |= DECISION_FORMAT_AUTO_SELECTED;
        let candidates: &[ImageFormat] = if frame.has_alpha {
            &[ImageFormat::WebP]
        } else {
            &[ImageFormat::WebP, ImageFormat::Jpeg]
        };

        let mut evaluated: Vec<TargetCandidate> = Vec::with_capacity(candidates.len());
        for &cand_fmt in candidates {
            let res = match cand_fmt {
                ImageFormat::WebP => {
                    search_webp_target_size(&frame, req, policy, target_bytes, fast_preview)
                }
                ImageFormat::Jpeg => {
                    search_jpeg_target_size(&frame, req, policy, target_bytes, fast_preview)
                }
                _ => continue,
            };
            match res {
                Ok(mut c) => {
                    if req.smart.compute_metric != 0 || candidates.len() > 1 {
                        c.ssim2 = evaluate_candidate_ssim2(&frame, &c, fast_preview);
                    }
                    evaluated.push(c);
                }
                Err(early) => {
                    if early.status == StatusCode::ErrCancelled as i32 {
                        return Some(early);
                    }
                }
            }
        }

        if evaluated.is_empty() {
            return Some(make_error_result(
                StatusCode::ErrEncodeFailed,
                "All target-size auto-select candidates failed",
            ));
        }

        // Prefer candidates that reached target; among reached prefer highest SSIM2 (tie: smaller size);
        // among unreachable prefer smallest output size.
        evaluated
            .into_iter()
            .min_by(|a, b| {
                a.unreachable.cmp(&b.unreachable).then_with(|| {
                    if !a.unreachable {
                        let sa = a.ssim2.unwrap_or(0.0);
                        let sb = b.ssim2.unwrap_or(0.0);
                        if (sa - sb).abs() > 0.5 {
                            sb.total_cmp(&sa)
                        } else {
                            a.bytes.len().cmp(&b.bytes.len())
                        }
                    } else {
                        a.bytes.len().cmp(&b.bytes.len())
                    }
                })
            })
            .unwrap()
    } else {
        let res = match out_fmt {
            ImageFormat::Jpeg => {
                search_jpeg_target_size(&frame, req, policy, target_bytes, fast_preview)
            }
            ImageFormat::WebP => {
                search_webp_target_size(&frame, req, policy, target_bytes, fast_preview)
            }
            ImageFormat::Png => {
                search_png_target_size(&frame, req, policy, target_bytes, fast_preview)
            }
            ImageFormat::Tiff => {
                let bytes = match encode_frame_to_tiff(&frame, req.options.tiff) {
                    Ok(b) => b,
                    Err(msg) => return Some(make_error_result(StatusCode::ErrEncodeFailed, &msg)),
                };
                let unreachable = bytes.len() > target_bytes;
                let out_ct = if frame.has_alpha {
                    ColorTypeCode::Rgba
                } else {
                    ColorTypeCode::Rgb
                };
                Ok(TargetCandidate {
                    format: ImageFormat::Tiff,
                    bytes,
                    output_color: out_ct,
                    palette_colors: 0,
                    selected_colors: 0,
                    selected_quality: 100.0,
                    unreachable,
                    ssim2: Some(100.0),
                })
            }
            _ => Err(make_error_result(
                StatusCode::ErrUnsupportedFormat,
                "Unsupported output format for target-size optimization",
            )),
        };

        let mut cand = match res {
            Ok(c) => c,
            Err(early) => return Some(early),
        };
        if req.smart.compute_metric != 0 && cand.ssim2.is_none() {
            cand.ssim2 = evaluate_candidate_ssim2(&frame, &cand, fast_preview);
        }
        cand
    };

    if check_cancelled(req, 4, 100) {
        return Some(make_cancelled(winner.format));
    }

    if winner.unreachable {
        base_flags |= DECISION_TARGET_SIZE_UNREACHABLE;
    }

    // If not resized, same format, original already fits within target, and output did not shrink -> keep original
    if !resized
        && winner.format == in_fmt
        && req.fallback_if_larger != 0
        && input.len() <= target_bytes
        && winner.bytes.len() >= input.len()
    {
        return Some(CompressResult {
            status: StatusCode::FallbackOriginal as i32,
            detected_format: in_fmt as u32,
            width: frame.width,
            height: frame.height,
            original_color_type: frame.original_color_type as u32,
            output_color_type: frame.original_color_type as u32,
            achieved_ssim2: 100.0,
            selected_quality: winner.selected_quality,
            decision_flags: base_flags | DECISION_METRIC_COMPUTED,
            ..CompressResult::default()
        });
    }

    let mut flags = base_flags;
    let achieved_ssim2 = if let Some(score) = winner.ssim2 {
        flags |= DECISION_METRIC_COMPUTED;
        score
    } else {
        0.0
    };

    let mut manual = ManuallyDrop::new(winner.bytes);
    Some(CompressResult {
        status: StatusCode::Ok as i32,
        detected_format: winner.format as u32,
        output_ptr: manual.as_mut_ptr(),
        output_len: manual.len(),
        output_cap: manual.capacity(),
        error_msg_ptr: core::ptr::null_mut(),
        error_msg_len: 0,
        error_msg_cap: 0,
        width: frame.width,
        height: frame.height,
        original_color_type: frame.original_color_type as u32,
        output_color_type: winner.output_color as u32,
        palette_colors: winner.palette_colors,
        selected_colors: winner.selected_colors,
        achieved_ssim2,
        selected_quality: winner.selected_quality,
        decision_flags: flags,
    })
}

fn encode_resized_without_target(
    input: &[u8],
    in_fmt: ImageFormat,
    out_fmt: ImageFormat,
    frame: &DecodedFrame,
    req: &CompressRequest,
) -> CompressResult {
    if req.smart.mode != SMART_MODE_OFF {
        let mut res = smart::compress_smart_frame(input, in_fmt, out_fmt, frame, req, true);
        res.decision_flags |= DECISION_RESIZED;
        return res;
    }

    let policy = parse_metadata_policy(req.metadata_policy);
    let (output, out_ct, palette_colors) = match out_fmt {
        ImageFormat::Png => match encode_frame_to_png(frame, req) {
            Ok(tuple) => tuple,
            Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
        },
        ImageFormat::Jpeg => match encode_frame_to_jpeg(frame, req.options.jpeg, policy) {
            Ok(bytes) => (bytes, ColorTypeCode::Rgb, 0),
            Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
        },
        ImageFormat::WebP => match encode_frame_to_webp(frame, req.options.webp, policy) {
            Ok(bytes) => (
                bytes,
                if frame.has_alpha {
                    ColorTypeCode::Rgba
                } else {
                    ColorTypeCode::Rgb
                },
                0,
            ),
            Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
        },
        ImageFormat::Tiff => match encode_frame_to_tiff(frame, req.options.tiff) {
            Ok(bytes) => (
                bytes,
                if frame.has_alpha {
                    ColorTypeCode::Rgba
                } else {
                    ColorTypeCode::Rgb
                },
                0,
            ),
            Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
        },
        _ => {
            return make_error_result(
                StatusCode::ErrUnsupportedFormat,
                "Unsupported output format for resize",
            );
        }
    };

    let mut flags = DECISION_RESIZED;
    let mut ssim2 = 0.0f32;
    if req.smart.compute_metric != 0
        && let Ok(dec) = decode_to_rgba_frame(&output, out_fmt)
        && let Ok(score) = compute_single_score(frame, &dec.rgba, true)
    {
        ssim2 = score;
        flags |= DECISION_METRIC_COMPUTED;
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
        width: frame.width,
        height: frame.height,
        original_color_type: frame.original_color_type as u32,
        output_color_type: out_ct as u32,
        palette_colors,
        selected_colors: 0,
        achieved_ssim2: ssim2,
        selected_quality: 0.0,
        decision_flags: flags,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::free_result_buffers;
    use crate::types::{ABI_VERSION, AllFormatOptions, SmartOptions, TiffOptions};
    use core::ptr;

    fn make_noisy_frame(w: u32, h: u32) -> DecodedFrame {
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let seed = x
                    .wrapping_mul(374_761_393)
                    .wrapping_add(y.wrapping_mul(668_265_263))
                    ^ 0x5BF0_3635;
                let mix = (seed ^ (seed >> 13)).wrapping_mul(1_274_126_177);
                let n = (mix >> 24) as u8;
                let r = (((x * 255) / w.max(1)) as u8).wrapping_add(n / 3);
                let g = (((y * 255) / h.max(1)) as u8).wrapping_add((n >> 1) / 3);
                let b = (n / 2).wrapping_add(((x ^ y) & 0x7F) as u8);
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

    fn base_target_req(out_fmt: ImageFormat, target_bytes: u32, max_long_edge: u32) -> CompressRequest {
        CompressRequest {
            struct_size: size_of::<CompressRequest>() as u32,
            abi_version: ABI_VERSION,
            input_format: ImageFormat::Auto as u32,
            output_format: out_fmt as u32,
            metadata_policy: MetadataPolicy::StripAll as u32,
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
                mode: 2,
                compute_metric: 1,
                text_guard: 0,
                format_auto_select: 0,
                target_ssim2: 83.0,
                min_quality: 0.0,
                max_quality: 0.0,
                target_size_bytes: target_bytes,
                max_long_edge,
            },
            cancel_flag: ptr::null(),
            progress_cb: None,
            user_data: ptr::null_mut(),
        }
    }

    #[test]
    fn compute_resized_dimensions_preserves_aspect_ratio() {
        assert_eq!(compute_resized_dimensions(1600, 1200, 1600), None);
        assert_eq!(compute_resized_dimensions(800, 600, 1600), None);
        assert_eq!(compute_resized_dimensions(3200, 2400, 1600), Some((1600, 1200)));
        assert_eq!(compute_resized_dimensions(1500, 3000, 1600), Some((800, 1600)));
        assert_eq!(compute_resized_dimensions(4000, 10, 1600), Some((1600, 4)));
        assert_eq!(compute_resized_dimensions(100, 100, 0), None);
    }

    #[test]
    fn target_size_binary_search_converges_for_webp_and_jpeg_and_resizes() {
        let frame = make_noisy_frame(640, 480);
        let raw_png = encode_frame_to_png(&frame, &base_target_req(ImageFormat::Png, 0, 0))
            .unwrap()
            .0;

        // WebP with resize to 320px long edge and 25 KB target
        let req_webp = base_target_req(ImageFormat::WebP, 25 * 1024, 320);
        let mut res_webp = crate::compress_image(&raw_png, &req_webp);
        assert_eq!(res_webp.status, StatusCode::Ok as i32);
        assert_eq!(res_webp.detected_format, ImageFormat::WebP as u32);
        assert_eq!(res_webp.width, 320);
        assert_eq!(res_webp.height, 240);
        assert!(res_webp.output_len <= 25 * 1024, "got {} bytes", res_webp.output_len);
        assert_ne!(res_webp.decision_flags & DECISION_TARGET_SIZE_USED, 0);
        assert_ne!(res_webp.decision_flags & DECISION_RESIZED, 0);
        assert_eq!(res_webp.decision_flags & DECISION_TARGET_SIZE_UNREACHABLE, 0);
        assert!(res_webp.selected_quality >= 10.0 && res_webp.selected_quality <= 96.0);
        unsafe { free_result_buffers(&mut res_webp) };

        // JPEG with 20 KB target (no resize)
        let req_jpg = base_target_req(ImageFormat::Jpeg, 20 * 1024, 0);
        let mut res_jpg = crate::compress_image(&raw_png, &req_jpg);
        assert_eq!(res_jpg.status, StatusCode::Ok as i32);
        assert_eq!(res_jpg.detected_format, ImageFormat::Jpeg as u32);
        assert_eq!(res_jpg.width, 640);
        assert_eq!(res_jpg.height, 480);
        assert!(res_jpg.output_len <= 20 * 1024, "got {} bytes", res_jpg.output_len);
        assert_eq!(res_jpg.decision_flags & DECISION_RESIZED, 0);
        assert_eq!(res_jpg.decision_flags & DECISION_TARGET_SIZE_UNREACHABLE, 0);
        unsafe { free_result_buffers(&mut res_jpg) };
    }

    #[test]
    fn unreachable_target_size_returns_minimum_result_with_flag() {
        let frame = make_noisy_frame(400, 300);
        let raw_png = encode_frame_to_png(&frame, &base_target_req(ImageFormat::Png, 0, 0))
            .unwrap()
            .0;

        // Impossible 500-byte budget on noisy 400x300 photo
        let req = base_target_req(ImageFormat::Jpeg, 500, 0);
        let mut res = crate::compress_image(&raw_png, &req);
        assert_eq!(res.status, StatusCode::Ok as i32);
        assert!(res.output_len > 500);
        assert_eq!(res.selected_quality, MIN_QUALITY as f32);
        assert_ne!(res.decision_flags & DECISION_TARGET_SIZE_USED, 0);
        assert_ne!(res.decision_flags & DECISION_TARGET_SIZE_UNREACHABLE, 0);
        unsafe { free_result_buffers(&mut res) };
    }

    #[test]
    fn auto_format_target_size_picks_webp_or_jpeg_within_budget() {
        let frame = make_noisy_frame(480, 360);
        let raw_png = encode_frame_to_png(&frame, &base_target_req(ImageFormat::Png, 0, 0))
            .unwrap()
            .0;

        let mut req = base_target_req(ImageFormat::Auto, 22 * 1024, 320);
        req.smart.format_auto_select = 1;
        let mut res = crate::compress_image(&raw_png, &req);
        assert_eq!(res.status, StatusCode::Ok as i32);
        assert!(
            res.detected_format == ImageFormat::WebP as u32
                || res.detected_format == ImageFormat::Jpeg as u32
        );
        assert!(res.output_len <= 22 * 1024);
        assert_ne!(res.decision_flags & DECISION_FORMAT_AUTO_SELECTED, 0);
        assert_ne!(res.decision_flags & DECISION_TARGET_SIZE_USED, 0);
        unsafe { free_result_buffers(&mut res) };
    }
}
