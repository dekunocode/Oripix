pub mod decoded;
pub mod jpeg_codec;
pub mod perceptual;
pub mod png_codec;
pub mod smart;
pub mod target_size;
pub mod tiff_codec;
pub mod types;
pub mod webp_codec;

use core::mem::ManuallyDrop;
use core::ptr;
use types::{
    ABI_VERSION, CAP_BMP, CAP_GIF, CAP_JPEG, CAP_PNG, CAP_SMART_AUTO, CAP_TIFF, CAP_WEBP,
    CAP_WEBP_METADATA, ColorTypeCode, CompressRequest, CompressResult, DECISION_METRIC_COMPUTED,
    DecodedImageResult, ImageFormat, SMART_MODE_OFF, StatusCode,
};

pub fn abi_version() -> u32 {
    ABI_VERSION
}

pub fn capabilities() -> u32 {
    CAP_PNG
        | CAP_JPEG
        | CAP_WEBP
        | CAP_TIFF
        | CAP_BMP
        | CAP_GIF
        | CAP_SMART_AUTO
        | CAP_WEBP_METADATA
}

pub(crate) fn is_cancelled(req: &CompressRequest) -> bool {
    if req.cancel_flag.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees cancel_flag points to a valid pinned byte for the duration of the call.
    let flag = unsafe { ptr::read_volatile(req.cancel_flag) };
    flag != 0
}

pub(crate) fn report_progress(req: &CompressRequest, stage: u32, percent: u8) -> bool {
    if let Some(cb) = req.progress_cb {
        // SAFETY: Callback and user_data are supplied by the FFI caller with C ABI.
        let cancel = unsafe { cb(stage, percent, req.user_data) };
        return cancel != 0;
    }
    false
}

pub fn make_error_result(status: StatusCode, msg: &str) -> CompressResult {
    let bytes = msg.as_bytes().to_vec();
    let mut boxed = ManuallyDrop::new(bytes);
    CompressResult {
        status: status as i32,
        error_msg_ptr: boxed.as_mut_ptr(),
        error_msg_len: boxed.len(),
        error_msg_cap: boxed.capacity(),
        ..CompressResult::default()
    }
}

fn make_decoded_error(status: StatusCode, msg: &str) -> DecodedImageResult {
    let bytes = msg.as_bytes().to_vec();
    let mut boxed = ManuallyDrop::new(bytes);
    DecodedImageResult {
        status: status as i32,
        error_msg_ptr: boxed.as_mut_ptr(),
        error_msg_len: boxed.len(),
        error_msg_cap: boxed.capacity(),
        ..DecodedImageResult::default()
    }
}

fn parse_explicit_format(raw: u32) -> Option<ImageFormat> {
    match raw {
        x if x == ImageFormat::Png as u32 => Some(ImageFormat::Png),
        x if x == ImageFormat::Jpeg as u32 => Some(ImageFormat::Jpeg),
        x if x == ImageFormat::WebP as u32 => Some(ImageFormat::WebP),
        x if x == ImageFormat::Tiff as u32 => Some(ImageFormat::Tiff),
        x if x == ImageFormat::Bmp as u32 => Some(ImageFormat::Bmp),
        x if x == ImageFormat::Gif as u32 => Some(ImageFormat::Gif),
        _ => None,
    }
}

fn resolve_input_format(input: &[u8], requested: u32) -> Option<ImageFormat> {
    if requested == ImageFormat::Auto as u32 {
        decoded::detect_format_from_bytes(input)
    } else {
        parse_explicit_format(requested)
    }
}

