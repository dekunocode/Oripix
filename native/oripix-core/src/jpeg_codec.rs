use core::mem::ManuallyDrop;

use mozjpeg::{ColorSpace, Compress, Decompress, Marker};

use crate::decoded::{DecodedFrame, rgba_to_rgb_on_white};
use crate::types::{
    ColorTypeCode, CompressRequest, CompressResult, ImageFormat, JpegOptions, MetadataPolicy,
    StatusCode,
};
use crate::{is_cancelled, make_error_result, report_progress};

pub fn extract_jpeg_metadata(bytes: &[u8]) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let mut icc_chunks: Vec<(u8, u8, Vec<u8>)> = Vec::new();
    let mut exif: Option<Vec<u8>> = None;

    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return (None, None);
    }

    let mut i = 2usize;
    while i + 1 < bytes.len() {
        if bytes[i] != 0xFF {
            i += 1;
            continue;
        }
        while i < bytes.len() && bytes[i] == 0xFF {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }

        let marker = bytes[i];
        i += 1;

        // Standalone markers (TEM, RST0..7, SOI, EOI)
        if marker == 0x00 || marker == 0x01 || (0xD0..=0xD9).contains(&marker) {
            if marker == 0xD9 {
                break;
            }
            continue;
        }
        // Start of Scan -> compressed image payload begins
        if marker == 0xDA {
            break;
        }

        if i + 2 > bytes.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > bytes.len() {
            break;
        }
        let payload = &bytes[i + 2..i + seg_len];

        if marker == 0xE1 && exif.is_none() && payload.starts_with(b"Exif\0\0") {
            exif = Some(payload.to_vec());
        } else if marker == 0xE2 && payload.len() >= 14 && payload.starts_with(b"ICC_PROFILE\0") {
            let seq = payload[12];
            let count = payload[13];
            icc_chunks.push((seq, count, payload[14..].to_vec()));
        }

        i += seg_len;
    }

    let icc_profile = if !icc_chunks.is_empty() {
        icc_chunks.sort_by_key(|c| c.0);
        let mut merged = Vec::new();
        for (_, _, data) in icc_chunks {
            merged.extend_from_slice(&data);
        }
        if merged.is_empty() { None } else { Some(merged) }
    } else {
        None
    };

    (icc_profile, exif)
}

pub fn decode_jpeg_to_frame(bytes: &[u8]) -> Result<DecodedFrame, String> {
    let (icc_profile, exif) = extract_jpeg_metadata(bytes);

    let decompress = Decompress::new_mem(bytes)
        .map_err(|e| format!("JPEG header decode failed: {e}"))?;

    let orig_ct = match decompress.color_space() {
        ColorSpace::JCS_GRAYSCALE => ColorTypeCode::Grayscale,
        ColorSpace::JCS_CMYK | ColorSpace::JCS_YCCK => ColorTypeCode::Cmyk,
        _ => ColorTypeCode::Rgb,
    };

    let mut started = decompress
        .rgba()
        .map_err(|e| format!("JPEG decompress init failed: {e}"))?;
    let width = started.width() as u32;
    let height = started.height() as u32;
    let rgba: Vec<u8> = started
        .read_scanlines()
        .map_err(|e| format!("JPEG scanline decode failed: {e}"))?;
    started
        .finish()
        .map_err(|e| format!("JPEG finish decode failed: {e}"))?;

    Ok(DecodedFrame {
        width,
        height,
        rgba,
        has_alpha: false,
        original_color_type: orig_ct,
        icc_profile,
        exif,
    })
}

