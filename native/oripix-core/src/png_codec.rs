use core::mem::ManuallyDrop;
use std::io::Cursor;

use oxipng::{BitDepth, ColorType as OxiColorType, Deflater, IndexSet, Options as OxiOptions, RGBA8, RawImage, StripChunks, ZopfliOptions};
use png::{ColorType as PngColorType, Decoder, Limits, Transformations};

use crate::types::{
    ColorTypeCode, CompressRequest, CompressResult, ImageFormat, MetadataPolicy, PngOptions,
    StatusCode,
};
use crate::{is_cancelled, make_error_result, report_progress};

const PNG_SIGNATURE: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
const MAX_DECODE_LIMIT_BYTES: usize = 512 * 1024 * 1024;

const COLOR_PROFILE_CHUNKS: [[u8; 4]; 7] = [
    *b"iCCP", *b"sRGB", *b"gAMA", *b"cHRM", *b"cICP", *b"mDCv", *b"cLLi",
];
const SAFE_EXTRA_CHUNKS: [[u8; 4]; 2] = [*b"pHYs", *b"eXIf"];

struct RawPngChunk {
    name: [u8; 4],
    data: Vec<u8>,
}

struct ScannedPngInfo {
    has_actl: bool,
    color_chunks: Vec<RawPngChunk>,
    safe_extra_chunks: Vec<RawPngChunk>,
}

struct PngMetadataSummary {
    width: u32,
    height: u32,
    color_type: ColorTypeCode,
    palette_colors: u16,
}

pub fn is_png(bytes: &[u8]) -> bool {
    bytes.len() >= PNG_SIGNATURE.len() && bytes[..PNG_SIGNATURE.len()] == PNG_SIGNATURE
}

pub(crate) fn has_apng_actl(bytes: &[u8]) -> bool {
    scan_png_chunks(bytes).is_ok_and(|s| s.has_actl)
}

pub(crate) fn quantize_frame_rgba(
    rgba: &[u8],
    width: usize,
    height: usize,
    max_colors: u16,
    dithering_level: f32,
) -> Result<(Vec<RGBA8>, Vec<u8>), String> {
    let quant_image = quantizr::Image::new(rgba, width, height)
        .map_err(|e| format!("Quantizr image init failed: {e:?}"))?;

    let mut q_opts = quantizr::Options::default();
    let mc = i32::from(max_colors.clamp(2, 256));
    q_opts
        .set_max_colors(mc)
        .map_err(|e| format!("Quantizr max_colors invalid: {e:?}"))?;

    let mut q_res = quantizr::QuantizeResult::quantize(&quant_image, &q_opts);
    q_res
        .set_dithering_level(dithering_level.clamp(0.0, 1.0))
        .map_err(|e| format!("Quantizr dithering invalid: {e:?}"))?;

    let mut indices = vec![0u8; width * height];
    q_res
        .remap_image(&quant_image, &mut indices)
        .map_err(|e| format!("Quantizr remap failed: {e:?}"))?;

    let palette = q_res.get_palette();
    let palette_count = (palette.count as usize).min(256);
    let oxi_palette: Vec<RGBA8> = palette.entries[..palette_count]
        .iter()
        .map(|c| RGBA8::new(c.r, c.g, c.b, c.a))
        .collect();

    Ok((oxi_palette, indices))
}

