use std::collections::HashSet;
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use gpui::RenderImage;
use oripix_core::types::{
    ABI_VERSION, AllFormatOptions, ColorTypeCode, CompressRequest, CompressResult,
    DECISION_FAST_PREVIEW_ESTIMATE, DECISION_FORMAT_AUTO_SELECTED, DECISION_METRIC_COMPUTED,
    DECISION_PNG_FALLBACK_LOSSLESS_QUALITY, DECISION_PNG_LOW_COLORS_LOSSLESS, DECISION_RESIZED,
    DECISION_SMART_USED, DECISION_TARGET_SIZE_UNREACHABLE, DECISION_TARGET_SIZE_USED,
    DECISION_TEXT_GUARD_APPLIED, DECISION_WEBP_CHOSE_LOSSLESS, DecodedImageResult, ImageFormat,
    JpegOptions, MetadataPolicy, PngOptions, SMART_MODE_ACCURATE, SMART_MODE_FAST_PREVIEW,
    SMART_MODE_OFF, SmartOptions, StatusCode, TiffOptions, WebPOptions,
};
use smallvec::smallvec;

use crate::i18n::Localizer;
use crate::settings::AppSettings;
use crate::win32;

#[derive(Debug, Clone)]
pub struct CompressionConfig {
    pub output_format: ImageFormat,
    pub format_auto_select: bool,
    pub metadata_policy: MetadataPolicy,
    pub fallback_if_larger: bool,
    pub smart_enabled: bool,
    pub for_preview: bool,
    pub target_ssim2: f32,
    pub text_guard: u8,
    pub target_size_bytes: u32,
    pub max_long_edge: u32,
    pub lossy_enabled: bool,
    pub optimization_level: u8,
    pub zopfli_enabled: bool,
    pub max_colors: u16,
    pub dithering_level: f32,
    pub jpeg_quality: f32,
    pub jpeg_progressive: bool,
    pub jpeg_chroma_subsampling: u8,
    pub webp_lossless: bool,
    pub webp_quality: f32,
    pub webp_method: u8,
    pub tiff_compression: u8,
}

impl CompressionConfig {
    pub fn from_settings(s: &AppSettings, for_preview: bool) -> Self {
        let metadata_policy = match s.metadata_policy_index {
            1 => MetadataPolicy::StripAll,
            2 => MetadataPolicy::KeepAllSafe,
            _ => MetadataPolicy::KeepColorProfile,
        };
        let format_auto_select = s.output_format_index == 5;
        let output_format = match s.output_format_index {
            1 => ImageFormat::Png,
            2 => ImageFormat::Jpeg,
            3 => ImageFormat::WebP,
            4 => ImageFormat::Tiff,
            _ => ImageFormat::Auto,
        };

        Self {
            output_format,
            format_auto_select,
            metadata_policy,
            fallback_if_larger: s.keep_original_if_larger,
            smart_enabled: s.smart_enabled || format_auto_select || s.target_size_enabled,
            for_preview,
            target_ssim2: s.target_ssim2.clamp(50.0, 98.0) as f32,
            text_guard: s.text_guard_index.min(2) as u8,
            target_size_bytes: if s.target_size_enabled {
                s.target_size_kb.clamp(10, 20_000).saturating_mul(1024)
            } else {
                0
            },
            max_long_edge: s.max_long_edge.min(16_384),
            lossy_enabled: s.lossy_enabled,
            optimization_level: s.optimization_level.clamp(0, 6) as u8,
            zopfli_enabled: s.zopfli_enabled,
            max_colors: s.max_colors.clamp(2, 256) as u16,
            dithering_level: (s.dithering_percent.clamp(0, 100) as f32) / 100.0,
            jpeg_quality: s.jpeg_quality.clamp(10, 100) as f32,
            jpeg_progressive: s.jpeg_progressive,
            jpeg_chroma_subsampling: s.jpeg_subsampling_index.min(2) as u8,
            webp_lossless: s.web_p_lossless,
            webp_quality: s.web_p_quality.clamp(10, 100) as f32,
            webp_method: s.web_p_method.clamp(0, 6) as u8,
            tiff_compression: s.tiff_compression_index.min(3) as u8,
        }
    }

    pub fn lossless_png_request() -> CompressRequest {
        CompressRequest {
            struct_size: size_of::<CompressRequest>() as u32,
            abi_version: ABI_VERSION,
            input_format: ImageFormat::Auto as u32,
            output_format: ImageFormat::Png as u32,
            metadata_policy: MetadataPolicy::StripAll as u32,
            fallback_if_larger: 0,
            _pad: [0; 3],
            options: AllFormatOptions {
                png: PngOptions {
                    lossy_enabled: 0,
                    optimization_level: 1,
                    zopfli_enabled: 0,
                    _pad0: 0,
                    max_colors: 256,
                    _pad1: 0,
                    dithering_level: 0.0,
                },
                jpeg: JpegOptions {
                    quality: 90.0,
                    progressive: 1,
                    chroma_subsampling: 0,
                    optimize_coding: 1,
                    _pad: 0,
                },
                webp: WebPOptions {
                    lossless: 1,
                    method: 4,
                    _pad: [0; 2],
                    quality: 90.0,
                },
                tiff: TiffOptions {
                    compression: 0,
                    deflate_level: 6,
                    _pad: [0; 2],
                },
            },
            smart: SmartOptions::default(),
            cancel_flag: std::ptr::null(),
            progress_cb: None,
            user_data: std::ptr::null_mut(),
        }
    }