pub fn encode_frame_to_jpeg(
    frame: &DecodedFrame,
    opts: JpegOptions,
    policy: MetadataPolicy,
) -> Result<Vec<u8>, String> {
    let rgb = rgba_to_rgb_on_white(&frame.rgba);

    let mut comp = Compress::new(ColorSpace::JCS_RGB);
    comp.set_size(frame.width as usize, frame.height as usize);
    comp.set_quality(opts.quality.clamp(1.0, 100.0));
    comp.set_optimize_coding(opts.optimize_coding != 0);

    if opts.progressive != 0 {
        comp.set_progressive_mode();
        comp.set_optimize_scans(true);
    }

    match opts.chroma_subsampling {
        2 => comp.set_chroma_sampling_pixel_sizes((1, 1), (1, 1)), // 4:4:4
        1 => comp.set_chroma_sampling_pixel_sizes((2, 1), (2, 1)), // 4:2:2
        _ => comp.set_chroma_sampling_pixel_sizes((2, 2), (2, 2)), // 4:2:0
    }

    let mut started = comp
        .start_compress(Vec::new())
        .map_err(|e| format!("JPEG encode start failed: {e}"))?;

    match policy {
        MetadataPolicy::StripAll => {}
        MetadataPolicy::KeepColorProfile => {
            if let Some(icc) = &frame.icc_profile
                && !icc.is_empty()
            {
                started.write_icc_profile(icc);
            }
        }
        MetadataPolicy::KeepAllSafe => {
            if let Some(icc) = &frame.icc_profile
                && !icc.is_empty()
            {
                started.write_icc_profile(icc);
            }
            if let Some(exif) = &frame.exif
                && !exif.is_empty()
                && exif.len() <= 65533
            {
                started.write_marker(Marker::APP(1), exif);
            }
        }
    }

    started
        .write_scanlines(&rgb)
        .map_err(|e| format!("JPEG write scanlines failed: {e}"))?;

    started
        .finish()
        .map_err(|e| format!("JPEG finish encode failed: {e}"))
}

pub fn compress_jpeg(input: &[u8], req: &CompressRequest) -> CompressResult {
    if is_cancelled(req) || report_progress(req, 0, 0) {
        return CompressResult {
            status: StatusCode::ErrCancelled as i32,
            detected_format: ImageFormat::Jpeg as u32,
            ..CompressResult::default()
        };
    }

    let frame = match decode_jpeg_to_frame(input) {
        Ok(f) => f,
        Err(msg) => return make_error_result(StatusCode::ErrDecodeFailed, &msg),
    };

    if is_cancelled(req) || report_progress(req, 1, 35) {
        return CompressResult {
            status: StatusCode::ErrCancelled as i32,
            detected_format: ImageFormat::Jpeg as u32,
            ..CompressResult::default()
        };
    }

    let policy = crate::decoded::parse_metadata_policy(req.metadata_policy);
    let output = match encode_frame_to_jpeg(&frame, req.options.jpeg, policy) {
        Ok(bytes) => bytes,
        Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
    };

    if is_cancelled(req) || report_progress(req, 4, 100) {
        return CompressResult {
            status: StatusCode::ErrCancelled as i32,
            detected_format: ImageFormat::Jpeg as u32,
            ..CompressResult::default()
        };
    }

    if req.fallback_if_larger != 0 && output.len() >= input.len() {
        return CompressResult {
            status: StatusCode::FallbackOriginal as i32,
            detected_format: ImageFormat::Jpeg as u32,
            width: frame.width,
            height: frame.height,
            original_color_type: frame.original_color_type as u32,
            output_color_type: frame.original_color_type as u32,
            ..CompressResult::default()
        };
    }

    let mut manual = ManuallyDrop::new(output);
    CompressResult {
        status: StatusCode::Ok as i32,
        detected_format: ImageFormat::Jpeg as u32,
        output_ptr: manual.as_mut_ptr(),
        output_len: manual.len(),
        output_cap: manual.capacity(),
        error_msg_ptr: core::ptr::null_mut(),
        error_msg_len: 0,
        error_msg_cap: 0,
        width: frame.width,
        height: frame.height,
        original_color_type: frame.original_color_type as u32,
        output_color_type: ColorTypeCode::Rgb as u32,
        palette_colors: 0,
        ..CompressResult::default()
    }
}