pub(crate) fn indexed_to_rgba(palette: &[RGBA8], indices: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(indices.len() * 4);
    for &idx in indices {
        if let Some(c) = palette.get(idx as usize) {
            out.extend_from_slice(&[c.r, c.g, c.b, c.a]);
        } else {
            out.extend_from_slice(&[0, 0, 0, 0]);
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn encode_indexed_to_png_bytes(
    width: u32,
    height: u32,
    palette: Vec<RGBA8>,
    indices: Vec<u8>,
    png_opts: PngOptions,
    policy: MetadataPolicy,
    source_png_bytes: Option<&[u8]>,
    frame_icc: Option<&[u8]>,
    frame_exif: Option<&[u8]>,
) -> Result<(Vec<u8>, ColorTypeCode, u16), String> {
    let mut raw_image = RawImage::new(
        width,
        height,
        OxiColorType::Indexed { palette },
        BitDepth::Eight,
        indices,
    )
    .map_err(|e| format!("OxiPNG RawImage init failed: {e}"))?;

    if let Some(src_bytes) = source_png_bytes {
        let scanned = scan_png_chunks(src_bytes)?;
        match policy {
            MetadataPolicy::StripAll => {}
            MetadataPolicy::KeepColorProfile => {
                for chunk in scanned.color_chunks {
                    raw_image.add_png_chunk(chunk.name, chunk.data);
                }
            }
            MetadataPolicy::KeepAllSafe => {
                for chunk in scanned.color_chunks {
                    raw_image.add_png_chunk(chunk.name, chunk.data);
                }
                for chunk in scanned.safe_extra_chunks {
                    raw_image.add_png_chunk(chunk.name, chunk.data);
                }
            }
        }
    } else {
        if matches!(policy, MetadataPolicy::KeepColorProfile | MetadataPolicy::KeepAllSafe)
            && let Some(icc) = frame_icc
            && !icc.is_empty()
        {
            raw_image.add_icc_profile(icc);
        }
        if matches!(policy, MetadataPolicy::KeepAllSafe)
            && let Some(exif) = frame_exif
            && !exif.is_empty()
        {
            raw_image.add_png_chunk(*b"eXIf", exif.to_vec());
        }
    }

    let oxi_opts = build_oxipng_options(png_opts, policy, true, true);
    let optimized = raw_image
        .create_optimized_png(&oxi_opts)
        .map_err(|e| format!("OxiPNG encode failed: {e}"))?;

    let summary = read_png_summary(&optimized).unwrap_or(PngMetadataSummary {
        width,
        height,
        color_type: ColorTypeCode::Indexed,
        palette_colors: 0,
    });

    Ok((optimized, summary.color_type, summary.palette_colors))
}

fn map_png_color_type(ct: PngColorType) -> ColorTypeCode {
    match ct {
        PngColorType::Grayscale => ColorTypeCode::Grayscale,
        PngColorType::Rgb => ColorTypeCode::Rgb,
        PngColorType::Indexed => ColorTypeCode::Indexed,
        PngColorType::GrayscaleAlpha => ColorTypeCode::GrayscaleAlpha,
        PngColorType::Rgba => ColorTypeCode::Rgba,
    }
}

fn parse_metadata_policy(raw: u32) -> MetadataPolicy {
    match raw {
        0 => MetadataPolicy::StripAll,
        2 => MetadataPolicy::KeepAllSafe,
        _ => MetadataPolicy::KeepColorProfile,
    }
}

fn scan_png_chunks(bytes: &[u8]) -> Result<ScannedPngInfo, String> {
    if !is_png(bytes) {
        return Err("Invalid PNG signature".to_string());
    }

    let mut has_actl = false;
    let mut color_chunks = Vec::new();
    let mut safe_extra_chunks = Vec::new();
    let mut offset = PNG_SIGNATURE.len();

    while offset < bytes.len() {
        if offset + 12 > bytes.len() {
            return Err("Truncated PNG chunk header".to_string());
        }

        let len = u32::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;

        let name: [u8; 4] = bytes[offset + 4..offset + 8]
            .try_into()
            .map_err(|_| "Invalid chunk name".to_string())?;

        let data_start = offset + 8;
        let data_end = data_start
            .checked_add(len)
            .ok_or_else(|| "PNG chunk length overflow".to_string())?;
        let next_offset = data_end
            .checked_add(4)
            .ok_or_else(|| "PNG chunk CRC overflow".to_string())?;

        if next_offset > bytes.len() {
            return Err("Truncated PNG chunk payload".to_string());
        }

        if name == *b"acTL" {
            has_actl = true;
        } else if COLOR_PROFILE_CHUNKS.contains(&name) {
            color_chunks.push(RawPngChunk {
                name,
                data: bytes[data_start..data_end].to_vec(),
            });
        } else if SAFE_EXTRA_CHUNKS.contains(&name) {
            safe_extra_chunks.push(RawPngChunk {
                name,
                data: bytes[data_start..data_end].to_vec(),
            });
        }

        offset = next_offset;
        if name == *b"IEND" {
            break;
        }
    }

    Ok(ScannedPngInfo {
        has_actl,
        color_chunks,
        safe_extra_chunks,
    })
}

fn read_png_summary(bytes: &[u8]) -> Result<PngMetadataSummary, String> {
    let mut decoder = Decoder::new_with_limits(
        Cursor::new(bytes),
        Limits {
            bytes: MAX_DECODE_LIMIT_BYTES,
        },
    );
    decoder.set_transformations(Transformations::IDENTITY);
    let reader = decoder
        .read_info()
        .map_err(|e| format!("PNG decode error: {e}"))?;
    let info = reader.info();
    let palette_colors = info
        .palette
        .as_ref()
        .map(|p| (p.len() / 3).min(u16::MAX as usize) as u16)
        .unwrap_or(0);

    Ok(PngMetadataSummary {
        width: info.width,
        height: info.height,
        color_type: map_png_color_type(info.color_type),
        palette_colors,
    })
}

fn build_oxipng_options(
    png_opts: PngOptions,
    policy: MetadataPolicy,
    force_output: bool,
    for_raw_image: bool,
) -> OxiOptions {
    let level = png_opts.optimization_level.min(6);
    let mut opts = OxiOptions::from_preset(level);
    opts.force = force_output;

    if png_opts.zopfli_enabled != 0 {
        opts.deflater = Deflater::Zopfli(ZopfliOptions::default());
    }

    if for_raw_image {
        // RawImage only receives chunks already filtered by MetadataPolicy.
        opts.strip = StripChunks::None;
    } else {
        opts.strip = match policy {
            MetadataPolicy::StripAll => StripChunks::All,
            MetadataPolicy::KeepColorProfile => {
                let mut keep = IndexSet::new();
                for name in COLOR_PROFILE_CHUNKS {
                    keep.insert(name);
                }
                keep.insert(*b"acTL");
                keep.insert(*b"fcTL");
                keep.insert(*b"fdAT");
                StripChunks::Keep(keep)
            }
            MetadataPolicy::KeepAllSafe => {
                let mut keep = IndexSet::new();
                for name in COLOR_PROFILE_CHUNKS {
                    keep.insert(name);
                }
                for name in SAFE_EXTRA_CHUNKS {
                    keep.insert(name);
                }
                keep.insert(*b"acTL");
                keep.insert(*b"fcTL");
                keep.insert(*b"fdAT");
                StripChunks::Keep(keep)
            }
        };
    }

    opts
}

fn expand_to_rgba8(
    color_type: PngColorType,
    pixels: &[u8],
    width: usize,
    height: usize,
) -> Result<Vec<u8>, String> {
    let pixel_count = width
        .checked_mul(height)
        .ok_or_else(|| "Image dimensions overflow".to_string())?;
    let expected_rgba = pixel_count
        .checked_mul(4)
        .ok_or_else(|| "RGBA buffer size overflow".to_string())?;

    match color_type {
        PngColorType::Rgba => {
            if pixels.len() < expected_rgba {
                return Err("Unexpected short RGBA pixel buffer".to_string());
            }
            Ok(pixels[..expected_rgba].to_vec())
        }
        PngColorType::Rgb => {
            let expected = pixel_count * 3;
            if pixels.len() < expected {
                return Err("Unexpected short RGB pixel buffer".to_string());
            }
            let mut rgba = Vec::with_capacity(expected_rgba);
            for chunk in pixels[..expected].as_chunks::<3>().0 {
                rgba.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            Ok(rgba)
        }
        PngColorType::Grayscale => {
            if pixels.len() < pixel_count {
                return Err("Unexpected short Grayscale pixel buffer".to_string());
            }
            let mut rgba = Vec::with_capacity(expected_rgba);
            for &y in &pixels[..pixel_count] {
                rgba.extend_from_slice(&[y, y, y, 255]);
            }
            Ok(rgba)
        }
        PngColorType::GrayscaleAlpha => {
            let expected = pixel_count * 2;
            if pixels.len() < expected {
                return Err("Unexpected short GrayscaleAlpha pixel buffer".to_string());
            }
            let mut rgba = Vec::with_capacity(expected_rgba);
            for chunk in pixels[..expected].as_chunks::<2>().0 {
                rgba.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            Ok(rgba)
        }
        PngColorType::Indexed => Err("Indexed image was not expanded to RGBA".to_string()),
    }
}

fn check_cancelled(req: &CompressRequest, stage: u32, percent: u8) -> bool {
    is_cancelled(req) || report_progress(req, stage, percent)
}

fn make_cancelled_result() -> CompressResult {
    CompressResult {
        status: StatusCode::ErrCancelled as i32,
        detected_format: ImageFormat::Png as u32,
        ..CompressResult::default()
    }
}

fn finalize_success_result(
    input_len: usize,
    output: Vec<u8>,
    req: &CompressRequest,
    summary_in: &PngMetadataSummary,
    fallback_lossless: bool,
) -> CompressResult {
    let out_summary = read_png_summary(&output).unwrap_or(PngMetadataSummary {
        width: summary_in.width,
        height: summary_in.height,
        color_type: summary_in.color_type,
        palette_colors: summary_in.palette_colors,
    });

    if req.fallback_if_larger != 0 && output.len() >= input_len {
        return CompressResult {
            status: StatusCode::FallbackOriginal as i32,
            detected_format: ImageFormat::Png as u32,
            width: summary_in.width,
            height: summary_in.height,
            original_color_type: summary_in.color_type as u32,
            output_color_type: summary_in.color_type as u32,
            palette_colors: summary_in.palette_colors,
            ..CompressResult::default()
        };
    }

    let status = if fallback_lossless {
        StatusCode::FallbackLossless
    } else {
        StatusCode::Ok
    };

    let mut manual = ManuallyDrop::new(output);
    CompressResult {
        status: status as i32,
        detected_format: ImageFormat::Png as u32,
        output_ptr: manual.as_mut_ptr(),
        output_len: manual.len(),
        output_cap: manual.capacity(),
        error_msg_ptr: core::ptr::null_mut(),
        error_msg_len: 0,
        error_msg_cap: 0,
        width: out_summary.width,
        height: out_summary.height,
        original_color_type: summary_in.color_type as u32,
        output_color_type: out_summary.color_type as u32,
        palette_colors: out_summary.palette_colors,
        ..CompressResult::default()
    }
}

pub fn compress_png(input: &[u8], req: &CompressRequest) -> CompressResult {
    if check_cancelled(req, 0, 0) {
        return make_cancelled_result();
    }

    let scanned = match scan_png_chunks(input) {
        Ok(info) => info,
        Err(msg) => return make_error_result(StatusCode::ErrDecodeFailed, &msg),
    };

    let input_summary = match read_png_summary(input) {
        Ok(summary) => summary,
        Err(msg) => return make_error_result(StatusCode::ErrDecodeFailed, &msg),
    };

    // req.options.png is a plain field in AllFormatOptions.
    let png_opts = req.options.png;
    let policy = parse_metadata_policy(req.metadata_policy);

    let run_lossless = png_opts.lossy_enabled == 0 || scanned.has_actl;
    if run_lossless {
        if check_cancelled(req, 1, 25) {
            return make_cancelled_result();
        }

        let oxi_opts = build_oxipng_options(
            png_opts,
            policy,
            req.fallback_if_larger == 0,
            false,
        );

        let optimized = match oxipng::optimize_from_memory(input, &oxi_opts) {
            Ok(bytes) => bytes,
            Err(e) => {
                return make_error_result(
                    StatusCode::ErrEncodeFailed,
                    &format!("OxiPNG optimization failed: {e}"),
                );
            }
        };

        if check_cancelled(req, 4, 100) {
            return make_cancelled_result();
        }

        let fallback_lossless = png_opts.lossy_enabled != 0 && scanned.has_actl;
        return finalize_success_result(
            input.len(),
            optimized,
            req,
            &input_summary,
            fallback_lossless,
        );
    }

    // Lossy path: decode to RGBA8 -> quantizr -> oxipng::RawImage
    let mut decoder = Decoder::new_with_limits(
        Cursor::new(input),
        Limits {
            bytes: MAX_DECODE_LIMIT_BYTES,
        },
    );
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);

    let mut reader = match decoder.read_info() {
        Ok(r) => r,
        Err(e) => {
            return make_error_result(
                StatusCode::ErrDecodeFailed,
                &format!("PNG decode failed: {e}"),
            );
        }
    };

    let Some(buf_size) = reader.output_buffer_size() else {
        return make_error_result(
            StatusCode::ErrDecodeFailed,
            "Unable to compute PNG decoded buffer size",
        );
    };

    if buf_size > MAX_DECODE_LIMIT_BYTES {
        return make_error_result(
            StatusCode::ErrDecodeFailed,
            "Decoded PNG exceeds memory safety limit",
        );
    }

    let mut decoded_buf = vec![0u8; buf_size];
    let frame_info = match reader.next_frame(&mut decoded_buf) {
        Ok(info) => info,
        Err(e) => {
            return make_error_result(
                StatusCode::ErrDecodeFailed,
                &format!("PNG frame decode failed: {e}"),
            );
        }
    };

    let width = frame_info.width as usize;
    let height = frame_info.height as usize;
    let rgba = match expand_to_rgba8(
        frame_info.color_type,
        &decoded_buf[..frame_info.buffer_size()],
        width,
        height,
    ) {
        Ok(buf) => buf,
        Err(msg) => return make_error_result(StatusCode::ErrDecodeFailed, &msg),
    };
    drop(decoded_buf);

    if check_cancelled(req, 1, 20) {
        return make_cancelled_result();
    }

    let (oxi_palette, indices) = match quantize_frame_rgba(
        &rgba,
        width,
        height,
        png_opts.max_colors,
        png_opts.dithering_level,
    ) {
        Ok(res) => res,
        Err(msg) => return make_error_result(StatusCode::ErrEncodeFailed, &msg),
    };

    if check_cancelled(req, 2, 50) {
        return make_cancelled_result();
    }

    let mut raw_image = match RawImage::new(
        frame_info.width,
        frame_info.height,
        OxiColorType::Indexed {
            palette: oxi_palette,
        },
        BitDepth::Eight,
        indices,
    ) {
        Ok(img) => img,
        Err(e) => {
            return make_error_result(
                StatusCode::ErrEncodeFailed,
                &format!("OxiPNG RawImage init failed: {e}"),
            );
        }
    };

    match policy {
        MetadataPolicy::StripAll => {}
        MetadataPolicy::KeepColorProfile => {
            for chunk in scanned.color_chunks {
                raw_image.add_png_chunk(chunk.name, chunk.data);
            }
        }
        MetadataPolicy::KeepAllSafe => {
            for chunk in scanned.color_chunks {
                raw_image.add_png_chunk(chunk.name, chunk.data);
            }
            for chunk in scanned.safe_extra_chunks {
                raw_image.add_png_chunk(chunk.name, chunk.data);
            }
        }
    }

    if check_cancelled(req, 3, 75) {
        return make_cancelled_result();
    }

    let oxi_opts = build_oxipng_options(
        png_opts,
        policy,
        true,
        true,
    );

    let optimized = match raw_image.create_optimized_png(&oxi_opts) {
        Ok(bytes) => bytes,
        Err(e) => {
            return make_error_result(
                StatusCode::ErrEncodeFailed,
                &format!("OxiPNG encode failed: {e}"),
            );
        }
    };

    if check_cancelled(req, 4, 100) {
        return make_cancelled_result();
    }

    finalize_success_result(input.len(), optimized, req, &input_summary, false)
}

pub fn decode_png_to_frame(bytes: &[u8]) -> Result<crate::decoded::DecodedFrame, String> {
    let scanned = scan_png_chunks(bytes)?;
    let input_summary = read_png_summary(bytes)?;

    let mut decoder = Decoder::new_with_limits(
        Cursor::new(bytes),
        Limits {
            bytes: MAX_DECODE_LIMIT_BYTES,
        },
    );
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);

    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("PNG decode failed: {e}"))?;

    let icc_profile = reader.info().icc_profile.as_ref().map(|c| c.to_vec());
    let exif = scanned
        .safe_extra_chunks
        .iter()
        .find(|c| c.name == *b"eXIf")
        .map(|c| c.data.clone());

    let buf_size = reader
        .output_buffer_size()
        .ok_or_else(|| "Unable to compute PNG decoded buffer size".to_string())?;
    if buf_size > MAX_DECODE_LIMIT_BYTES {
        return Err("Decoded PNG exceeds memory safety limit".to_string());
    }

    let mut decoded_buf = vec![0u8; buf_size];
    let frame_info = reader
        .next_frame(&mut decoded_buf)
        .map_err(|e| format!("PNG frame decode failed: {e}"))?;

    let rgba = expand_to_rgba8(
        frame_info.color_type,
        &decoded_buf[..frame_info.buffer_size()],
        frame_info.width as usize,
        frame_info.height as usize,
    )?;

    let has_alpha = crate::decoded::has_meaningful_alpha(&rgba);
    Ok(crate::decoded::DecodedFrame {
        width: frame_info.width,
        height: frame_info.height,
        rgba,
        has_alpha,
        original_color_type: input_summary.color_type,
        icc_profile,
        exif,
    })
}

pub fn encode_frame_to_png(
    frame: &crate::decoded::DecodedFrame,
    req: &CompressRequest,
) -> Result<(Vec<u8>, ColorTypeCode, u16), String> {
    let png_opts = req.options.png;
    let policy = parse_metadata_policy(req.metadata_policy);
    let width = frame.width as usize;
    let height = frame.height as usize;

    let mut raw_image = if png_opts.lossy_enabled != 0 {
        let quant_image = quantizr::Image::new(&frame.rgba, width, height)
            .map_err(|e| format!("Quantizr image init failed: {e:?}"))?;
        let mut q_opts = quantizr::Options::default();
        let max_colors = i32::from(png_opts.max_colors.clamp(2, 256));
        q_opts
            .set_max_colors(max_colors)
            .map_err(|e| format!("Quantizr max_colors invalid: {e:?}"))?;
        let mut q_res = quantizr::QuantizeResult::quantize(&quant_image, &q_opts);
        q_res
            .set_dithering_level(png_opts.dithering_level.clamp(0.0, 1.0))
            .map_err(|e| format!("Quantizr dithering invalid: {e:?}"))?;
        let mut indices = vec![0u8; width * height];
        q_res
            .remap_image(&quant_image, &mut indices)
            .map_err(|e| format!("Quantizr remap failed: {e:?}"))?;

        let palette = q_res.get_palette();
        let palette_count = (palette.count as usize).min(256);
        let oxi_palette: Vec<RGBA8> = palette.entries[..palette_count]
            .iter()
            .map(|c| RGBA8::new(c.r, c.g, c.b, c.a))
            .collect();

        RawImage::new(
            frame.width,
            frame.height,
            OxiColorType::Indexed {
                palette: oxi_palette,
            },
            BitDepth::Eight,
            indices,
        )
        .map_err(|e| format!("OxiPNG RawImage init failed: {e}"))?
    } else if frame.has_alpha {
        RawImage::new(
            frame.width,
            frame.height,
            OxiColorType::RGBA,
            BitDepth::Eight,
            frame.rgba.clone(),
        )
        .map_err(|e| format!("OxiPNG RawImage init failed: {e}"))?
    } else {
        let mut rgb = Vec::with_capacity(width * height * 3);
        for px in frame.rgba.as_chunks::<4>().0 {
            rgb.extend_from_slice(&[px[0], px[1], px[2]]);
        }
        RawImage::new(
            frame.width,
            frame.height,
            OxiColorType::RGB {
                transparent_color: None,
            },
            BitDepth::Eight,
            rgb,
        )
        .map_err(|e| format!("OxiPNG RawImage init failed: {e}"))?
    };

    if matches!(policy, MetadataPolicy::KeepColorProfile | MetadataPolicy::KeepAllSafe)
        && let Some(icc) = &frame.icc_profile
        && !icc.is_empty()
    {
        raw_image.add_icc_profile(icc);
    }

    if matches!(policy, MetadataPolicy::KeepAllSafe)
        && let Some(exif) = &frame.exif
        && !exif.is_empty()
    {
        raw_image.add_png_chunk(*b"eXIf", exif.clone());
    }

    let oxi_opts = build_oxipng_options(png_opts, policy, true, true);
    let optimized = raw_image
        .create_optimized_png(&oxi_opts)
        .map_err(|e| format!("OxiPNG encode failed: {e}"))?;

    let summary = read_png_summary(&optimized).unwrap_or(PngMetadataSummary {
        width: frame.width,
        height: frame.height,
        color_type: if png_opts.lossy_enabled != 0 {
            ColorTypeCode::Indexed
        } else if frame.has_alpha {
            ColorTypeCode::Rgba
        } else {
            ColorTypeCode::Rgb
        },
        palette_colors: 0,
    });

    Ok((optimized, summary.color_type, summary.palette_colors))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::free_result_buffers;
    use crate::types::{
        ABI_VERSION, AllFormatOptions, JpegOptions, SmartOptions, TiffOptions, WebPOptions,
    };
    use core::ffi::c_void;
    use core::ptr;
    use png::{BitDepth as PngBitDepth, Compression, Encoder};

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &byte in data {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }

    fn make_req(png_opts: PngOptions, policy: MetadataPolicy, fallback_if_larger: bool) -> CompressRequest {
        CompressRequest {
            struct_size: size_of::<CompressRequest>() as u32,
            abi_version: ABI_VERSION,
            input_format: ImageFormat::Auto as u32,
            output_format: ImageFormat::Auto as u32,
            metadata_policy: policy as u32,
            fallback_if_larger: u8::from(fallback_if_larger),
            _pad: [0; 3],
            options: AllFormatOptions {
                png: png_opts,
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
            smart: SmartOptions::default(),
            cancel_flag: ptr::null(),
            progress_cb: None,
            user_data: ptr::null_mut(),
        }
    }

    fn default_png_opts() -> PngOptions {
        PngOptions {
            lossy_enabled: 1,
            optimization_level: 2,
            zopfli_enabled: 0,
            _pad0: 0,
            max_colors: 128,
            _pad1: 0,
            dithering_level: 1.0,
        }
    }

    fn encode_rgba_gradient_png(width: u32, height: u32) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut encoder = Encoder::new(&mut buf, width, height);
            encoder.set_color(PngColorType::Rgba);
            encoder.set_depth(PngBitDepth::Eight);
            encoder.set_compression(Compression::Fast);
            let mut writer = encoder.write_header().unwrap();
            let mut data = Vec::with_capacity((width * height * 4) as usize);
            for y in 0..height {
                for x in 0..width {
                    let r = ((x * 255) / width.max(1)) as u8;
                    let g = ((y * 255) / height.max(1)) as u8;
                    let b = (((x + y) * 127) / (width + height).max(1)) as u8;
                    let a = (((x * 3 + y * 5) % 256) as u8).max(32);
                    data.extend_from_slice(&[r, g, b, a]);
                }
            }
            writer.write_image_data(&data).unwrap();
        }
        buf
    }

    fn encode_16bit_rgb_png(width: u32, height: u32) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut encoder = Encoder::new(&mut buf, width, height);
            encoder.set_color(PngColorType::Rgb);
            encoder.set_depth(PngBitDepth::Sixteen);
            encoder.set_compression(Compression::Fast);
            let mut writer = encoder.write_header().unwrap();
            let mut data = Vec::with_capacity((width * height * 6) as usize);
            for y in 0..height {
                for x in 0..width {
                    let r = (((x * 97 + y * 53) % 256) * 257) as u16;
                    let g = ((((x * 41) ^ (y * 83)) % 256) * 257) as u16;
                    let b = (((x * y + x * 19 + y * 13) % 256) * 257) as u16;
                    data.extend_from_slice(&r.to_be_bytes());
                    data.extend_from_slice(&g.to_be_bytes());
                    data.extend_from_slice(&b.to_be_bytes());
                }
            }
            writer.write_image_data(&data).unwrap();
        }
        buf
    }

    fn insert_png_chunk_before_iend(png_bytes: &[u8], name: [u8; 4], payload: &[u8]) -> Vec<u8> {
        let iend_offset = png_bytes.len() - 12;
        let mut out = Vec::with_capacity(png_bytes.len() + payload.len() + 12);
        out.extend_from_slice(&png_bytes[..iend_offset]);
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        out.extend_from_slice(&name);
        out.extend_from_slice(payload);
        let mut crc_input = Vec::with_capacity(4 + payload.len());
        crc_input.extend_from_slice(&name);
        crc_input.extend_from_slice(payload);
        out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
        out.extend_from_slice(&png_bytes[iend_offset..]);
        out
    }

    fn extract_chunk_names(png_bytes: &[u8]) -> Vec<[u8; 4]> {
        let mut names = Vec::new();
        let mut offset = 8usize;
        while offset + 12 <= png_bytes.len() {
            let len = u32::from_be_bytes([
                png_bytes[offset],
                png_bytes[offset + 1],
                png_bytes[offset + 2],
                png_bytes[offset + 3],
            ]) as usize;
            let name: [u8; 4] = png_bytes[offset + 4..offset + 8].try_into().unwrap();
            names.push(name);
            offset += 12 + len;
            if name == *b"IEND" {
                break;
            }
        }
        names
    }

    unsafe fn result_bytes(res: &CompressResult) -> &[u8] {
        assert!(!res.output_ptr.is_null());
        unsafe { core::slice::from_raw_parts(res.output_ptr, res.output_len) }
    }

    #[test]
    fn lossy_rgba_gradient_compresses_and_decodes_cleanly() {
        let input = encode_rgba_gradient_png(128, 128);
        let req = make_req(default_png_opts(), MetadataPolicy::KeepColorProfile, true);
        let mut res = compress_png(&input, &req);

        assert_eq!(res.status, StatusCode::Ok as i32);
        assert_eq!(res.width, 128);
        assert_eq!(res.height, 128);
        assert_eq!(res.original_color_type, ColorTypeCode::Rgba as u32);
        assert_eq!(res.output_color_type, ColorTypeCode::Indexed as u32);
        assert!(res.palette_colors > 0 && res.palette_colors <= 128);

        let out = unsafe { result_bytes(&res) };
        assert!(out.len() < input.len() / 2);

        let summary = read_png_summary(out).unwrap();
        assert_eq!(summary.width, 128);
        assert_eq!(summary.height, 128);

        unsafe { free_result_buffers(&mut res) };
    }

    #[test]
    fn lossless_mode_preserves_rgba_and_shrinks_fast_png() {
        let input = encode_rgba_gradient_png(96, 96);
        let mut opts = default_png_opts();
        opts.lossy_enabled = 0;
        let req = make_req(opts, MetadataPolicy::KeepColorProfile, true);
        let mut res = compress_png(&input, &req);

        assert_eq!(res.status, StatusCode::Ok as i32);
        let out = unsafe { result_bytes(&res) };
        assert!(out.len() < input.len());

        let summary = read_png_summary(out).unwrap();
        assert_eq!(summary.color_type, ColorTypeCode::Rgba);

        unsafe { free_result_buffers(&mut res) };
    }

    #[test]
    fn zopfli_mode_produces_valid_smaller_png() {
        let input = encode_rgba_gradient_png(64, 64);
        let mut opts = default_png_opts();
        opts.optimization_level = 1;
        opts.zopfli_enabled = 1;
        let req = make_req(opts, MetadataPolicy::StripAll, true);
        let mut res = compress_png(&input, &req);

        assert_eq!(res.status, StatusCode::Ok as i32);
        let out = unsafe { result_bytes(&res) };
        assert!(out.len() < input.len());
        assert!(read_png_summary(out).is_ok());

        unsafe { free_result_buffers(&mut res) };
    }

    #[test]
    fn metadata_policies_preserve_and_strip_expected_chunks() {
        let mut base = encode_rgba_gradient_png(64, 64);
        // Synthetic sRGB (1 byte intent=0) + eXIf + pHYs chunks
        base = insert_png_chunk_before_iend(&base, *b"sRGB", &[0]);
        base = insert_png_chunk_before_iend(&base, *b"eXIf", b"MM\x00*\x00\x00\x00\x08\x00\x00\x00\x00\x00\x00");
        base = insert_png_chunk_before_iend(&base, *b"pHYs", &[0, 0, 0x0B, 0x13, 0, 0, 0x0B, 0x13, 1]);

        let mut res_strip = compress_png(&base, &make_req(default_png_opts(), MetadataPolicy::StripAll, false));
        let names_strip = extract_chunk_names(unsafe { result_bytes(&res_strip) });
        assert!(!names_strip.contains(b"sRGB"));
        assert!(!names_strip.contains(b"eXIf"));
        assert!(!names_strip.contains(b"pHYs"));
        unsafe { free_result_buffers(&mut res_strip) };

        let mut res_color = compress_png(&base, &make_req(default_png_opts(), MetadataPolicy::KeepColorProfile, false));
        let names_color = extract_chunk_names(unsafe { result_bytes(&res_color) });
        assert!(names_color.contains(b"sRGB"));
        assert!(!names_color.contains(b"eXIf"));
        assert!(!names_color.contains(b"pHYs"));
        unsafe { free_result_buffers(&mut res_color) };

        let mut res_all = compress_png(&base, &make_req(default_png_opts(), MetadataPolicy::KeepAllSafe, false));
        let names_all = extract_chunk_names(unsafe { result_bytes(&res_all) });
        assert!(names_all.contains(b"sRGB"));
        assert!(names_all.contains(b"eXIf"));
        assert!(names_all.contains(b"pHYs"));
        unsafe { free_result_buffers(&mut res_all) };
    }

    #[test]
    fn apng_falls_back_to_lossless_and_preserves_actl() {
        let mut buf = Vec::new();
        {
            let mut encoder = Encoder::new(&mut buf, 16, 16);
            encoder.set_color(PngColorType::Rgba);
            encoder.set_depth(PngBitDepth::Eight);
            encoder.set_compression(Compression::Fast);
            encoder.set_animated(2, 0).unwrap();
            let mut writer = encoder.write_header().unwrap();
            let frame1 = vec![255u8; 16 * 16 * 4];
            let frame2 = vec![128u8; 16 * 16 * 4];
            writer.write_image_data(&frame1).unwrap();
            writer.write_image_data(&frame2).unwrap();
        }

        let req = make_req(default_png_opts(), MetadataPolicy::KeepColorProfile, false);
        let mut res = compress_png(&buf, &req);
        assert_eq!(res.status, StatusCode::FallbackLossless as i32);
        let names = extract_chunk_names(unsafe { result_bytes(&res) });
        assert!(names.contains(b"acTL"));
        unsafe { free_result_buffers(&mut res) };
    }

    #[test]
    fn fallback_if_larger_returns_fallback_original_on_already_optimal_png() {
        let raw = RawImage::new(
            1,
            1,
            OxiColorType::Grayscale {
                transparent_shade: None,
            },
            BitDepth::Eight,
            vec![0],
        )
        .unwrap();
        let optimal = raw.create_optimized_png(&OxiOptions::max_compression()).unwrap();

        let mut opts = default_png_opts();
        opts.lossy_enabled = 0;
        let req = make_req(opts, MetadataPolicy::StripAll, true);
        let mut res = compress_png(&optimal, &req);

        assert_eq!(res.status, StatusCode::FallbackOriginal as i32);
        assert!(res.output_ptr.is_null());
        assert_eq!(res.width, 1);
        assert_eq!(res.height, 1);
        unsafe { free_result_buffers(&mut res) };
    }

    #[test]
    fn sixteen_bit_png_lossy_compresses_cleanly() {
        let input = encode_16bit_rgb_png(64, 64);
        let req = make_req(default_png_opts(), MetadataPolicy::KeepColorProfile, true);
        let mut res = compress_png(&input, &req);

        assert_eq!(res.status, StatusCode::Ok as i32);
        assert_eq!(res.output_color_type, ColorTypeCode::Indexed as u32);
        let out = unsafe { result_bytes(&res) };
        assert!(out.len() < input.len());
        unsafe { free_result_buffers(&mut res) };
    }

    #[test]
    fn corrupt_png_returns_err_decode_failed() {
        let mut corrupt = PNG_SIGNATURE.to_vec();
        corrupt.extend_from_slice(b"not-a-valid-ihdr");
        let req = make_req(default_png_opts(), MetadataPolicy::KeepColorProfile, true);
        let mut res = compress_png(&corrupt, &req);

        assert_eq!(res.status, StatusCode::ErrDecodeFailed as i32);
        assert!(!res.error_msg_ptr.is_null());
        unsafe { free_result_buffers(&mut res) };
    }

    #[test]
    fn progress_callback_can_cancel_real_png_pipeline() {
        unsafe extern "C" fn cb(stage: u32, _percent: u8, user_data: *mut c_void) -> u8 {
            let count = unsafe { &mut *(user_data as *mut u32) };
            *count += 1;
            if stage == 1 { 1 } else { 0 }
        }

        let input = encode_rgba_gradient_png(32, 32);
        let mut count = 0u32;
        let mut req = make_req(default_png_opts(), MetadataPolicy::KeepColorProfile, true);
        req.progress_cb = Some(cb);
        req.user_data = (&mut count as *mut u32).cast::<c_void>();
        let mut res = compress_png(&input, &req);

        assert_eq!(res.status, StatusCode::ErrCancelled as i32);
        assert_eq!(count, 2);
        unsafe { free_result_buffers(&mut res) };
    }
}
