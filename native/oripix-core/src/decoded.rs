use std::io::Cursor;

use image::AnimationDecoder;
use image::codecs::bmp::BmpDecoder;
use image::codecs::gif::GifDecoder;
use image::ImageDecoder;

use crate::jpeg_codec;
use crate::png_codec;
use crate::tiff_codec;
use crate::types::{ColorTypeCode, ImageFormat, MetadataPolicy};
use crate::webp_codec;

pub struct DecodedFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub has_alpha: bool,
    pub original_color_type: ColorTypeCode,
    pub icc_profile: Option<Vec<u8>>,
    pub exif: Option<Vec<u8>>,
}

pub fn parse_metadata_policy(raw: u32) -> MetadataPolicy {
    match raw {
        0 => MetadataPolicy::StripAll,
        2 => MetadataPolicy::KeepAllSafe,
        _ => MetadataPolicy::KeepColorProfile,
    }
}

pub fn detect_format_from_bytes(bytes: &[u8]) -> Option<ImageFormat> {
    if png_codec::is_png(bytes) {
        return Some(ImageFormat::Png);
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some(ImageFormat::Jpeg);
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(ImageFormat::WebP);
    }
    if bytes.len() >= 4 && (&bytes[0..4] == b"II*\0" || &bytes[0..4] == b"MM\0*") {
        return Some(ImageFormat::Tiff);
    }
    if bytes.len() >= 2 && &bytes[0..2] == b"BM" {
        return Some(ImageFormat::Bmp);
    }
    if bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        return Some(ImageFormat::Gif);
    }
    None
}

pub fn rgba_to_rgb_on_white(rgba: &[u8]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity((rgba.len() / 4) * 3);
    for px in rgba.as_chunks::<4>().0 {
        let a = u16::from(px[3]);
        if a == 255 {
            rgb.extend_from_slice(&[px[0], px[1], px[2]]);
        } else if a == 0 {
            rgb.extend_from_slice(&[255, 255, 255]);
        } else {
            let inv = 255 - a;
            let r = ((u16::from(px[0]) * a + 255 * inv + 127) / 255) as u8;
            let g = ((u16::from(px[1]) * a + 255 * inv + 127) / 255) as u8;
            let b = ((u16::from(px[2]) * a + 255 * inv + 127) / 255) as u8;
            rgb.extend_from_slice(&[r, g, b]);
        }
    }
    rgb
}

pub fn has_meaningful_alpha(rgba: &[u8]) -> bool {
    rgba.as_chunks::<4>().0.iter().any(|px| px[3] < 255)
}

pub fn is_animated_gif(bytes: &[u8]) -> bool {
    let Ok(decoder) = GifDecoder::new(Cursor::new(bytes)) else {
        return false;
    };
    let mut frames = decoder.into_frames();
    frames.next().is_some() && frames.next().is_some()
}

pub fn decode_to_rgba_frame(bytes: &[u8], format: ImageFormat) -> Result<DecodedFrame, String> {
    match format {
        ImageFormat::Png => png_codec::decode_png_to_frame(bytes),
        ImageFormat::Jpeg => jpeg_codec::decode_jpeg_to_frame(bytes),
        ImageFormat::WebP => webp_codec::decode_webp_to_frame(bytes),
        ImageFormat::Tiff => tiff_codec::decode_tiff_first_frame(bytes),
        ImageFormat::Bmp => decode_bmp_to_frame(bytes),
        ImageFormat::Gif => decode_gif_to_frame(bytes),
        ImageFormat::Auto => {
            let detected = detect_format_from_bytes(bytes)
                .ok_or_else(|| "Unrecognized image format".to_string())?;
            decode_to_rgba_frame(bytes, detected)
        }
    }
}

fn decode_bmp_to_frame(bytes: &[u8]) -> Result<DecodedFrame, String> {
    let decoder = BmpDecoder::new(Cursor::new(bytes))
        .map_err(|e| format!("BMP decode error: {e}"))?;
    decode_image_crate_decoder(decoder)
}

fn decode_gif_to_frame(bytes: &[u8]) -> Result<DecodedFrame, String> {
    let decoder = GifDecoder::new(Cursor::new(bytes))
        .map_err(|e| format!("GIF decode error: {e}"))?;
    decode_image_crate_decoder(decoder)
}

fn decode_image_crate_decoder<D: ImageDecoder>(decoder: D) -> Result<DecodedFrame, String> {
    let (width, height) = decoder.dimensions();
    let color_type = decoder.color_type();
    let orig_ct = match color_type {
        image::ColorType::L8 | image::ColorType::L16 => ColorTypeCode::Grayscale,
        image::ColorType::La8 | image::ColorType::La16 => ColorTypeCode::GrayscaleAlpha,
        image::ColorType::Rgb8 | image::ColorType::Rgb16 | image::ColorType::Rgb32F => ColorTypeCode::Rgb,
        image::ColorType::Rgba8 | image::ColorType::Rgba16 | image::ColorType::Rgba32F => ColorTypeCode::Rgba,
        _ => ColorTypeCode::Unknown,
    };

    let dyn_img = image::DynamicImage::from_decoder(decoder)
        .map_err(|e| format!("Image decode failed: {e}"))?;
    let rgba_img = dyn_img.to_rgba8();
    let rgba = rgba_img.into_raw();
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