    fn to_request(
        &self,
        cancel_ptr: *const u8,
        progress_cb: oripix_core::types::ProgressCallback,
        user_data: *mut c_void,
    ) -> CompressRequest {
        let smart_mode = if self.smart_enabled {
            if self.for_preview {
                SMART_MODE_FAST_PREVIEW
            } else {
                SMART_MODE_ACCURATE
            }
        } else {
            SMART_MODE_OFF
        };

        CompressRequest {
            struct_size: size_of::<CompressRequest>() as u32,
            abi_version: ABI_VERSION,
            input_format: ImageFormat::Auto as u32,
            output_format: self.output_format as u32,
            metadata_policy: self.metadata_policy as u32,
            fallback_if_larger: u8::from(self.fallback_if_larger),
            _pad: [0; 3],
            options: AllFormatOptions {
                png: PngOptions {
                    lossy_enabled: u8::from(self.lossy_enabled),
                    optimization_level: self.optimization_level,
                    zopfli_enabled: u8::from(self.zopfli_enabled),
                    _pad0: 0,
                    max_colors: self.max_colors,
                    _pad1: 0,
                    dithering_level: self.dithering_level,
                },
                jpeg: JpegOptions {
                    quality: self.jpeg_quality,
                    progressive: u8::from(self.jpeg_progressive),
                    chroma_subsampling: self.jpeg_chroma_subsampling,
                    optimize_coding: 1,
                    _pad: 0,
                },
                webp: WebPOptions {
                    lossless: u8::from(self.webp_lossless),
                    method: self.webp_method,
                    _pad: [0; 2],
                    quality: self.webp_quality,
                },
                tiff: TiffOptions {
                    compression: self.tiff_compression,
                    deflate_level: if self.zopfli_enabled { 9 } else { 6 },
                    _pad: [0; 2],
                },
            },
            smart: SmartOptions {
                mode: smart_mode,
                compute_metric: u8::from(
                    self.for_preview || self.smart_enabled || self.target_size_bytes > 0,
                ),
                text_guard: self.text_guard,
                format_auto_select: u8::from(self.format_auto_select),
                target_ssim2: self.target_ssim2,
                min_quality: 0.0,
                max_quality: 0.0,
                target_size_bytes: self.target_size_bytes,
                max_long_edge: self.max_long_edge,
            },
            cancel_flag: cancel_ptr,
            progress_cb,
            user_data,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMode {
    SameFolderWithSuffix = 0,
    OutputFolder = 1,
    OverwriteOriginal = 2,
}

#[derive(Debug, Clone)]
pub struct OutputConfig {
    pub mode: OutputMode,
    pub output_directory: String,
    pub preserve_folder_structure: bool,
    pub suffix: String,
    pub backup_to_recycle_bin: bool,
    pub preserve_timestamps: bool,
}

impl OutputConfig {
    pub fn from_settings(s: &AppSettings) -> Self {
        let mode = match s.output_mode_index {
            1 => OutputMode::OutputFolder,
            2 => OutputMode::OverwriteOriginal,
            _ => OutputMode::SameFolderWithSuffix,
        };
        let suffix = s.output_suffix.trim();
        Self {
            mode,
            output_directory: s.output_directory.trim().to_string(),
            preserve_folder_structure: s.preserve_folder_structure,
            suffix: if suffix.is_empty() {
                "_min".to_string()
            } else {
                suffix.to_string()
            },
            backup_to_recycle_bin: s.backup_to_recycle_bin,
            preserve_timestamps: s.preserve_timestamps,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompressionOutput {
    pub status: StatusCode,
    pub detected_format: ImageFormat,
    pub data: Option<Vec<u8>>,
    pub error_message: Option<String>,
    pub width: u32,
    pub height: u32,
    pub original_color_type: ColorTypeCode,
    pub output_color_type: ColorTypeCode,
    pub palette_colors: u16,
    pub selected_colors: u16,
    pub achieved_ssim2: Option<f32>,
    pub selected_quality: Option<f32>,
    pub decision_flags: u32,
}

#[derive(Debug, Clone)]
pub struct DecodedRgba {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct DiffMetrics {
    pub changed_pixel_percent: f64,
    pub max_channel_delta: u8,
}

#[derive(Debug, Clone)]
pub struct DiscoveredImage {
    pub full_path: PathBuf,
    pub base_root: Option<PathBuf>,
    pub original_size: u64,
}

struct ResultGuard(CompressResult);
impl Drop for ResultGuard {
    fn drop(&mut self) {
        unsafe {
            oripix_core::free_result_buffers(&mut self.0);
        }
    }
}

struct DecodedGuard(DecodedImageResult);
impl Drop for DecodedGuard {
    fn drop(&mut self) {
        unsafe {
            oripix_core::free_decoded_buffers(&mut self.0);
        }
    }
}

pub fn abi_version() -> u32 {
    oripix_core::abi_version()
}

pub fn parse_status_code(raw: i32) -> StatusCode {
    match raw {
        0 => StatusCode::Ok,
        1 => StatusCode::FallbackOriginal,
        2 => StatusCode::FallbackLossless,
        -1 => StatusCode::ErrInvalidArg,
        -2 => StatusCode::ErrUnsupportedFormat,
        -3 => StatusCode::ErrDecodeFailed,
        -4 => StatusCode::ErrEncodeFailed,
        -5 => StatusCode::ErrCancelled,
        -6 => StatusCode::ErrAbiMismatch,
        _ => StatusCode::ErrInternalPanic,
    }
}

pub fn parse_image_format(raw: u32) -> ImageFormat {
    match raw {
        1 => ImageFormat::Png,
        2 => ImageFormat::Jpeg,
        3 => ImageFormat::WebP,
        4 => ImageFormat::Tiff,
        5 => ImageFormat::Bmp,
        6 => ImageFormat::Gif,
        _ => ImageFormat::Auto,
    }
}

pub fn parse_color_type(raw: u32) -> ColorTypeCode {
    match raw {
        1 => ColorTypeCode::Grayscale,
        2 => ColorTypeCode::Rgb,
        3 => ColorTypeCode::Indexed,
        4 => ColorTypeCode::GrayscaleAlpha,
        5 => ColorTypeCode::Rgba,
        6 => ColorTypeCode::Cmyk,
        _ => ColorTypeCode::Unknown,
    }
}

pub fn color_type_name(ct: ColorTypeCode) -> &'static str {
    match ct {
        ColorTypeCode::Grayscale => "Gray",
        ColorTypeCode::Rgb => "RGB",
        ColorTypeCode::Indexed => "Indexed",
        ColorTypeCode::GrayscaleAlpha => "GrayA",
        ColorTypeCode::Rgba => "RGBA",
        ColorTypeCode::Cmyk => "CMYK",
        ColorTypeCode::Unknown => "Unknown",
    }
}

pub fn format_short_name(fmt: ImageFormat) -> &'static str {
    match fmt {
        ImageFormat::Png => "PNG",
        ImageFormat::Jpeg => "JPEG",
        ImageFormat::WebP => "WebP",
        ImageFormat::Tiff => "TIFF",
        ImageFormat::Bmp => "BMP",
        ImageFormat::Gif => "GIF",
        ImageFormat::Auto => "IMG",
    }
}

struct ProgressTrampoline<'a> {
    cb: &'a dyn Fn(u32, u8),
    cancel: &'a AtomicBool,
}

unsafe extern "C" fn progress_trampoline_fn(
    stage: u32,
    percent: u8,
    user_data: *mut c_void,
) -> u8 {
    if user_data.is_null() {
        return 0;
    }
    let ctx = unsafe { &*(user_data as *const ProgressTrampoline<'_>) };
    (ctx.cb)(stage, percent);
    u8::from(ctx.cancel.load(Ordering::Relaxed))
}

/// Directly calls `oripix_core::compress_image` in-process with safe RAII memory management.
pub fn compress_bytes(
    input: &[u8],
    config: &CompressionConfig,
    cancel: &AtomicBool,
    on_progress: Option<&dyn Fn(u32, u8)>,
) -> CompressionOutput {
    let cancel_ptr = (cancel as *const AtomicBool).cast::<u8>();

    let mut trampoline = on_progress.map(|cb| ProgressTrampoline { cb, cancel });
    let (progress_cb, user_data): (oripix_core::types::ProgressCallback, *mut c_void) =
        match trampoline.as_mut() {
            Some(ctx) => (
                Some(progress_trampoline_fn),
                (ctx as *mut ProgressTrampoline<'_>).cast::<c_void>(),
            ),
            None => (None, std::ptr::null_mut()),
        };

    let req = config.to_request(cancel_ptr, progress_cb, user_data);
    let guard = ResultGuard(oripix_core::compress_image(input, &req));
    let r = &guard.0;

    let data = if !r.output_ptr.is_null() && r.output_len > 0 {
        let slice = unsafe { std::slice::from_raw_parts(r.output_ptr, r.output_len) };
        Some(slice.to_vec())
    } else {
        None
    };

    let error_message = if !r.error_msg_ptr.is_null() && r.error_msg_len > 0 {
        let slice = unsafe { std::slice::from_raw_parts(r.error_msg_ptr, r.error_msg_len) };
        Some(String::from_utf8_lossy(slice).into_owned())
    } else {
        None
    };

    let achieved_ssim2 =
        ((r.decision_flags & DECISION_METRIC_COMPUTED) != 0).then_some(r.achieved_ssim2);
    let selected_quality = (r.selected_quality > 0.0).then_some(r.selected_quality);

    CompressionOutput {
        status: parse_status_code(r.status),
        detected_format: parse_image_format(r.detected_format),
        data,
        error_message,
        width: r.width,
        height: r.height,
        original_color_type: parse_color_type(r.original_color_type),
        output_color_type: parse_color_type(r.output_color_type),
        palette_colors: r.palette_colors,
        selected_colors: r.selected_colors,
        achieved_ssim2,
        selected_quality,
        decision_flags: r.decision_flags,
    }
}

/// Directly decodes any supported image format to RGBA8 using `oripix_core`.
pub fn decode_rgba(input: &[u8]) -> Result<DecodedRgba, String> {
    let guard = DecodedGuard(oripix_core::decode_image_rgba(input));
    let r = &guard.0;
    if r.status != StatusCode::Ok as i32 || r.rgba_ptr.is_null() || r.rgba_len == 0 {
        let msg = if !r.error_msg_ptr.is_null() && r.error_msg_len > 0 {
            let slice = unsafe { std::slice::from_raw_parts(r.error_msg_ptr, r.error_msg_len) };
            String::from_utf8_lossy(slice).into_owned()
        } else {
            "Failed to decode image".to_string()
        };
        return Err(msg);
    }
    let slice = unsafe { std::slice::from_raw_parts(r.rgba_ptr, r.rgba_len) };
    Ok(DecodedRgba {
        width: r.width,
        height: r.height,
        rgba: slice.to_vec(),
    })
}

/// Converts RGBA8 pixels to GPUI's required BGRA8 `RenderImage`.
pub fn rgba_to_render_image(rgba: &[u8], width: u32, height: u32) -> Option<Arc<RenderImage>> {
    if width == 0 || height == 0 {
        return None;
    }
    let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    if rgba.len() < expected {
        return None;
    }
    let mut bgra = Vec::with_capacity(expected);
    for px in rgba[..expected].as_chunks::<4>().0 {
        bgra.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
    let img = image::RgbaImage::from_raw(width, height, bgra)?;
    let frame = image::Frame::new(img);
    Some(Arc::new(RenderImage::new(smallvec![frame])))
}

/// Generates a square center-cropped thumbnail `RenderImage` (BGRA8) for the queue list.
pub fn make_thumbnail(rgba: &[u8], width: u32, height: u32, size_px: u32) -> Option<Arc<RenderImage>> {
    if width == 0 || height == 0 || size_px == 0 {
        return None;
    }
    let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    if rgba.len() < expected {
        return None;
    }
    let src_min = width.min(height);
    let ox = (width - src_min) / 2;
    let oy = (height - src_min) / 2;

    let mut bgra = Vec::with_capacity((size_px * size_px * 4) as usize);
    for y in 0..size_px {
        let sy = oy + ((y as u64 * src_min as u64) / size_px as u64) as u32;
        let row_base = (sy as usize) * (width as usize) * 4;
        for x in 0..size_px {
            let sx = ox + ((x as u64 * src_min as u64) / size_px as u64) as u32;
            let idx = row_base + (sx as usize) * 4;
            bgra.extend_from_slice(&[rgba[idx + 2], rgba[idx + 1], rgba[idx], rgba[idx + 3]]);
        }
    }
    let img = image::RgbaImage::from_raw(size_px, size_px, bgra)?;
    Some(Arc::new(RenderImage::new(smallvec![image::Frame::new(img)])))
}

/// Generates the perceptual difference heatmap `RenderImage` (BGRA8) + diff metrics.
/// When `after` has been resized, `before` is resampled to `after`'s dimensions for accurate alignment.
pub fn generate_diff_heatmap(
    before: &DecodedRgba,
    after: &DecodedRgba,
) -> (Option<Arc<RenderImage>>, DiffMetrics) {
    if before.width == 0 || before.height == 0 || after.width == 0 || after.height == 0 {
        return (None, DiffMetrics::default());
    }

    let resized_before;
    let before_ref: &DecodedRgba = if before.width != after.width || before.height != after.height {
        let Some(src) = image::RgbaImage::from_raw(before.width, before.height, before.rgba.clone())
        else {
            return (None, DiffMetrics::default());
        };
        let scaled = image::imageops::resize(
            &src,
            after.width,
            after.height,
            image::imageops::FilterType::Triangle,
        );
        resized_before = DecodedRgba {
            width: after.width,
            height: after.height,
            rgba: scaled.into_raw(),
        };
        &resized_before
    } else {
        before
    };

    let w = before_ref.width.min(after.width);
    let h = before_ref.height.min(after.height);
    if w == 0 || h == 0 {
        return (None, DiffMetrics::default());
    }

    let mut bgra = Vec::with_capacity((w as usize) * (h as usize) * 4);
    let total_pixels = (w as u64) * (h as u64);
    let mut changed_pixels = 0u64;
    let mut max_delta = 0u8;

    for y in 0..h as usize {
        let b_row = y * (before_ref.width as usize) * 4;
        let a_row = y * (after.width as usize) * 4;
        for x in 0..w as usize {
            let bi = b_row + x * 4;
            let ai = a_row + x * 4;
            let dr = before_ref.rgba[bi].abs_diff(after.rgba[ai]);
            let dg = before_ref.rgba[bi + 1].abs_diff(after.rgba[ai + 1]);
            let db = before_ref.rgba[bi + 2].abs_diff(after.rgba[ai + 2]);
            let da = before_ref.rgba[bi + 3].abs_diff(after.rgba[ai + 3]);

            let pixel_max = dr.max(dg).max(db).max(da);
            if pixel_max > 0 {
                changed_pixels += 1;
                if pixel_max > max_delta {
                    max_delta = pixel_max;
                }
                let v = (u16::from(pixel_max) * 8).min(255) as u8;
                let (b, g, r) = if v < 128 {
                    let t = f32::from(v) / 127.0;
                    (
                        (220.0 * (1.0 - t)) as u8,
                        (210.0 + 20.0 * t) as u8,
                        (40.0 + 215.0 * t) as u8,
                    )
                } else {
                    let t = f32::from(v - 128) / 127.0;
                    ((140.0 * t) as u8, (230.0 * (1.0 - t)) as u8, 255u8)
                };
                bgra.extend_from_slice(&[b, g, r, 255]);
            } else {
                bgra.extend_from_slice(&[30, 22, 18, 255]);
            }
        }
    }

    let changed_pct = if total_pixels > 0 {
        (changed_pixels as f64 / total_pixels as f64) * 100.0
    } else {
        0.0
    };
    let img = image::RgbaImage::from_raw(w, h, bgra)
        .map(|i| Arc::new(RenderImage::new(smallvec![image::Frame::new(i)])));
    (
        img,
        DiffMetrics {
            changed_pixel_percent: changed_pct,
            max_channel_delta: max_delta,
        },
    )
}

pub fn is_supported_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "jfif" | "webp" | "tif" | "tiff" | "bmp" | "gif"
    )
}

pub fn guess_format_from_extension(path: &Path) -> ImageFormat {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return ImageFormat::Auto;
    };
    match ext.to_ascii_lowercase().as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" | "jfif" => ImageFormat::Jpeg,
        "webp" => ImageFormat::WebP,
        "tif" | "tiff" => ImageFormat::Tiff,
        "bmp" => ImageFormat::Bmp,
        "gif" => ImageFormat::Gif,
        _ => ImageFormat::Auto,
    }
}

pub fn normalize_key(path: &Path) -> String {
    path.to_string_lossy().to_ascii_lowercase()
}

pub fn discover_images(input_paths: &[PathBuf], existing_keys: &HashSet<String>) -> Vec<DiscoveredImage> {
    let mut seen = existing_keys.clone();
    let mut out = Vec::new();

    for raw in input_paths {
        let Ok(meta) = fs::symlink_metadata(raw) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_file() {
            if is_supported_extension(raw) {
                let key = normalize_key(raw);
                if seen.insert(key) {
                    out.push(DiscoveredImage {
                        full_path: raw.clone(),
                        base_root: None,
                        original_size: meta.len(),
                    });
                }
            }
        } else if meta.is_dir() {
            walk_dir_recursive(raw, raw, &mut seen, &mut out);
        }
    }
    out
}

fn walk_dir_recursive(
    dir: &Path,
    base_root: &Path,
    seen: &mut HashSet<String>,
    out: &mut Vec<DiscoveredImage>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            walk_dir_recursive(&path, base_root, seen, out);
        } else if meta.is_file() && is_supported_extension(&path) {
            let key = normalize_key(&path);
            if seen.insert(key) {
                out.push(DiscoveredImage {
                    full_path: path,
                    base_root: Some(base_root.to_path_buf()),
                    original_size: meta.len(),
                });
            }
        }
    }
}

pub fn resolve_output_path(
    source_path: &Path,
    base_root: Option<&Path>,
    options: &OutputConfig,
    resolved_format: ImageFormat,
) -> Result<PathBuf, String> {
    let ext = resolve_extension(source_path, resolved_format);
    let stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("image");

    match options.mode {
        OutputMode::OverwriteOriginal => {
            let dir = source_path.parent().unwrap_or_else(|| Path::new(""));
            Ok(dir.join(format!("{stem}{ext}")))
        }
        OutputMode::SameFolderWithSuffix => {
            let dir = source_path.parent().unwrap_or_else(|| Path::new(""));
            let suffix = if options.suffix.trim().is_empty() {
                "_min"
            } else {
                options.suffix.trim()
            };
            Ok(dir.join(format!("{stem}{suffix}{ext}")))
        }
        OutputMode::OutputFolder => {
            if options.output_directory.trim().is_empty() {
                return Err("error.output_folder_not_specified".to_string());
            }
            let out_root = PathBuf::from(&options.output_directory);
            let file_name = format!("{stem}{ext}");
            if options.preserve_folder_structure
                && let Some(root) = base_root
                && let Ok(rel) = source_path.strip_prefix(root)
                && let Some(rel_dir) = rel.parent()
                && !rel_dir.as_os_str().is_empty()
            {
                return Ok(out_root.join(rel_dir).join(file_name));
            }
            Ok(out_root.join(file_name))
        }
    }
}

fn resolve_extension(source_path: &Path, resolved_format: ImageFormat) -> String {
    let source_ext = source_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();

    if resolved_format == ImageFormat::Auto {
        return source_ext;
    }
    if guess_format_from_extension(source_path) == resolved_format {
        return source_ext;
    }
    match resolved_format {
        ImageFormat::Png => ".png".to_string(),
        ImageFormat::Jpeg => ".jpg".to_string(),
        ImageFormat::WebP => ".webp".to_string(),
        ImageFormat::Tiff => ".tif".to_string(),
        ImageFormat::Bmp => ".bmp".to_string(),
        ImageFormat::Gif => ".gif".to_string(),
        ImageFormat::Auto => source_ext,
    }
}

fn unique_temp_path(dest_path: &Path) -> PathBuf {
    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(
        "{}.oripix.{}.{seq}.tmp",
        dest_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("out"),
        std::process::id()
    );
    dest_path.with_file_name(tmp_name)
}

pub fn write_output_safely(
    source_path: &Path,
    dest_path: &Path,
    data: &[u8],
    options: &OutputConfig,
    original_mtime: Option<SystemTime>,
) -> Result<(), String> {
    if let Some(parent) = dest_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create output folder: {e}"))?;
    }

    let is_overwrite = normalize_key(source_path) == normalize_key(dest_path);
    let tmp_path = unique_temp_path(dest_path);
    fs::write(&tmp_path, data).map_err(|e| format!("Failed to write temp file: {e}"))?;

    if is_overwrite
        && options.backup_to_recycle_bin
        && let Err(err) = win32::move_to_recycle_bin(source_path)
    {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, dest_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Failed to replace target file: {err}"));
    }

    if options.preserve_timestamps
        && let Some(mtime) = original_mtime
        && let Ok(file) = fs::OpenOptions::new().write(true).open(dest_path)
    {
        let _ = file.set_modified(mtime);
    }
    Ok(())
}

// ============================================================================
// Formatting helpers (exact C# FormattingHelper parity)
// ============================================================================

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut idx = 0usize;
    while value >= 1024.0 && idx < UNITS.len() - 1 {
        value /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        let s = format!("{value:.2}");
        let trimmed = s.trim_end_matches('0').trim_end_matches('.');
        format!("{trimmed} {}", UNITS[idx])
    }
}

