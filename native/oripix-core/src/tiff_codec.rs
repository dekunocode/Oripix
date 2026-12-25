use core::mem::ManuallyDrop;
use std::io::Cursor;

use tiff::ColorType as TiffColorType;
use tiff::decoder::{Decoder, DecodingResult, Limits};
use tiff::encoder::colortype::{RGB8, RGBA8};
use tiff::encoder::{Compression, DeflateLevel, Predictor, TiffEncoder};

use crate::decoded::{DecodedFrame, has_meaningful_alpha};
use crate::types::{
    ColorTypeCode, CompressRequest, CompressResult, ImageFormat, StatusCode, TiffOptions,
};
use crate::{is_cancelled, make_error_result, report_progress};

fn tiff_limits() -> Limits {
    let mut limits = Limits::default();
    limits.decoding_buffer_size = 512 * 1024 * 1024;
    limits.intermediate_buffer_size = 512 * 1024 * 1024;
    limits
}

fn map_tiff_compression(opts: TiffOptions) -> (Compression, Predictor) {
    match opts.compression {
        1 => (Compression::Lzw, Predictor::Horizontal),
        2 => (Compression::Packbits, Predictor::None),
        3 => (Compression::Uncompressed, Predictor::None),
        _ => {
            let level = match opts.deflate_level {
                0..=3 => DeflateLevel::Fast,
                8..=u8::MAX => DeflateLevel::Best,
                _ => DeflateLevel::Balanced,
            };
            (Compression::Deflate(level), Predictor::Horizontal)
        }
    }
}

