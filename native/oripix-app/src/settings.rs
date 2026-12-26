use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::i18n::AppLanguage;
use crate::presets::PresetKind;
use crate::ui::theme::ThemeMode;

pub const DEFAULT_WINDOW_WIDTH: f32 = 1080.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 700.0;
pub const MIN_WINDOW_WIDTH: f32 = 840.0;
pub const MIN_WINDOW_HEIGHT: f32 = 560.0;
pub const DEFAULT_RIGHT_PANEL_WIDTH: f32 = 340.0;

fn default_true() -> bool {
    true
}
fn default_target_ssim2() -> f64 {
    83.0
}
fn default_target_size_kb() -> u32 {
    250
}
fn default_max_colors() -> i32 {
    256
}
fn default_dithering() -> i32 {
    100
}
fn default_opt_level() -> i32 {
    2
}
fn default_jpeg_quality() -> i32 {
    82
}
fn default_webp_quality() -> i32 {
    82
}
fn default_webp_method() -> i32 {
    4
}
fn default_suffix() -> String {
    "_min".to_string()
}
fn default_right_panel_width() -> f64 {
    DEFAULT_RIGHT_PANEL_WIDTH as f64
}
fn default_preview_split_ratio() -> f64 {
    1.15
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AppSettings {
    #[serde(default, alias = "preset")]
    pub preset: PresetKind,

    #[serde(default, alias = "language")]
    pub language: AppLanguage,

    #[serde(default, alias = "theme")]
    pub theme: ThemeMode,

    #[serde(default = "default_true", alias = "smart_enabled")]
    pub smart_enabled: bool,

    #[serde(default = "default_target_ssim2", alias = "target_ssim2")]
    pub target_ssim2: f64,

    #[serde(default, alias = "text_guard_index")]
    pub text_guard_index: usize,

    #[serde(default, alias = "is_advanced_mode")]
    pub is_advanced_mode: bool,

    // Target Size (KB) & Long-Edge Resize (v2.1.0)
    #[serde(default, alias = "target_size_enabled")]
    pub target_size_enabled: bool,

    #[serde(default = "default_target_size_kb", alias = "target_size_kb")]
    pub target_size_kb: u32,

    #[serde(default, alias = "max_long_edge")]
    pub max_long_edge: u32,

    #[serde(default, alias = "queue_sort_index")]
    pub queue_sort_index: usize,

    // PNG
    #[serde(default = "default_true", alias = "lossy_enabled")]
    pub lossy_enabled: bool,

    #[serde(default = "default_max_colors", alias = "max_colors")]
    pub max_colors: i32,

    #[serde(default = "default_dithering", alias = "dithering_percent")]
    pub dithering_percent: i32,

    #[serde(default = "default_opt_level", alias = "optimization_level")]
    pub optimization_level: i32,

    #[serde(default, alias = "zopfli_enabled")]
    pub zopfli_enabled: bool,

    // JPEG / WebP / TIFF
    #[serde(default, alias = "output_format_index")]
    pub output_format_index: usize,

    #[serde(default = "default_jpeg_quality", alias = "jpeg_quality")]
    pub jpeg_quality: i32,

    #[serde(default = "default_true", alias = "jpeg_progressive")]
    pub jpeg_progressive: bool,

    #[serde(default, alias = "jpeg_subsampling_index")]
    pub jpeg_subsampling_index: usize,

    #[serde(default, alias = "webp_lossless")]
    pub web_p_lossless: bool,

    #[serde(default = "default_webp_quality", alias = "webp_quality")]
    pub web_p_quality: i32,

    #[serde(default = "default_webp_method", alias = "webp_method")]
    pub web_p_method: i32,

    #[serde(default, alias = "tiff_compression_index")]
    pub tiff_compression_index: usize,

    // Metadata & Output
    #[serde(default, alias = "metadata_policy_index")]
    pub metadata_policy_index: usize,

    #[serde(default = "default_true", alias = "keep_original_if_larger")]
    pub keep_original_if_larger: bool,

    #[serde(default = "default_true", alias = "preserve_timestamps")]
    pub preserve_timestamps: bool,

    #[serde(default, alias = "output_mode_index")]
    pub output_mode_index: usize,

    #[serde(default = "default_suffix", alias = "output_suffix")]
    pub output_suffix: String,

    #[serde(default, alias = "output_directory")]
    pub output_directory: String,

    #[serde(default = "default_true", alias = "preserve_folder_structure")]
    pub preserve_folder_structure: bool,

    #[serde(default = "default_true", alias = "backup_to_recycle_bin")]
    pub backup_to_recycle_bin: bool,

    #[serde(default, alias = "parallelism_degree")]
    pub parallelism_degree: usize,

    #[serde(default = "default_true", alias = "is_preview_open")]
    pub is_preview_open: bool,

    #[serde(default, alias = "preview_view_mode_index")]
    pub preview_view_mode_index: usize,

    #[serde(default, alias = "preview_backdrop_index")]
    pub preview_backdrop_index: usize,

    // Window & Layout Persistence
    #[serde(default, alias = "window_width")]
    pub window_width: Option<f64>,

    #[serde(default, alias = "window_height")]
    pub window_height: Option<f64>,

    #[serde(default, alias = "window_maximized")]
    pub window_maximized: bool,

    #[serde(default = "default_right_panel_width", alias = "right_panel_width")]
    pub right_panel_width: f64,

    #[serde(default = "default_preview_split_ratio", alias = "preview_split_ratio")]
    pub preview_split_ratio: f64,

    // Updates
    #[serde(default = "default_true", alias = "auto_check_updates")]
    pub auto_check_updates: bool,

    #[serde(default, alias = "last_update_check_epoch")]
    pub last_update_check_epoch: u64,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            preset: PresetKind::SmartAuto,
            language: AppLanguage::Auto,
            theme: ThemeMode::Light,
            smart_enabled: true,
            target_ssim2: 83.0,
            text_guard_index: 0,
            is_advanced_mode: false,
            target_size_enabled: false,
            target_size_kb: 250,
            max_long_edge: 0,
            queue_sort_index: 0,
            lossy_enabled: true,
            max_colors: 256,
            dithering_percent: 100,
            optimization_level: 2,
            zopfli_enabled: false,
            output_format_index: 0,
            jpeg_quality: 82,
            jpeg_progressive: true,
            jpeg_subsampling_index: 0,
            web_p_lossless: false,
            web_p_quality: 82,
            web_p_method: 4,
            tiff_compression_index: 0,
            metadata_policy_index: 0,
            keep_original_if_larger: true,
            preserve_timestamps: true,
            output_mode_index: 0,
            output_suffix: "_min".to_string(),
            output_directory: String::new(),
            preserve_folder_structure: true,
            backup_to_recycle_bin: true,
            parallelism_degree: 0,
            is_preview_open: true,
            preview_view_mode_index: 0,
            preview_backdrop_index: 0,
            window_width: None,
            window_height: None,
            window_maximized: false,
            right_panel_width: DEFAULT_RIGHT_PANEL_WIDTH as f64,
            preview_split_ratio: 1.15,
            auto_check_updates: true,
            last_update_check_epoch: 0,
        }
    }
}