pub fn format_savings_percent(original: u64, output: u64) -> String {
    if original == 0 {
        return "0.0%".to_string();
    }
    let ratio = (original as f64 - output as f64) / (original as f64) * 100.0;
    if ratio >= 0.0 {
        format!("-{ratio:.1}%")
    } else {
        format!("+{:.1}%", ratio.abs())
    }
}

pub fn format_perceptual_quality_label(loc: &Localizer, ssim2: f32) -> String {
    if ssim2 >= 99.9 {
        return loc.get("quality.lossless_100").to_string();
    }
    let tier_key = if ssim2 >= 88.0 {
        "quality.tier_near_lossless"
    } else if ssim2 >= 80.0 {
        "quality.tier_high"
    } else if ssim2 >= 72.0 {
        "quality.tier_balanced"
    } else {
        "quality.tier_compact"
    };
    let score = format!("{ssim2:.1}");
    loc.fmt2("quality.score_label", &score, loc.get(tier_key))
}

pub fn format_decision_summary(
    loc: &Localizer,
    fmt: ImageFormat,
    selected_quality: Option<f32>,
    selected_colors: u16,
    palette_colors: u16,
    flags: u32,
) -> String {
    if (flags & DECISION_SMART_USED) == 0 {
        return String::new();
    }
    let body = match fmt {
        ImageFormat::Png => {
            if (flags & DECISION_PNG_LOW_COLORS_LOSSLESS) != 0 {
                loc.get("decision.png_low_colors").to_string()
            } else if (flags & DECISION_PNG_FALLBACK_LOSSLESS_QUALITY) != 0 {
                loc.get("decision.png_lossless_guard").to_string()
            } else {
                let colors = if selected_colors > 0 {
                    selected_colors
                } else {
                    palette_colors
                };
                if colors > 0 {
                    let c = colors.to_string();
                    if (flags & DECISION_TEXT_GUARD_APPLIED) != 0 {
                        loc.fmt1("decision.png_colors_text_guard", &c)
                    } else {
                        loc.fmt1("decision.png_colors", &c)
                    }
                } else {
                    loc.get("decision.png_lossless").to_string()
                }
            }
        }
        ImageFormat::WebP => {
            if (flags & DECISION_WEBP_CHOSE_LOSSLESS) != 0 {
                loc.get("decision.webp_lossless").to_string()
            } else if let Some(q) = selected_quality {
                loc.fmt1("decision.webp_quality", &format!("{q:.0}"))
            } else {
                loc.get("decision.optimized").to_string()
            }
        }
        ImageFormat::Jpeg => {
            if let Some(q) = selected_quality {
                let qs = format!("{q:.0}");
                if (flags & DECISION_TEXT_GUARD_APPLIED) != 0 {
                    loc.fmt1("decision.jpeg_quality_text_guard", &qs)
                } else {
                    loc.fmt1("decision.jpeg_quality", &qs)
                }
            } else {
                loc.get("decision.optimized").to_string()
            }
        }
        ImageFormat::Tiff => loc.get("decision.tiff_lossless").to_string(),
        _ => loc.get("decision.optimized").to_string(),
    };

    let prefix_key = if (flags & DECISION_TARGET_SIZE_UNREACHABLE) != 0 {
        "decision.prefix_target_unreachable"
    } else if (flags & DECISION_TARGET_SIZE_USED) != 0 {
        "decision.prefix_target_met"
    } else if (flags & DECISION_FORMAT_AUTO_SELECTED) != 0 {
        "decision.prefix_best"
    } else if (flags & DECISION_FAST_PREVIEW_ESTIMATE) != 0 {
        "decision.prefix_est"
    } else {
        "decision.prefix_auto"
    };
    let summary = loc.fmt2("decision.with_prefix", loc.get(prefix_key), &body);
    if (flags & DECISION_RESIZED) != 0 {
        format!("{summary} · {}", loc.get("decision.resized_tag"))
    } else {
        summary
    }
}

