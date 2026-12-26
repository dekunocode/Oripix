use core::ffi::c_void;

pub const ABI_VERSION: u32 = 4;

pub const CAP_PNG: u32 = 1 << 0;
pub const CAP_JPEG: u32 = 1 << 1;
pub const CAP_WEBP: u32 = 1 << 2;
pub const CAP_TIFF: u32 = 1 << 3;
pub const CAP_BMP: u32 = 1 << 4;
pub const CAP_GIF: u32 = 1 << 5;
pub const CAP_SMART_AUTO: u32 = 1 << 6;
pub const CAP_WEBP_METADATA: u32 = 1 << 7;

pub const SMART_MODE_OFF: u8 = 0;
pub const SMART_MODE_FAST_PREVIEW: u8 = 1;
pub const SMART_MODE_ACCURATE: u8 = 2;

pub const TEXT_GUARD_AUTO: u8 = 0;
pub const TEXT_GUARD_FORCE_ON: u8 = 1;
pub const TEXT_GUARD_OFF: u8 = 2;

pub const DECISION_SMART_USED: u32 = 1 << 0;
pub const DECISION_PNG_FALLBACK_LOSSLESS_QUALITY: u32 = 1 << 1;
pub const DECISION_PNG_LOW_COLORS_LOSSLESS: u32 = 1 << 2;
pub const DECISION_WEBP_CHOSE_LOSSLESS: u32 = 1 << 3;
pub const DECISION_TEXT_GUARD_APPLIED: u32 = 1 << 4;
pub const DECISION_FAST_PREVIEW_ESTIMATE: u32 = 1 << 5;
pub const DECISION_METRIC_COMPUTED: u32 = 1 << 6;
pub const DECISION_FORMAT_AUTO_SELECTED: u32 = 1 << 7;
pub const DECISION_TARGET_SIZE_USED: u32 = 1 << 8;
pub const DECISION_TARGET_SIZE_UNREACHABLE: u32 = 1 << 9;
pub const DECISION_RESIZED: u32 = 1 << 10;

#[repr(i32)]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum StatusCode {
    Ok = 0,
    FallbackOriginal = 1,
    FallbackLossless = 2,
    ErrInvalidArg = -1,
    ErrUnsupportedFormat = -2,
    ErrDecodeFailed = -3,
    ErrEncodeFailed = -4,
    ErrCancelled = -5,
    ErrAbiMismatch = -6,
    ErrInternalPanic = -99,
}

#[repr(u32)]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum ImageFormat {
    Auto = 0,
    Png = 1,
    Jpeg = 2,
    WebP = 3,
    Tiff = 4,
    Bmp = 5,
    Gif = 6,
}

#[repr(u32)]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum MetadataPolicy {
    StripAll = 0,
    KeepColorProfile = 1,
    KeepAllSafe = 2,
}

#[repr(u32)]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum ColorTypeCode {
    Unknown = 0,
    Grayscale = 1,
    Rgb = 2,
    Indexed = 3,
    GrayscaleAlpha = 4,
    Rgba = 5,
    Cmyk = 6,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct PngOptions {
    pub lossy_enabled: u8,
    pub optimization_level: u8,
    pub zopfli_enabled: u8,
    pub _pad0: u8,
    pub max_colors: u16,
    pub _pad1: u16,
    pub dithering_level: f32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct JpegOptions {
    pub quality: f32,
    pub progressive: u8,
    pub chroma_subsampling: u8, // 0 = 4:2:0, 1 = 4:2:2, 2 = 4:4:4
    pub optimize_coding: u8,
    pub _pad: u8,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct WebPOptions {
    pub lossless: u8,
    pub method: u8, // 0..=6
    pub _pad: [u8; 2],
    pub quality: f32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct TiffOptions {
    pub compression: u8, // 0 = Deflate, 1 = Lzw, 2 = PackBits, 3 = Uncompressed
    pub deflate_level: u8,
    pub _pad: [u8; 2],
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AllFormatOptions {
    pub png: PngOptions,
    pub jpeg: JpegOptions,
    pub webp: WebPOptions,
    pub tiff: TiffOptions,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub struct SmartOptions {
    pub mode: u8,
    pub compute_metric: u8,
    pub text_guard: u8,
    pub format_auto_select: u8,
    pub target_ssim2: f32,
    pub min_quality: f32,
    pub max_quality: f32,
    pub target_size_bytes: u32,
    pub max_long_edge: u32,
}

pub type ProgressCallback =
    Option<unsafe extern "C" fn(stage: u32, percent: u8, user_data: *mut c_void) -> u8>;

#[repr(C)]
pub struct CompressRequest {
    pub struct_size: u32,
    pub abi_version: u32,
    pub input_format: u32,
    pub output_format: u32,
    pub metadata_policy: u32,
    pub fallback_if_larger: u8,
    pub _pad: [u8; 3],
    pub options: AllFormatOptions,
    pub smart: SmartOptions,
    pub cancel_flag: *const u8,
    pub progress_cb: ProgressCallback,
    pub user_data: *mut c_void,
}

#[repr(C)]
pub struct CompressResult {
    pub status: i32,
    pub detected_format: u32, // Resolved output ImageFormat (or detected input format on fallback/error)
    pub output_ptr: *mut u8,
    pub output_len: usize,
    pub output_cap: usize,
    pub error_msg_ptr: *mut u8,
    pub error_msg_len: usize,
    pub error_msg_cap: usize,
    pub width: u32,
    pub height: u32,
    pub original_color_type: u32,
    pub output_color_type: u32,
    pub palette_colors: u16,
    pub selected_colors: u16,
    pub achieved_ssim2: f32,
    pub selected_quality: f32,
    pub decision_flags: u32,
}

impl Default for CompressResult {
    fn default() -> Self {
        Self {
            status: StatusCode::ErrInvalidArg as i32,
            detected_format: ImageFormat::Auto as u32,
            output_ptr: core::ptr::null_mut(),
            output_len: 0,
            output_cap: 0,
            error_msg_ptr: core::ptr::null_mut(),
            error_msg_len: 0,
            error_msg_cap: 0,
            width: 0,
            height: 0,
            original_color_type: ColorTypeCode::Unknown as u32,
            output_color_type: ColorTypeCode::Unknown as u32,
            palette_colors: 0,
            selected_colors: 0,
            achieved_ssim2: 0.0,
            selected_quality: 0.0,
            decision_flags: 0,
        }
    }
}

#[repr(C)]
pub struct DecodedImageResult {
    pub status: i32,
    pub detected_format: u32,
    pub width: u32,
    pub height: u32,
    pub rgba_ptr: *mut u8,
    pub rgba_len: usize,
    pub rgba_cap: usize,
    pub error_msg_ptr: *mut u8,
    pub error_msg_len: usize,
    pub error_msg_cap: usize,
}

impl Default for DecodedImageResult {
    fn default() -> Self {
        Self {
            status: StatusCode::ErrInvalidArg as i32,
            detected_format: ImageFormat::Auto as u32,
            width: 0,
            height: 0,
            rgba_ptr: core::ptr::null_mut(),
            rgba_len: 0,
            rgba_cap: 0,
            error_msg_ptr: core::ptr::null_mut(),
            error_msg_len: 0,
            error_msg_cap: 0,
        }
    }
}
