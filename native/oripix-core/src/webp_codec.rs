use core::mem::ManuallyDrop;

use webp::{BitstreamFeatures, Decoder, Encoder, PixelLayout, WebPConfig};

use crate::decoded::{DecodedFrame, has_meaningful_alpha, parse_metadata_policy};
use crate::types::{
    ColorTypeCode, CompressRequest, CompressResult, ImageFormat, MetadataPolicy, StatusCode,
    WebPOptions,
};
use crate::{is_cancelled, make_error_result, report_progress};

pub fn extract_webp_metadata(bytes: &[u8]) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return (None, None);
    }

    let mut icc: Option<Vec<u8>> = None;
    let mut exif: Option<Vec<u8>> = None;
    let mut offset = 12usize;

    while offset + 8 <= bytes.len() {
        let fourcc = &bytes[offset..offset + 4];
        let chunk_len = u32::from_le_bytes([
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]) as usize;

        let payload_start = offset + 8;
        let Some(payload_end) = payload_start.checked_add(chunk_len) else {
            break;
        };
        if payload_end > bytes.len() {
            break;
        }

        if fourcc == b"ICCP" && icc.is_none() && chunk_len > 0 {
            icc = Some(bytes[payload_start..payload_end].to_vec());
        } else if fourcc == b"EXIF" && exif.is_none() && chunk_len > 0 {
            exif = Some(bytes[payload_start..payload_end].to_vec());
        }

        let padded_len = chunk_len.saturating_add(chunk_len & 1);
        let Some(next) = payload_start.checked_add(padded_len) else {
            break;
        };
        offset = next;
    }

    (icc, exif)
}

fn write_riff_chunk(out: &mut Vec<u8>, fourcc: [u8; 4], payload: &[u8]) {
    out.extend_from_slice(&fourcc);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    if (payload.len() & 1) == 1 {
        out.push(0);
    }
}

pub fn inject_webp_metadata(
    webp_bytes: &[u8],
    width: u32,
    height: u32,
    has_alpha: bool,
    icc: Option<&[u8]>,
    exif: Option<&[u8]>,
    policy: MetadataPolicy,
) -> Vec<u8> {
    if policy == MetadataPolicy::StripAll {
        return webp_bytes.to_vec();
    }

    let want_icc = icc.filter(|b| !b.is_empty());
    let want_exif = match policy {
        MetadataPolicy::KeepAllSafe => exif.filter(|b| !b.is_empty()),
        _ => None,
    };

    if want_icc.is_none() && want_exif.is_none() {
        return webp_bytes.to_vec();
    }

    if webp_bytes.len() < 12 || &webp_bytes[0..4] != b"RIFF" || &webp_bytes[8..12] != b"WEBP" {
        return webp_bytes.to_vec();
    }

    let mut alph_chunk: Option<&[u8]> = None;
    let mut bitstream_chunks: Vec<([u8; 4], &[u8])> = Vec::new();
    let mut offset = 12usize;

    while offset + 8 <= webp_bytes.len() {
        let fourcc: [u8; 4] = match webp_bytes[offset..offset + 4].try_into() {
            Ok(cc) => cc,
            Err(_) => break,
        };
        let chunk_len = u32::from_le_bytes([
            webp_bytes[offset + 4],
            webp_bytes[offset + 5],
            webp_bytes[offset + 6],
            webp_bytes[offset + 7],
        ]) as usize;

        let payload_start = offset + 8;
        let Some(payload_end) = payload_start.checked_add(chunk_len) else {
            break;
        };
        if payload_end > webp_bytes.len() {
            break;
        }

        let payload = &webp_bytes[payload_start..payload_end];
        if &fourcc == b"ALPH" {
            alph_chunk = Some(payload);
        } else if &fourcc == b"VP8 " || &fourcc == b"VP8L" {
            bitstream_chunks.push((fourcc, payload));
        }

        let padded_len = chunk_len.saturating_add(chunk_len & 1);
        let Some(next) = payload_start.checked_add(padded_len) else {
            break;
        };
        offset = next;
    }

    if bitstream_chunks.is_empty() {
        return webp_bytes.to_vec();
    }

    let mut flags = 0u32;
    if want_icc.is_some() {
        flags |= 0x20;
    }
    if has_alpha || alph_chunk.is_some() {
        flags |= 0x10;
    }
    if want_exif.is_some() {
        flags |= 0x08;
    }

    let w_m1 = width.saturating_sub(1);
    let h_m1 = height.saturating_sub(1);
    let mut vp8x = [0u8; 10];
    vp8x[0..4].copy_from_slice(&flags.to_le_bytes());
    vp8x[4] = (w_m1 & 0xFF) as u8;
    vp8x[5] = ((w_m1 >> 8) & 0xFF) as u8;
    vp8x[6] = ((w_m1 >> 16) & 0xFF) as u8;
    vp8x[7] = (h_m1 & 0xFF) as u8;
    vp8x[8] = ((h_m1 >> 8) & 0xFF) as u8;
    vp8x[9] = ((h_m1 >> 16) & 0xFF) as u8;

    let mut out = Vec::with_capacity(
        webp_bytes.len()
            + 32
            + want_icc.map_or(0, |b| b.len() + 10)
            + want_exif.map_or(0, |b| b.len() + 10),
    );
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&[0u8; 4]);
    out.extend_from_slice(b"WEBP");

    write_riff_chunk(&mut out, *b"VP8X", &vp8x);
    if let Some(icc_bytes) = want_icc {
        write_riff_chunk(&mut out, *b"ICCP", icc_bytes);
    }
    if let Some(alph) = alph_chunk {
        write_riff_chunk(&mut out, *b"ALPH", alph);
    }
    for (cc, payload) in bitstream_chunks {
        write_riff_chunk(&mut out, cc, payload);
    }
    if let Some(exif_bytes) = want_exif {
        write_riff_chunk(&mut out, *b"EXIF", exif_bytes);
    }

    let riff_size = (out.len().saturating_sub(8)) as u32;
    out[4..8].copy_from_slice(&riff_size.to_le_bytes());
    out
}