pub fn format_queue_decision_tag(
    loc: &Localizer,
    fmt: ImageFormat,
    selected_quality: Option<f32>,
    selected_colors: u16,
    flags: u32,
    achieved_ssim2: Option<f32>,
) -> String {
    if (flags & DECISION_SMART_USED) == 0 {
        return String::new();
    }
    let auto_fmt = (flags & DECISION_FORMAT_AUTO_SELECTED) != 0;
    let core = match fmt {
        ImageFormat::Png if (flags & DECISION_PNG_LOW_COLORS_LOSSLESS) != 0 => {
            if auto_fmt {
                loc.get("decision.queue_auto_png_lossless").to_string()
            } else {
                loc.get("decision.queue_png_low_colors").to_string()
            }
        }
        ImageFormat::Png if (flags & DECISION_PNG_FALLBACK_LOSSLESS_QUALITY) != 0 => {
            if auto_fmt {
                loc.get("decision.queue_auto_png_lossless").to_string()
            } else {
                loc.get("decision.queue_lossless_guard").to_string()
            }
        }
        ImageFormat::Png if selected_colors > 0 => {
            let c = selected_colors.to_string();
            if auto_fmt {
                loc.fmt1("decision.queue_auto_png_colors", &c)
            } else {
                loc.fmt1("decision.queue_png_colors", &c)
            }
        }
        ImageFormat::WebP if (flags & DECISION_WEBP_CHOSE_LOSSLESS) != 0 => {
            if auto_fmt {
                loc.get("decision.queue_auto_webp_lossless").to_string()
            } else {
                loc.get("decision.queue_webp_lossless").to_string()
            }
        }
        ImageFormat::WebP if selected_quality.is_some() => {
            let q = selected_quality.unwrap_or(0.0);
            if auto_fmt {
                format!("→WebP Q{q:.0}")
            } else {
                format!("Q{q:.0}")
            }
        }
        ImageFormat::Jpeg if selected_quality.is_some() => {
            let q = selected_quality.unwrap_or(0.0);
            if auto_fmt {
                format!("→JPG Q{q:.0}")
            } else {
                format!("Q{q:.0}")
            }
        }
        _ => String::new(),
    };

    let tag = if let Some(ssim2) = achieved_ssim2 {
        let q_text = if ssim2 >= 99.9 {
            loc.get("decision.queue_score_100").to_string()
        } else {
            loc.fmt1("decision.queue_score", &format!("{ssim2:.0}"))
        };
        if core.is_empty() {
            q_text
        } else {
            format!("{core} · {q_text}")
        }
    } else {
        core
    };

    if (flags & DECISION_TARGET_SIZE_UNREACHABLE) != 0 {
        let warn = loc.get("decision.queue_target_unreachable");
        if tag.is_empty() {
            warn.to_string()
        } else {
            format!("{warn} · {tag}")
        }
    } else {
        tag
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueSortMode {
    AddedOrder = 0,
    SavingsDesc = 1,
    SavingsAsc = 2,
    SizeDesc = 3,
}

impl QueueSortMode {
    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::SavingsDesc,
            2 => Self::SavingsAsc,
            3 => Self::SizeDesc,
            _ => Self::AddedOrder,
        }
    }
}