impl AppSettings {
    pub fn sanitize(&mut self) {
        self.target_ssim2 = if self.target_ssim2.is_finite() {
            self.target_ssim2.clamp(65.0, 95.0)
        } else {
            83.0
        };
        self.text_guard_index = self.text_guard_index.min(2);
        self.target_size_kb = self.target_size_kb.clamp(10, 20_000);
        self.max_long_edge = self.max_long_edge.min(16_384);
        self.queue_sort_index = self.queue_sort_index.min(3);
        self.max_colors = self.max_colors.clamp(2, 256);
        self.dithering_percent = self.dithering_percent.clamp(0, 100);
        self.optimization_level = self.optimization_level.clamp(0, 6);
        self.output_format_index = self.output_format_index.min(5);
        self.jpeg_quality = self.jpeg_quality.clamp(10, 100);
        self.jpeg_subsampling_index = self.jpeg_subsampling_index.min(2);
        self.web_p_quality = self.web_p_quality.clamp(10, 100);
        self.web_p_method = self.web_p_method.clamp(0, 6);
        self.tiff_compression_index = self.tiff_compression_index.min(3);
        self.metadata_policy_index = self.metadata_policy_index.min(2);
        self.output_mode_index = self.output_mode_index.min(2);
        self.preview_view_mode_index = self.preview_view_mode_index.min(2);
        self.preview_backdrop_index = self.preview_backdrop_index.min(3);
        self.right_panel_width = if self.right_panel_width.is_finite() {
            self.right_panel_width.clamp(300.0, 440.0)
        } else {
            DEFAULT_RIGHT_PANEL_WIDTH as f64
        };
        self.preview_split_ratio = if self.preview_split_ratio.is_finite() {
            self.preview_split_ratio.clamp(0.35, 3.0)
        } else {
            1.15
        };
    }