pub fn compress_image(input: &[u8], req: &CompressRequest) -> CompressResult {
    if req.struct_size != size_of::<CompressRequest>() as u32 || req.abi_version != ABI_VERSION {
        return make_error_result(StatusCode::ErrAbiMismatch, "CompressRequest ABI mismatch");
    }

    if input.is_empty() {
        return make_error_result(StatusCode::ErrInvalidArg, "Input buffer is empty");
    }

    if is_cancelled(req) {
        return CompressResult {
            status: StatusCode::ErrCancelled as i32,
            ..CompressResult::default()
        };
    }

    let Some(in_fmt) = resolve_input_format(input, req.input_format) else {
        return make_error_result(
            StatusCode::ErrUnsupportedFormat,
            "Unsupported or unrecognized input image format",
        );
    };

    let out_fmt = if req.output_format == ImageFormat::Auto as u32 {
        match in_fmt {
            ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Tiff => in_fmt,
            ImageFormat::Bmp => ImageFormat::Png,
            ImageFormat::Gif => {
                if decoded::is_animated_gif(input) {
                    return CompressResult {
                        status: StatusCode::FallbackOriginal as i32,
                        detected_format: ImageFormat::Gif as u32,
                        ..CompressResult::default()
                    };
                }
                ImageFormat::Png
            }
            ImageFormat::Auto => unreachable!(),
        }
    } else if let Some(explicit) = parse_explicit_format(req.output_format) {
        match explicit {
            ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Tiff => {
                explicit
            }
            _ => {
                return make_error_result(
                    StatusCode::ErrUnsupportedFormat,
                    "Requested output format is only supported as an input format",
                );
            }
        }
    } else {
        return make_error_result(
            StatusCode::ErrUnsupportedFormat,
            "Unrecognized output image format",
        );
    };

    let mut result = if let Some(target_res) =
        target_size::compress_with_resize_or_target(input, in_fmt, out_fmt, req)
    {
        target_res
    } else if req.smart.mode != SMART_MODE_OFF {
        smart::compress_smart(input, in_fmt, out_fmt, req)
    } else {
        match (in_fmt, out_fmt) {
            (ImageFormat::Png, ImageFormat::Png) => png_codec::compress_png(input, req),
            (ImageFormat::Jpeg, ImageFormat::Jpeg) => jpeg_codec::compress_jpeg(input, req),
            (ImageFormat::WebP, ImageFormat::WebP) => webp_codec::compress_webp(input, req),
            (ImageFormat::Tiff, ImageFormat::Tiff) => tiff_codec::compress_tiff(input, req),
            _ => compress_cross_format(input, in_fmt, out_fmt, req),
        }
    };

    if req.smart.mode == SMART_MODE_OFF
        && req.smart.compute_metric != 0
        && (result.decision_flags & DECISION_METRIC_COMPUTED) == 0
    {
        attach_manual_metric(input, in_fmt, out_fmt, req, &mut result);
    }

    result
}

fn attach_manual_metric(
    input: &[u8],
    in_fmt: ImageFormat,
    out_fmt: ImageFormat,
    req: &CompressRequest,
    result: &mut CompressResult,
) {
    let status = result.status;
    let is_lossless_result = status == StatusCode::FallbackOriginal as i32
        || status == StatusCode::FallbackLossless as i32
        || (status == StatusCode::Ok as i32
            && (out_fmt == ImageFormat::Tiff
                || (out_fmt == ImageFormat::Png && req.options.png.lossy_enabled == 0)
                || (out_fmt == ImageFormat::WebP && req.options.webp.lossless != 0)));

    if is_lossless_result {
        result.achieved_ssim2 = 100.0;
        result.decision_flags |= DECISION_METRIC_COMPUTED;
        return;
    }

    if status != StatusCode::Ok as i32 || result.output_ptr.is_null() || result.output_len == 0 {
        return;
    }

    // SAFETY: output_ptr/output_len belong to result's live buffer owned by this crate.
    let out_slice = unsafe { core::slice::from_raw_parts(result.output_ptr, result.output_len) };
    if let (Ok(src_frame), Ok(dst_frame)) = (
        decoded::decode_to_rgba_frame(input, in_fmt),
        decoded::decode_to_rgba_frame(out_slice, out_fmt),
    ) && let Ok(score) = perceptual::compute_single_score(&src_frame, &dst_frame.rgba, true)
    {
        result.achieved_ssim2 = score;
        result.decision_flags |= DECISION_METRIC_COMPUTED;
    }
}