/// Computes compression savings ratio in `(-inf, 1.0]`. Positive means smaller output.
pub fn savings_ratio(original: u64, output: u64) -> f64 {
    if original == 0 {
        return 0.0;
    }
    (original as f64 - output as f64) / (original as f64)
}

/// Pure deterministic sorting of queue items by `QueueSortMode` with stable ID tie-breaking.
pub fn sort_queue_refs<T, F>(items: &mut [&T], mode: QueueSortMode, key_fn: F)
where
    F: Fn(&T) -> (u64, u64, Option<u64>), // (id, original_size, output_size)
{
    match mode {
        QueueSortMode::AddedOrder => {
            items.sort_by_key(|item| key_fn(item).0);
        }
        QueueSortMode::SavingsDesc => {
            items.sort_by(|a, b| {
                let (id_a, orig_a, out_a) = key_fn(a);
                let (id_b, orig_b, out_b) = key_fn(b);
                match (out_a, out_b) {
                    (Some(oa), Some(ob)) => savings_ratio(orig_b, ob)
                        .total_cmp(&savings_ratio(orig_a, oa))
                        .then_with(|| id_a.cmp(&id_b)),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => id_a.cmp(&id_b),
                }
            });
        }
        QueueSortMode::SavingsAsc => {
            items.sort_by(|a, b| {
                let (id_a, orig_a, out_a) = key_fn(a);
                let (id_b, orig_b, out_b) = key_fn(b);
                match (out_a, out_b) {
                    (Some(oa), Some(ob)) => savings_ratio(orig_a, oa)
                        .total_cmp(&savings_ratio(orig_b, ob))
                        .then_with(|| id_a.cmp(&id_b)),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => id_a.cmp(&id_b),
                }
            });
        }
        QueueSortMode::SizeDesc => {
            items.sort_by(|a, b| {
                let (id_a, orig_a, out_a) = key_fn(a);
                let (id_b, orig_b, out_b) = key_fn(b);
                let eff_a = out_a.unwrap_or(orig_a);
                let eff_b = out_b.unwrap_or(orig_b);
                eff_b
                    .cmp(&eff_a)
                    .then_with(|| orig_b.cmp(&orig_a))
                    .then_with(|| id_a.cmp(&id_b))
            });
        }
    }
}