    pub fn apply_preset(&mut self, kind: PresetKind) {
        let def = kind.definition();
        self.preset = kind;
        self.smart_enabled = def.smart_enabled;
        self.target_ssim2 = def.target_ssim2 as f64;
        self.text_guard_index = def.text_guard_index;
        self.output_format_index = def.output_format_index;
        self.target_size_enabled = def.target_size_enabled;
        self.target_size_kb = def.target_size_kb;
        self.max_long_edge = def.max_long_edge;
        self.lossy_enabled = def.lossy_enabled;
        self.max_colors = def.max_colors as i32;
        self.dithering_percent = def.dithering_percent;
        self.optimization_level = def.optimization_level;
        self.zopfli_enabled = def.zopfli_enabled;
        self.metadata_policy_index = def.metadata_policy_index;
        self.jpeg_quality = def.jpeg_quality;
        self.jpeg_progressive = def.jpeg_progressive;
        self.jpeg_subsampling_index = def.jpeg_subsampling_index;
        self.web_p_lossless = def.webp_lossless;
        self.web_p_quality = def.webp_quality;
        self.web_p_method = def.webp_method;
        self.tiff_compression_index = def.tiff_compression_index;
    }

    pub fn resolved_window_size(&self, work_w: f32, work_h: f32) -> (f32, f32) {
        let safe_w = if work_w.is_finite() && work_w > 0.0 {
            work_w
        } else {
            1920.0
        };
        let safe_h = if work_h.is_finite() && work_h > 0.0 {
            work_h
        } else {
            1080.0
        };
        let max_w = (safe_w - 24.0).max(MIN_WINDOW_WIDTH);
        let max_h = (safe_h - 24.0).max(MIN_WINDOW_HEIGHT);
        let raw_w = self
            .window_width
            .filter(|v| v.is_finite() && *v > 0.0)
            .map_or(DEFAULT_WINDOW_WIDTH, |v| v as f32);
        let raw_h = self
            .window_height
            .filter(|v| v.is_finite() && *v > 0.0)
            .map_or(DEFAULT_WINDOW_HEIGHT, |v| v as f32);
        (
            raw_w.clamp(MIN_WINDOW_WIDTH, max_w),
            raw_h.clamp(MIN_WINDOW_HEIGHT, max_h),
        )
    }
}