pub fn is_animated_webp(bytes: &[u8]) -> bool {
    BitstreamFeatures::new(bytes).is_some_and(|f| f.has_animation())
}

pub fn decode_webp_to_frame(bytes: &[u8]) -> Result<DecodedFrame, String> {
    let features = BitstreamFeatures::new(bytes)
        .ok_or_else(|| "Invalid WebP bitstream header".to_string())?;
    if features.has_animation() {
        return Err("Animated WebP frame decoding is not supported".to_string());
    }

    let decoded = Decoder::new(bytes)
        .decode()
        .ok_or_else(|| "WebP decode failed".to_string())?;

    let width = decoded.width();
    let height = decoded.height();
    let raw = decoded.as_ref();

    let (rgba, orig_ct) = match decoded.layout() {
        PixelLayout::Rgba => (raw.to_vec(), ColorTypeCode::Rgba),
        PixelLayout::Rgb => {
            let mut out = Vec::with_capacity((width * height * 4) as usize);
            for px in raw.as_chunks::<3>().0 {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            (out, ColorTypeCode::Rgb)
        }
    };

    let (icc_profile, exif) = extract_webp_metadata(bytes);
    let has_alpha = has_meaningful_alpha(&rgba);
    Ok(DecodedFrame {
        width,
        height,
        rgba,
        has_alpha,
        original_color_type: orig_ct,
        icc_profile,
        exif,
    })
}

pub fn encode_frame_to_webp(
    frame: &DecodedFrame,
    opts: WebPOptions,
    policy: MetadataPolicy,
) -> Result<Vec<u8>, String> {
    let mut config = WebPConfig::new().map_err(|_| "Failed to initialize WebPConfig".to_string())?;
    config.lossless = if opts.lossless != 0 { 1 } else { 0 };
    config.quality = opts.quality.clamp(0.0, 100.0);
    config.method = i32::from(opts.method.min(6));
    config.alpha_compression = 1;

    let raw = if frame.has_alpha {
        let encoder = Encoder::from_rgba(&frame.rgba, frame.width, frame.height);
        let mem = encoder
            .encode_advanced(&config)
            .map_err(|e| format!("WebP RGBA encode failed: {e:?}"))?;
        mem.to_vec()
    } else {
        let mut rgb = Vec::with_capacity((frame.width * frame.height * 3) as usize);
        for px in frame.rgba.as_chunks::<4>().0 {
            rgb.extend_from_slice(&[px[0], px[1], px[2]]);
        }
        let encoder = Encoder::from_rgb(&rgb, frame.width, frame.height);
        let mem = encoder
            .encode_advanced(&config)
            .map_err(|e| format!("WebP RGB encode failed: {e:?}"))?;
        mem.to_vec()
    };

    Ok(inject_webp_metadata(
        &raw,
        frame.width,
        frame.height,
        frame.has_alpha,
        frame.icc_profile.as_deref(),
        frame.exif.as_deref(),
        policy,
    ))
}

pub fn compress_webp(input: &[u8], req: &CompressRequest) -> CompressResult {
    if is_cancelled(req) || report_progress(req, 0, 0) {
        return CompressResult {
            status: StatusCode::ErrCancelled as i32,
            detected_format: ImageFormat::WebP as u32,
            ..CompressResult::default()
        };
    }

    if is_animated_webp(input) {
        let (w, h) = BitstreamFeatures::new(input)
            .map(|f| (f.width(), f.height()))
            .unwrap_or((0, 0));
        return CompressResult {
            status: StatusCode::FallbackOriginal as i32,
            detected_format: ImageFormat::WebP as u32,
            width: w,
            height: h,
            original_color_type: ColorTypeCode::Rgba as u32,
            output_color_type: ColorTypeCode::Rgba as u32,
            ..CompressResult::default()
        };
    }

    let frame = match decode_webp_to_frame(input) {
        Ok(f) => f,
        Err(msg) => return make_error_result(StatusCode::ErrDecodeFailed, &msg),
    };

    if is_cancelled(req) || report_progress(req, 1, 35) {
        return CompressResult {
            status: StatusCode::ErrCancelled as i32,
            detected_format: ImageFormat::WebP as u32,
            ..CompressResult::default()
        };
    }

    let policy = parse_metadata_policy(req.metadata_policy);
    let output = match encode_frame_to_webp(&frame, req.options.webp, policy) {
        Ok(bytes) => bytes,
        Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
    };

    if is_cancelled(req) || report_progress(req, 4, 100) {
        return CompressResult {
            status: StatusCode::ErrCancelled as i32,
            detected_format: ImageFormat::WebP as u32,
            ..CompressResult::default()
        };
    }

    if req.fallback_if_larger != 0 && output.len() >= input.len() {
        return CompressResult {
            status: StatusCode::FallbackOriginal as i32,
            detected_format: ImageFormat::WebP as u32,
            width: frame.width,
            height: frame.height,
            original_color_type: frame.original_color_type as u32,
            output_color_type: frame.original_color_type as u32,
            ..CompressResult::default()
        };
    }

    let out_ct = if frame.has_alpha {
        ColorTypeCode::Rgba
    } else {
        ColorTypeCode::Rgb
    };

    let mut manual = ManuallyDrop::new(output);
    CompressResult {
        status: StatusCode::Ok as i32,
        detected_format: ImageFormat::WebP as u32,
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
        palette_colors: 0,
        ..CompressResult::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_frame(w: u32, h: u32, has_alpha: bool, icc: Option<Vec<u8>>, exif: Option<Vec<u8>>) -> DecodedFrame {
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let r = ((x * 255) / w.max(1)) as u8;
                let g = ((y * 255) / h.max(1)) as u8;
                let b = (((x + y) * 127) / (w + h).max(1)) as u8;
                let a = if has_alpha { ((x * 4 + 32) % 256) as u8 } else { 255 };
                rgba.extend_from_slice(&[r, g, b, a]);
            }
        }
        DecodedFrame {
            width: w,
            height: h,
            rgba,
            has_alpha,
            original_color_type: if has_alpha { ColorTypeCode::Rgba } else { ColorTypeCode::Rgb },
            icc_profile: icc,
            exif,
        }
    }

    #[test]
    fn webp_metadata_policies_preserve_and_strip_iccp_and_exif() {
        // Use odd byte lengths to verify RIFF 1-byte even-padding handling
        let icc_data = vec![0x11u8, 0x22, 0x33, 0x44, 0x55];
        let exif_data = b"Exif\0\0MM\x00*\x00\x00\x00\x08\x00\x00\x00\x00\x01".to_vec();
        assert_eq!(icc_data.len() % 2, 1);
        assert_eq!(exif_data.len() % 2, 1);

        let frame = sample_frame(48, 48, true, Some(icc_data.clone()), Some(exif_data.clone()));
        let opts = WebPOptions {
            lossless: 0,
            method: 2,
            _pad: [0; 2],
            quality: 80.0,
        };

        // 1. StripAll
        let stripped = encode_frame_to_webp(&frame, opts, MetadataPolicy::StripAll).unwrap();
        assert_eq!(extract_webp_metadata(&stripped), (None, None));
        assert!(decode_webp_to_frame(&stripped).is_ok());

        // 2. KeepColorProfile
        let color_only = encode_frame_to_webp(&frame, opts, MetadataPolicy::KeepColorProfile).unwrap();
        let (got_icc, got_exif) = extract_webp_metadata(&color_only);
        assert_eq!(got_icc.as_deref(), Some(icc_data.as_slice()));
        assert_eq!(got_exif, None);
        assert!(decode_webp_to_frame(&color_only).is_ok());

        // 3. KeepAllSafe
        let all_safe = encode_frame_to_webp(&frame, opts, MetadataPolicy::KeepAllSafe).unwrap();
        let (got_icc2, got_exif2) = extract_webp_metadata(&all_safe);
        assert_eq!(got_icc2.as_deref(), Some(icc_data.as_slice()));
        assert_eq!(got_exif2.as_deref(), Some(exif_data.as_slice()));
        let decoded = decode_webp_to_frame(&all_safe).unwrap();
        assert_eq!(decoded.width, 48);
        assert_eq!(decoded.height, 48);
        assert!(decoded.has_alpha);
    }
}