pub fn format_error_message(loc: &Localizer, status: StatusCode, raw: Option<&str>) -> String {
    let key = match status {
        StatusCode::ErrInvalidArg => Some("error.native.invalid_arg"),
        StatusCode::ErrUnsupportedFormat => Some("error.native.unsupported_format"),
        StatusCode::ErrDecodeFailed => Some("error.native.decode_failed"),
        StatusCode::ErrEncodeFailed => Some("error.native.encode_failed"),
        StatusCode::ErrCancelled => Some("error.cancelled"),
        StatusCode::ErrAbiMismatch => Some("error.native.abi_mismatch"),
        StatusCode::ErrInternalPanic => Some("error.native.internal_panic"),
        _ => None,
    };
    let Some(k) = key else {
        return raw.unwrap_or_default().to_string();
    };
    let localized = loc.get(k);
    if status == StatusCode::ErrCancelled {
        return localized.to_string();
    }
    if let Some(detail) = raw.map(str::trim).filter(|d| !d.is_empty())
        && !detail.eq_ignore_ascii_case(localized)
    {
        return loc.fmt2("error.with_detail", localized, detail);
    }
    localized.to_string()
}

pub fn default_parallelism() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get().saturating_sub(1).max(1))
        .unwrap_or(2)
}

pub fn format_elapsed_secs(d: Duration) -> String {
    format!("{:.1}", d.as_secs_f64())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_bytes_and_savings_match_expected() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1 KB");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_savings_percent(1000, 400), "-60.0%");
        assert_eq!(format_savings_percent(1000, 1100), "+10.0%");
    }

    #[test]
    fn output_path_resolver_covers_all_modes() {
        let src = Path::new(r"C:\photos\sub\cat.png");
        let root = Path::new(r"C:\photos");

        let same = OutputConfig {
            mode: OutputMode::SameFolderWithSuffix,
            output_directory: String::new(),
            preserve_folder_structure: true,
            suffix: "_min".into(),
            backup_to_recycle_bin: true,
            preserve_timestamps: true,
        };
        assert_eq!(
            resolve_output_path(src, Some(root), &same, ImageFormat::WebP).unwrap(),
            PathBuf::from(r"C:\photos\sub\cat_min.webp")
        );

        let folder = OutputConfig {
            mode: OutputMode::OutputFolder,
            output_directory: r"C:\out".into(),
            ..same.clone()
        };
        assert_eq!(
            resolve_output_path(src, Some(root), &folder, ImageFormat::Png).unwrap(),
            PathBuf::from(r"C:\out\sub\cat.png")
        );

        let overwrite = OutputConfig {
            mode: OutputMode::OverwriteOriginal,
            ..same
        };
        assert_eq!(
            resolve_output_path(src, None, &overwrite, ImageFormat::Png).unwrap(),
            PathBuf::from(r"C:\photos\sub\cat.png")
        );
    }

    #[test]
    fn direct_oripix_core_compress_and_diff_heatmap_work() {
        let w = 48u32;
        let h = 48u32;
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                rgba.extend_from_slice(&[(x * 5) as u8, (y * 5) as u8, 120, 255]);
            }
        }
        let frame = oripix_core::decoded::DecodedFrame {
            width: w,
            height: h,
            rgba: rgba.clone(),
            has_alpha: false,
            original_color_type: ColorTypeCode::Rgb,
            icc_profile: None,
            exif: None,
        };
        let png_bytes =
            oripix_core::png_codec::encode_frame_to_png(&frame, &CompressionConfig::lossless_png_request())
                .unwrap()
                .0;

        let settings = AppSettings {
            output_format_index: 2, // JPEG
            ..AppSettings::default()
        };
        let cfg = CompressionConfig::from_settings(&settings, true);
        let cancel = AtomicBool::new(false);
        let out = compress_bytes(&png_bytes, &cfg, &cancel, None);
        assert_eq!(out.status, StatusCode::Ok);
        assert_eq!(out.detected_format, ImageFormat::Jpeg);
        let jpeg_bytes = out.data.unwrap();
        let after = decode_rgba(&jpeg_bytes).unwrap();
        let before = DecodedRgba {
            width: w,
            height: h,
            rgba,
        };
        let (diff_img, metrics) = generate_diff_heatmap(&before, &after);
        assert!(diff_img.is_some());
        assert!(metrics.changed_pixel_percent >= 0.0);
    }

    #[test]
    fn write_output_safely_writes_atomically_and_overwrites_without_recycle() {
        let dir = std::env::temp_dir().join(format!("oripix_write_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("sample.png");
        let dst = dir.join("sample_min.png");
        fs::write(&src, b"original-bytes").unwrap();

        let opts = OutputConfig {
            mode: OutputMode::SameFolderWithSuffix,
            output_directory: String::new(),
            preserve_folder_structure: true,
            suffix: "_min".into(),
            backup_to_recycle_bin: false,
            preserve_timestamps: true,
        };
        write_output_safely(&src, &dst, b"compressed-bytes", &opts, None).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"compressed-bytes");

        // Overwrite in place without recycle bin
        write_output_safely(&src, &src, b"replaced-bytes", &opts, None).unwrap();
        assert_eq!(fs::read(&src).unwrap(), b"replaced-bytes");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn queue_sort_modes_order_deterministically() {
        struct Stub {
            id: u64,
            orig: u64,
            out: Option<u64>,
        }
        let items = [
            Stub { id: 1, orig: 1000, out: Some(500) },  // -50%, eff 500
            Stub { id: 2, orig: 2000, out: Some(400) },  // -80%, eff 400
            Stub { id: 3, orig: 1500, out: Some(1200) }, // -20%, eff 1200
            Stub { id: 4, orig: 3000, out: None },       // pending, eff 3000
        ];

        let mut refs: Vec<&Stub> = items.iter().collect();
        sort_queue_refs(&mut refs, QueueSortMode::AddedOrder, |s| (s.id, s.orig, s.out));
        assert_eq!(refs.iter().map(|s| s.id).collect::<Vec<_>>(), vec![1, 2, 3, 4]);

        sort_queue_refs(&mut refs, QueueSortMode::SavingsDesc, |s| (s.id, s.orig, s.out));
        assert_eq!(refs.iter().map(|s| s.id).collect::<Vec<_>>(), vec![2, 1, 3, 4]);

        sort_queue_refs(&mut refs, QueueSortMode::SavingsAsc, |s| (s.id, s.orig, s.out));
        assert_eq!(refs.iter().map(|s| s.id).collect::<Vec<_>>(), vec![3, 1, 2, 4]);

        sort_queue_refs(&mut refs, QueueSortMode::SizeDesc, |s| (s.id, s.orig, s.out));
        assert_eq!(refs.iter().map(|s| s.id).collect::<Vec<_>>(), vec![4, 3, 1, 2]);
    }
}