pub fn default_settings_path() -> PathBuf {
    if let Ok(env_override) = std::env::var("ORIPIX_SETTINGS_PATH") {
        let trimmed = env_override.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Oripix").join("settings.json")
}

pub fn load_settings() -> AppSettings {
    load_settings_from(&default_settings_path())
}

pub fn load_settings_from(path: &Path) -> AppSettings {
    let Ok(text) = fs::read_to_string(path) else {
        return AppSettings::default();
    };
    let clean = text.strip_prefix('\u{FEFF}').unwrap_or(&text);
    let mut parsed: AppSettings = serde_json::from_str(clean).unwrap_or_default();
    parsed.sanitize();
    parsed
}

pub fn save_settings(settings: &AppSettings) {
    let _ = save_settings_to(settings, &default_settings_path());
}

pub fn save_settings_to(settings: &AppSettings, path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    static SAVE_SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SAVE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(
        "{}.{}.{seq}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("settings.json"),
        std::process::id()
    );
    let tmp_path = path.with_file_name(tmp_name);
    fs::write(&tmp_path, json)?;
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_csharp_compatible_pascalcase_json() {
        let csharp_json = r#"{
            "Preset": "BlogWeb",
            "Language": "Japanese",
            "SmartEnabled": true,
            "TargetSsim2": 76.0,
            "IsAdvancedMode": true,
            "OutputFormatIndex": 3,
            "WebPLossless": true,
            "WebPQuality": 88,
            "OutputSuffix": "_opt",
            "AutoCheckUpdates": false,
            "LastUpdateCheckEpoch": 1700000123
        }"#;
        let parsed: AppSettings = serde_json::from_str(csharp_json).unwrap();
        assert_eq!(parsed.preset, PresetKind::BlogWeb);
        assert_eq!(parsed.language, AppLanguage::Japanese);
        assert!(parsed.is_advanced_mode);
        assert_eq!(parsed.output_format_index, 3);
        assert!(parsed.web_p_lossless);
        assert_eq!(parsed.web_p_quality, 88);
        assert_eq!(parsed.output_suffix, "_opt");
        assert!(!parsed.auto_check_updates);
        assert_eq!(parsed.last_update_check_epoch, 1700000123);
    }

    #[test]
    fn loads_snake_case_and_legacy_preset_names() {
        let json = r#"{
            "preset": "WebLight",
            "language": "zh-Hant",
            "theme": "dark",
            "auto_check_updates": true,
            "last_update_check_epoch": 42
        }"#;
        let parsed: AppSettings = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.preset, PresetKind::BlogWeb);
        assert_eq!(parsed.language, AppLanguage::ChineseTraditional);
        assert_eq!(parsed.theme, ThemeMode::Dark);
        assert!(parsed.auto_check_updates);
        assert_eq!(parsed.last_update_check_epoch, 42);
    }

    #[test]
    fn roundtrip_save_and_load_atomic() {
        let dir = std::env::temp_dir().join(format!("oripix_settings_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let file = dir.join("settings.json");

        let mut s = AppSettings::default();
        s.apply_preset(PresetKind::UiScreenshot);
        s.theme = ThemeMode::Dark;
        s.language = AppLanguage::Spanish;
        s.last_update_check_epoch = 1750000000;
        save_settings_to(&s, &file).unwrap();

        let loaded = load_settings_from(&file);
        assert_eq!(loaded.preset, PresetKind::UiScreenshot);
        assert_eq!(loaded.theme, ThemeMode::Dark);
        assert_eq!(loaded.language, AppLanguage::Spanish);
        assert_eq!(loaded.target_ssim2, 88.0);
        assert_eq!(loaded.last_update_check_epoch, 1750000000);

        // UTF-8 BOM file compatibility (e.g. Windows PowerShell / Notepad)
        let bom_file = dir.join("bom_settings.json");
        fs::write(&bom_file, "\u{FEFF}{\"Language\":\"Spanish\",\"Theme\":\"dark\"}").unwrap();
        let bom_loaded = load_settings_from(&bom_file);
        assert_eq!(bom_loaded.language, AppLanguage::Spanish);
        assert_eq!(bom_loaded.theme, ThemeMode::Dark);
        assert!(!bom_loaded.target_size_enabled);
        assert_eq!(bom_loaded.target_size_kb, 250);
        assert_eq!(bom_loaded.max_long_edge, 0);
        assert_eq!(bom_loaded.queue_sort_index, 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn v210_presets_configure_expected_target_size_and_resize() {
        let mut s = AppSettings::default();
        s.apply_preset(PresetKind::BlogWeb);
        assert!(s.target_size_enabled);
        assert_eq!(s.target_size_kb, 250);
        assert_eq!(s.max_long_edge, 1600);
        assert_eq!(s.output_format_index, 3); // WebP

        s.apply_preset(PresetKind::SnsShare);
        assert!(s.target_size_enabled);
        assert_eq!(s.target_size_kb, 500);
        assert_eq!(s.max_long_edge, 2048);
        assert_eq!(s.output_format_index, 5); // Auto WebP/JPEG

        s.apply_preset(PresetKind::MailAttach);
        assert!(s.target_size_enabled);
        assert_eq!(s.target_size_kb, 200);
        assert_eq!(s.max_long_edge, 1600);
        assert_eq!(s.output_format_index, 2); // JPEG
    }
}