fn compress_cross_format(
    input: &[u8],
    in_fmt: ImageFormat,
    out_fmt: ImageFormat,
    req: &CompressRequest,
) -> CompressResult {
    if is_cancelled(req) || report_progress(req, 0, 0) {
        return CompressResult {
            status: StatusCode::ErrCancelled as i32,
            detected_format: out_fmt as u32,
            ..CompressResult::default()
        };
    }

    let frame = match decoded::decode_to_rgba_frame(input, in_fmt) {
        Ok(f) => f,
        Err(msg) => return make_error_result(StatusCode::ErrDecodeFailed, &msg),
    };

    if is_cancelled(req) || report_progress(req, 1, 35) {
        return CompressResult {
            status: StatusCode::ErrCancelled as i32,
            detected_format: out_fmt as u32,
            ..CompressResult::default()
        };
    }

    let policy = decoded::parse_metadata_policy(req.metadata_policy);

    let (output, out_ct, palette_colors) = match out_fmt {
        ImageFormat::Png => match png_codec::encode_frame_to_png(&frame, req) {
            Ok(tuple) => tuple,
            Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
        },
        ImageFormat::Jpeg => match jpeg_codec::encode_frame_to_jpeg(&frame, req.options.jpeg, policy) {
            Ok(bytes) => (bytes, ColorTypeCode::Rgb, 0),
            Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
        },
        ImageFormat::WebP => match webp_codec::encode_frame_to_webp(&frame, req.options.webp, policy) {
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
        ImageFormat::Tiff => match tiff_codec::encode_frame_to_tiff(&frame, req.options.tiff) {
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
                "Unsupported cross-format target",
            );
        }
    };

    if is_cancelled(req) || report_progress(req, 4, 100) {
        return CompressResult {
            status: StatusCode::ErrCancelled as i32,
            detected_format: out_fmt as u32,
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
        width: frame.width,
        height: frame.height,
        original_color_type: frame.original_color_type as u32,
        output_color_type: out_ct as u32,
        palette_colors,
        ..CompressResult::default()
    }
}

pub fn decode_image_rgba(input: &[u8]) -> DecodedImageResult {
    if input.is_empty() {
        return make_decoded_error(StatusCode::ErrInvalidArg, "Input buffer is empty");
    }

    let Some(fmt) = decoded::detect_format_from_bytes(input) else {
        return make_decoded_error(
            StatusCode::ErrUnsupportedFormat,
            "Unsupported or unrecognized image format",
        );
    };

    let frame = match decoded::decode_to_rgba_frame(input, fmt) {
        Ok(f) => f,
        Err(msg) => return make_decoded_error(StatusCode::ErrDecodeFailed, &msg),
    };

    let mut manual = ManuallyDrop::new(frame.rgba);
    DecodedImageResult {
        status: StatusCode::Ok as i32,
        detected_format: fmt as u32,
        width: frame.width,
        height: frame.height,
        rgba_ptr: manual.as_mut_ptr(),
        rgba_len: manual.len(),
        rgba_cap: manual.capacity(),
        error_msg_ptr: core::ptr::null_mut(),
        error_msg_len: 0,
        error_msg_cap: 0,
    }
}

/// Releases buffers allocated by `compress_image` or `make_error_result`.
///
/// # Safety
/// `result` must be a valid pointer to a `CompressResult` produced by this crate.
pub unsafe fn free_result_buffers(result: &mut CompressResult) {
    if !result.output_ptr.is_null() {
        // SAFETY: output_ptr/len/cap originated from ManuallyDrop<Vec<u8>> in this crate.
        unsafe {
            let _ = Vec::from_raw_parts(result.output_ptr, result.output_len, result.output_cap);
        }
        result.output_ptr = ptr::null_mut();
        result.output_len = 0;
        result.output_cap = 0;
    }

    if !result.error_msg_ptr.is_null() {
        // SAFETY: error_msg_ptr/len/cap originated from ManuallyDrop<Vec<u8>> in this crate.
        unsafe {
            let _ = Vec::from_raw_parts(
                result.error_msg_ptr,
                result.error_msg_len,
                result.error_msg_cap,
            );
        }
        result.error_msg_ptr = ptr::null_mut();
        result.error_msg_len = 0;
        result.error_msg_cap = 0;
    }
}

/// Releases buffers allocated by `decode_image_rgba`.
///
/// # Safety
/// `result` must be a valid pointer to a `DecodedImageResult` produced by this crate.
pub unsafe fn free_decoded_buffers(result: &mut DecodedImageResult) {
    if !result.rgba_ptr.is_null() {
        // SAFETY: rgba_ptr/len/cap originated from ManuallyDrop<Vec<u8>> in this crate.
        unsafe {
            let _ = Vec::from_raw_parts(result.rgba_ptr, result.rgba_len, result.rgba_cap);
        }
        result.rgba_ptr = ptr::null_mut();
        result.rgba_len = 0;
        result.rgba_cap = 0;
    }

    if !result.error_msg_ptr.is_null() {
        // SAFETY: error_msg_ptr/len/cap originated from ManuallyDrop<Vec<u8>> in this crate.
        unsafe {
            let _ = Vec::from_raw_parts(
                result.error_msg_ptr,
                result.error_msg_len,
                result.error_msg_cap,
            );
        }
        result.error_msg_ptr = ptr::null_mut();
        result.error_msg_len = 0;
        result.error_msg_cap = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use types::{AllFormatOptions, JpegOptions, PngOptions, SmartOptions, TiffOptions, WebPOptions};

    fn base_request() -> CompressRequest {
        CompressRequest {
            struct_size: size_of::<CompressRequest>() as u32,
            abi_version: ABI_VERSION,
            input_format: ImageFormat::Auto as u32,
            output_format: ImageFormat::Auto as u32,
            metadata_policy: 1,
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
                    quality: 80.0,
                    progressive: 1,
                    chroma_subsampling: 0,
                    optimize_coding: 1,
                    _pad: 0,
                },
                webp: WebPOptions {
                    lossless: 0,
                    method: 4,
                    _pad: [0; 2],
                    quality: 80.0,
                },
                tiff: TiffOptions {
                    compression: 0,
                    deflate_level: 6,
                    _pad: [0; 2],
                },
            },
            smart: SmartOptions::default(),
            cancel_flag: ptr::null(),
            progress_cb: None,
            user_data: ptr::null_mut(),
        }
    }

    fn sample_rgba_frame(w: u32, h: u32, with_alpha: bool) -> decoded::DecodedFrame {
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let r = ((x * 255) / w.max(1)) as u8;
                let g = ((y * 255) / h.max(1)) as u8;
                let b = ((x * 13 + y * 7) % 256) as u8;
                let a = if with_alpha { (((x + y) * 3) % 256).max(32) as u8 } else { 255 };
                rgba.extend_from_slice(&[r, g, b, a]);
            }
        }
        decoded::DecodedFrame {
            width: w,
            height: h,
            rgba,
            has_alpha: with_alpha,
            original_color_type: if with_alpha { ColorTypeCode::Rgba } else { ColorTypeCode::Rgb },
            icc_profile: None,
            exif: None,
        }
    }

    #[test]
    fn capabilities_include_all_phase2_formats() {
        let caps = capabilities();
        assert_ne!(caps & CAP_PNG, 0);
        assert_ne!(caps & CAP_JPEG, 0);
        assert_ne!(caps & CAP_WEBP, 0);
        assert_ne!(caps & CAP_TIFF, 0);
        assert_ne!(caps & CAP_BMP, 0);
        assert_ne!(caps & CAP_GIF, 0);
    }

    #[test]
    fn unsupported_bytes_return_err_unsupported_format() {
        let req = base_request();
        let mut res = compress_image(b"not an image", &req);
        assert_eq!(res.status, StatusCode::ErrUnsupportedFormat as i32);
        assert!(!res.error_msg_ptr.is_null());
        unsafe { free_result_buffers(&mut res) };
    }

    #[test]
    fn jpeg_recompresses_and_shrinks_high_quality_jpeg() {
        let frame = sample_rgba_frame(128, 128, false);
        let high_q = jpeg_codec::encode_frame_to_jpeg(
            &frame,
            JpegOptions {
                quality: 99.0,
                progressive: 0,
                chroma_subsampling: 2,
                optimize_coding: 0,
                _pad: 0,
            },
            types::MetadataPolicy::StripAll,
        )
        .unwrap();

        let req = base_request();
        let mut res = compress_image(&high_q, &req);
        assert_eq!(res.status, StatusCode::Ok as i32);
        assert_eq!(res.detected_format, ImageFormat::Jpeg as u32);
        assert_eq!(res.width, 128);
        assert_eq!(res.height, 128);
        assert!(res.output_len < high_q.len());
        unsafe { free_result_buffers(&mut res) };
    }

    #[test]
    fn webp_lossless_and_lossy_with_alpha_roundtrip() {
        let w = 128u32;
        let h = 128u32;
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let n = ((x.wrapping_mul(73856093) ^ y.wrapping_mul(19349663)) >> 16) & 0xFF;
                let r = ((x * 2 + n) % 256) as u8;
                let g = ((y * 2 + (n >> 1)) % 256) as u8;
                let b = ((x ^ y ^ n) % 256) as u8;
                let a = (128 + (n % 127)) as u8;
                rgba.extend_from_slice(&[r, g, b, a]);
            }
        }
        let frame = decoded::DecodedFrame {
            width: w,
            height: h,
            rgba,
            has_alpha: true,
            original_color_type: ColorTypeCode::Rgba,
            icc_profile: None,
            exif: None,
        };
        let lossless = webp_codec::encode_frame_to_webp(
            &frame,
            WebPOptions {
                lossless: 1,
                method: 4,
                _pad: [0; 2],
                quality: 100.0,
            },
            types::MetadataPolicy::StripAll,
        )
        .unwrap();

        let mut req = base_request();
        req.options.webp.quality = 75.0;
        let mut res = compress_image(&lossless, &req);
        assert_eq!(res.status, StatusCode::Ok as i32);
        assert_eq!(res.detected_format, ImageFormat::WebP as u32);
        assert!(res.output_len < lossless.len());
        unsafe { free_result_buffers(&mut res) };
    }

    #[test]
    fn tiff_deflate_and_multipage_roundtrip_and_decode_rgba() {
        let frame1 = sample_rgba_frame(64, 64, false);
        let frame2 = sample_rgba_frame(48, 48, true);

        let mut raw_tif = Cursor::new(Vec::new());
        {
            let mut enc = tiff::encoder::TiffEncoder::new(&mut raw_tif).unwrap();
            let rgb1: Vec<u8> = frame1.rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
            enc.write_image::<tiff::encoder::colortype::RGB8>(64, 64, &rgb1).unwrap();
            enc.write_image::<tiff::encoder::colortype::RGBA8>(48, 48, &frame2.rgba).unwrap();
        }
        let raw_bytes = raw_tif.into_inner();

        let req = base_request(); // Deflate TIFF
        let mut res = compress_image(&raw_bytes, &req);
        assert_eq!(res.status, StatusCode::Ok as i32);
        assert_eq!(res.detected_format, ImageFormat::Tiff as u32);
        assert!(res.output_len < raw_bytes.len());

        let out_slice = unsafe { core::slice::from_raw_parts(res.output_ptr, res.output_len) };
        let mut dec = tiff::decoder::Decoder::new(Cursor::new(out_slice)).unwrap();
        assert_eq!(dec.dimensions().unwrap(), (64, 64));
        assert!(dec.more_images());
        dec.next_image().unwrap();
        assert_eq!(dec.dimensions().unwrap(), (48, 48));

        let mut rgba_dec = decode_image_rgba(out_slice);
        assert_eq!(rgba_dec.status, StatusCode::Ok as i32);
        assert_eq!(rgba_dec.width, 64);
        assert_eq!(rgba_dec.height, 64);
        assert_eq!(rgba_dec.rgba_len, 64 * 64 * 4);
        unsafe {
            free_decoded_buffers(&mut rgba_dec);
            free_result_buffers(&mut res);
        }
    }

    #[test]
    fn bmp_auto_converts_to_png_and_cross_format_conversions_succeed() {
        let frame = sample_rgba_frame(64, 64, false);
        let mut bmp_buf = Cursor::new(Vec::new());
        let img = image::RgbaImage::from_raw(64, 64, frame.rgba).unwrap();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut bmp_buf, image::ImageFormat::Bmp)
            .unwrap();
        let bmp_bytes = bmp_buf.into_inner();

        let req = base_request();
        let mut res_png = compress_image(&bmp_bytes, &req);
        assert_eq!(res_png.status, StatusCode::Ok as i32);
        assert_eq!(res_png.detected_format, ImageFormat::Png as u32);
        assert!(res_png.output_len < bmp_bytes.len());

        let png_bytes = unsafe { core::slice::from_raw_parts(res_png.output_ptr, res_png.output_len) };

        let mut req_webp = base_request();
        req_webp.output_format = ImageFormat::WebP as u32;
        let mut res_webp = compress_image(png_bytes, &req_webp);
        assert_eq!(res_webp.status, StatusCode::Ok as i32);
        assert_eq!(res_webp.detected_format, ImageFormat::WebP as u32);

        let mut req_tiff = base_request();
        req_tiff.output_format = ImageFormat::Tiff as u32;
        req_tiff.options.tiff.compression = 1; // LZW
        let mut res_tiff = compress_image(png_bytes, &req_tiff);
        assert_eq!(res_tiff.status, StatusCode::Ok as i32);
        assert_eq!(res_tiff.detected_format, ImageFormat::Tiff as u32);

        unsafe {
            free_result_buffers(&mut res_tiff);
            free_result_buffers(&mut res_webp);
            free_result_buffers(&mut res_png);
        }
    }
}