fn decode_current_tiff_page(
    decoder: &mut Decoder<Cursor<&[u8]>>,
) -> Result<DecodedFrame, String> {
    let (width, height) = decoder
        .dimensions()
        .map_err(|e| format!("TIFF dimensions error: {e}"))?;
    let color_type = decoder
        .colortype()
        .map_err(|e| format!("TIFF colortype error: {e}"))?;
    let decoded = decoder
        .read_image()
        .map_err(|e| format!("TIFF decode error: {e}"))?;

    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| "TIFF dimensions overflow".to_string())?;

    let (orig_ct, rgba) = match (color_type, decoded) {
        (TiffColorType::RGBA(8), DecodingResult::U8(buf)) => {
            (ColorTypeCode::Rgba, ensure_len(buf, pixel_count * 4)?)
        }
        (TiffColorType::RGB(8), DecodingResult::U8(buf)) => {
            let src = ensure_slice(&buf, pixel_count * 3)?;
            let mut out = Vec::with_capacity(pixel_count * 4);
            for px in src.as_chunks::<3>().0 {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            (ColorTypeCode::Rgb, out)
        }
        (TiffColorType::Gray(8), DecodingResult::U8(buf)) => {
            let src = ensure_slice(&buf, pixel_count)?;
            let mut out = Vec::with_capacity(pixel_count * 4);
            for &y in src {
                out.extend_from_slice(&[y, y, y, 255]);
            }
            (ColorTypeCode::Grayscale, out)
        }
        (TiffColorType::GrayA(8), DecodingResult::U8(buf)) => {
            let src = ensure_slice(&buf, pixel_count * 2)?;
            let mut out = Vec::with_capacity(pixel_count * 4);
            for px in src.as_chunks::<2>().0 {
                out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
            (ColorTypeCode::GrayscaleAlpha, out)
        }
        (TiffColorType::CMYK(8), DecodingResult::U8(buf)) => {
            let src = ensure_slice(&buf, pixel_count * 4)?;
            let mut out = Vec::with_capacity(pixel_count * 4);
            for px in src.as_chunks::<4>().0 {
                let c = f32::from(px[0]) / 255.0;
                let m = f32::from(px[1]) / 255.0;
                let y = f32::from(px[2]) / 255.0;
                let k = f32::from(px[3]) / 255.0;
                let r = (255.0 * (1.0 - c) * (1.0 - k)).round().clamp(0.0, 255.0) as u8;
                let g = (255.0 * (1.0 - m) * (1.0 - k)).round().clamp(0.0, 255.0) as u8;
                let b = (255.0 * (1.0 - y) * (1.0 - k)).round().clamp(0.0, 255.0) as u8;
                out.extend_from_slice(&[r, g, b, 255]);
            }
            (ColorTypeCode::Cmyk, out)
        }
        (TiffColorType::RGBA(16), DecodingResult::U16(buf)) => {
            if buf.len() < pixel_count * 4 {
                return Err("Short 16-bit TIFF RGBA buffer".to_string());
            }
            let out: Vec<u8> = buf[..pixel_count * 4]
                .iter()
                .map(|&v| (v >> 8) as u8)
                .collect();
            (ColorTypeCode::Rgba, out)
        }
        (TiffColorType::RGB(16), DecodingResult::U16(buf)) => {
            if buf.len() < pixel_count * 3 {
                return Err("Short 16-bit TIFF RGB buffer".to_string());
            }
            let mut out = Vec::with_capacity(pixel_count * 4);
            for px in buf[..pixel_count * 3].as_chunks::<3>().0 {
                out.extend_from_slice(&[(px[0] >> 8) as u8, (px[1] >> 8) as u8, (px[2] >> 8) as u8, 255]);
            }
            (ColorTypeCode::Rgb, out)
        }
        (TiffColorType::Gray(16), DecodingResult::U16(buf)) => {
            if buf.len() < pixel_count {
                return Err("Short 16-bit TIFF Gray buffer".to_string());
            }
            let mut out = Vec::with_capacity(pixel_count * 4);
            for &v in &buf[..pixel_count] {
                let g = (v >> 8) as u8;
                out.extend_from_slice(&[g, g, g, 255]);
            }
            (ColorTypeCode::Grayscale, out)
        }
        (TiffColorType::GrayA(16), DecodingResult::U16(buf)) => {
            if buf.len() < pixel_count * 2 {
                return Err("Short 16-bit TIFF GrayA buffer".to_string());
            }
            let mut out = Vec::with_capacity(pixel_count * 4);
            for px in buf[..pixel_count * 2].as_chunks::<2>().0 {
                let g = (px[0] >> 8) as u8;
                let a = (px[1] >> 8) as u8;
                out.extend_from_slice(&[g, g, g, a]);
            }
            (ColorTypeCode::GrayscaleAlpha, out)
        }
        (other, _) => {
            return Err(format!("Unsupported TIFF color layout: {other:?}"));
        }
    };

    let has_alpha = has_meaningful_alpha(&rgba);
    Ok(DecodedFrame {
        width,
        height,
        rgba,
        has_alpha,
        original_color_type: orig_ct,
        icc_profile: None,
        exif: None,
    })
}

fn ensure_len(mut buf: Vec<u8>, expected: usize) -> Result<Vec<u8>, String> {
    if buf.len() < expected {
        return Err("Short TIFF pixel buffer".to_string());
    }
    buf.truncate(expected);
    Ok(buf)
}

fn ensure_slice(buf: &[u8], expected: usize) -> Result<&[u8], String> {
    if buf.len() < expected {
        return Err("Short TIFF pixel buffer".to_string());
    }
    Ok(&buf[..expected])
}

pub fn decode_tiff_first_frame(bytes: &[u8]) -> Result<DecodedFrame, String> {
    let mut decoder = Decoder::new(Cursor::new(bytes))
        .map_err(|e| format!("TIFF open error: {e}"))?
        .with_limits(tiff_limits());
    decode_current_tiff_page(&mut decoder)
}

fn write_tiff_page<W: std::io::Write + std::io::Seek>(
    encoder: &mut TiffEncoder<W>,
    frame: &DecodedFrame,
) -> Result<(), String> {
    if frame.has_alpha {
        encoder
            .write_image::<RGBA8>(frame.width, frame.height, &frame.rgba)
            .map_err(|e| format!("TIFF RGBA encode error: {e}"))
    } else {
        let mut rgb = Vec::with_capacity((frame.width * frame.height * 3) as usize);
        for px in frame.rgba.as_chunks::<4>().0 {
            rgb.extend_from_slice(&[px[0], px[1], px[2]]);
        }
        encoder
            .write_image::<RGB8>(frame.width, frame.height, &rgb)
            .map_err(|e| format!("TIFF RGB encode error: {e}"))
    }
}

pub fn encode_frame_to_tiff(frame: &DecodedFrame, opts: TiffOptions) -> Result<Vec<u8>, String> {
    let (compression, predictor) = map_tiff_compression(opts);
    let mut out = Cursor::new(Vec::new());
    {
        let mut encoder = TiffEncoder::new(&mut out)
            .map_err(|e| format!("TIFF encoder init error: {e}"))?
            .with_compression(compression)
            .with_predictor(predictor);
        if frame.has_alpha {
            encoder
                .write_image::<RGBA8>(frame.width, frame.height, &frame.rgba)
                .map_err(|e| format!("TIFF RGBA encode error: {e}"))?;
        } else {
            let mut rgb = Vec::with_capacity((frame.width * frame.height * 3) as usize);
            for px in frame.rgba.as_chunks::<4>().0 {
                rgb.extend_from_slice(&[px[0], px[1], px[2]]);
            }
            encoder
                .write_image::<RGB8>(frame.width, frame.height, &rgb)
                .map_err(|e| format!("TIFF RGB encode error: {e}"))?;
        }
    }
    Ok(out.into_inner())
}

pub fn compress_tiff(input: &[u8], req: &CompressRequest) -> CompressResult {
    if is_cancelled(req) || report_progress(req, 0, 0) {
        return CompressResult {
            status: StatusCode::ErrCancelled as i32,
            detected_format: ImageFormat::Tiff as u32,
            ..CompressResult::default()
        };
    }

    let mut decoder = match Decoder::new(Cursor::new(input)) {
        Ok(d) => d.with_limits(tiff_limits()),
        Err(e) => return make_error_result(StatusCode::ErrDecodeFailed, &format!("TIFF open error: {e}")),
    };

    let (compression, predictor) = map_tiff_compression(req.options.tiff);
    let mut out_cursor = Cursor::new(Vec::new());
    let mut encoder = match TiffEncoder::new(&mut out_cursor) {
        Ok(e) => e.with_compression(compression).with_predictor(predictor),
        Err(e) => return make_error_result(StatusCode::ErrEncodeFailed, &format!("TIFF encoder init error: {e}")),
    };

    let mut first_meta: Option<(u32, u32, ColorTypeCode, bool)> = None;
    let mut page_index = 0u32;

    loop {
        if is_cancelled(req) {
            return CompressResult {
                status: StatusCode::ErrCancelled as i32,
                detected_format: ImageFormat::Tiff as u32,
                ..CompressResult::default()
            };
        }

        let frame = match decode_current_tiff_page(&mut decoder) {
            Ok(f) => f,
            Err(msg) => return make_error_result(StatusCode::ErrDecodeFailed, &msg),
        };

        if first_meta.is_none() {
            first_meta = Some((
                frame.width,
                frame.height,
                frame.original_color_type,
                frame.has_alpha,
            ));
        }

        if let Err(msg) = write_tiff_page(&mut encoder, &frame) {
            return make_error_result(StatusCode::ErrEncodeFailed, &msg);
        }

        page_index += 1;
        let pct = (page_index * 20).min(85) as u8;
        if report_progress(req, 2, pct) {
            return CompressResult {
                status: StatusCode::ErrCancelled as i32,
                detected_format: ImageFormat::Tiff as u32,
                ..CompressResult::default()
            };
        }

        if !decoder.more_images() {
            break;
        }
        if let Err(e) = decoder.next_image() {
            return make_error_result(StatusCode::ErrDecodeFailed, &format!("TIFF next page error: {e}"));
        }
    }

    let _ = encoder;
    let output = out_cursor.into_inner();
    let (width, height, orig_ct, has_alpha) = first_meta.unwrap_or((0, 0, ColorTypeCode::Unknown, false));

    if report_progress(req, 4, 100) {
        return CompressResult {
            status: StatusCode::ErrCancelled as i32,
            detected_format: ImageFormat::Tiff as u32,
            ..CompressResult::default()
        };
    }

    if req.fallback_if_larger != 0 && output.len() >= input.len() {
        return CompressResult {
            status: StatusCode::FallbackOriginal as i32,
            detected_format: ImageFormat::Tiff as u32,
            width,
            height,
            original_color_type: orig_ct as u32,
            output_color_type: orig_ct as u32,
            ..CompressResult::default()
        };
    }

    let out_ct = if has_alpha {
        ColorTypeCode::Rgba
    } else {
        ColorTypeCode::Rgb
    };

    let mut manual = ManuallyDrop::new(output);
    CompressResult {
        status: StatusCode::Ok as i32,
        detected_format: ImageFormat::Tiff as u32,
        output_ptr: manual.as_mut_ptr(),
        output_len: manual.len(),
        output_cap: manual.capacity(),
        error_msg_ptr: core::ptr::null_mut(),
        error_msg_len: 0,
        error_msg_cap: 0,
        width,
        height,
        original_color_type: orig_ct as u32,
        output_color_type: out_ct as u32,
        palette_colors: 0,
        ..CompressResult::default()
    }
}
