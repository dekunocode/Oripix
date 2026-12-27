use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    AnyView, App, Bounds, ClipboardItem, Context, CursorStyle, Entity, ExternalPaths, FocusHandle,
    Focusable, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, RenderImage, ScrollEvent, SharedString, Window, actions, div, img, prelude::*, px,
    rgba,
};
use oripix_core::types::{
    ColorTypeCode, DECISION_RESIZED, DECISION_TARGET_SIZE_UNREACHABLE, ImageFormat, StatusCode,
};

use crate::engine::{
    self, CompressionConfig, CompressionOutput, DecodedRgba, DiffMetrics, OutputConfig, OutputMode,
    QueueSortMode,
};
use crate::i18n::{AppLanguage, Localizer};
use crate::presets::PresetKind;
use crate::sample_image;
use crate::sendto;
use crate::settings::{AppSettings, save_settings};
use crate::ui::command_palette::{
    self, CommandPaletteState, PaletteItem, PaletteLabels, PaletteSelectNext, PaletteSelectPrev,
    keycap,
};
use crate::ui::compare_view::{
    BackdropMode, CompareCanvasState, CompareDragKind, ComparePaintInput, CompareViewMode,
    render_compare_canvas,
};
use crate::ui::slider::SliderId;
use crate::ui::text_input::{TextInput, TextInputEvent};
use crate::ui::theme::{Theme, ThemeMode};
#[cfg(not(feature = "offline"))]
use crate::updater::{self, CheckOutcome, UpdateInfo, UpdateProgress};
use crate::win32::{self, HwndHandle};

actions!(
    oripix_app,
    [
        OpenFiles,
        ToggleCommandPalette,
        PasteClipboard,
        CopyPreview,
        TogglePreview,
        StartCompression,
        CancelOrClose,
    ]
);

pub fn register_key_bindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-o", OpenFiles, Some("OripixRoot")),
        KeyBinding::new("ctrl-k", ToggleCommandPalette, Some("OripixRoot")),
        KeyBinding::new("ctrl-v", PasteClipboard, Some("OripixRoot")),
        KeyBinding::new("ctrl-c", CopyPreview, Some("OripixRoot")),
        KeyBinding::new("ctrl-p", TogglePreview, Some("OripixRoot")),
        KeyBinding::new("f5", StartCompression, Some("OripixRoot")),
        KeyBinding::new("escape", CancelOrClose, Some("OripixRoot")),
    ]);
}

pub(crate) struct SimpleTooltip {
    text: SharedString,
    theme: Theme,
}

impl SimpleTooltip {
    pub(crate) fn build(text: impl Into<SharedString>, theme: Theme, cx: &mut App) -> AnyView {
        let text = text.into();
        cx.new(|_| Self { text, theme }).into()
    }
}

impl Render for SimpleTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(8.0))
            .py(px(4.0))
            .bg(self.theme.card_bg)
            .border_1()
            .border_color(self.theme.border_subtle)
            .rounded(px(5.0))
            .text_size(px(11.0))
            .text_color(self.theme.text_primary)
            .shadow_md()
            .child(self.text.clone())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueItemState {
    Pending,
    Running { stage: u32, percent: u8 },
    Done,
    KeptOriginal,
    Cancelled,
    Error,
}

#[derive(Clone)]
pub struct QueueItem {
    pub id: u64,
    pub key: String,
    pub full_path: PathBuf,
    pub base_root: Option<PathBuf>,
    pub file_name: String,
    pub dir_display: String,
    pub format_badge: &'static str,
    pub original_size: u64,
    pub output_size: Option<u64>,
    pub output_path: Option<PathBuf>,
    pub output_format: Option<ImageFormat>,
    pub width: u32,
    pub height: u32,
    pub output_width: Option<u32>,
    pub output_height: Option<u32>,
    pub original_color: ColorTypeCode,
    pub output_color: ColorTypeCode,
    pub palette_colors: u16,
    pub selected_colors: u16,
    pub achieved_ssim2: Option<f32>,
    pub selected_quality: Option<f32>,
    pub decision_flags: u32,
    pub state: QueueItemState,
    pub error_message: Option<String>,
    pub thumbnail: Option<Arc<RenderImage>>,
}

impl QueueItem {
    pub fn can_open_output(&self) -> bool {
        self.output_path.as_ref().is_some_and(|p| p.exists())
    }

    pub fn is_completed(&self) -> bool {
        matches!(self.state, QueueItemState::Done | QueueItemState::KeptOriginal)
    }

    pub fn matches_filter(&self, filter_idx: usize) -> bool {
        match filter_idx {
            1 => matches!(self.state, QueueItemState::Pending | QueueItemState::Running { .. }),
            2 => matches!(self.state, QueueItemState::Done),
            3 => matches!(self.state, QueueItemState::KeptOriginal),
            4 => matches!(self.state, QueueItemState::Error | QueueItemState::Cancelled),
            _ => true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BatchSummary {
    pub processed_count: usize,
    pub orig_sum: u64,
    pub out_sum: u64,
    pub elapsed: Duration,
    pub error_count: usize,
    pub open_target: Option<PathBuf>,
}

#[cfg(not(feature = "offline"))]
#[derive(Debug, Clone)]
pub enum UpdateUiState {
    Idle,
    Checking,
    UpToDate,
    Available(UpdateInfo),
    Downloading { downloaded: u64, total: Option<u64> },
    Verifying,
    Replacing,
    Launching,
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropdownKind {
    Filter,
    Sort,
    MaxLongEdge,
    PreviewMode,
    PreviewBackdrop,
    OutputFormat,
    BasePreset,
    TextGuard,
    JpegSubsampling,
    TiffCompression,
    MetadataPolicy,
    OutputMode,
    Language,
    Parallelism,
}

#[derive(Debug, Clone)]
pub struct ContextMenuState {
    pub item_id: u64,
    pub position: Point<Pixels>,
}

#[derive(Debug, Clone)]
pub enum ConfirmAction {
    ClearAll(usize),
    PermanentOverwrite { count: usize, recompress_all: bool, single_item: Option<u64> },
}

#[derive(Debug, Clone)]
pub struct ToastState {
    pub message: String,
    pub is_error: bool,
    pub seq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteAction {
    OpenFiles,
    AddFolder,
    PasteClipboard,
    CopyPreview,
    TrySampleImage,
    PresetSmartAuto,
    PresetBlogWeb,
    PresetSnsShare,
    PresetMailAttach,
    StartCompression,
    RecompressSelected,
    TogglePreview,
    CycleCompareMode,
    ToggleTheme,
    SwitchLanguage,
    ToggleSendTo,
    #[cfg(not(feature = "offline"))]
    CheckUpdates,
    OpenSettings,
    ClearQueue,
}

pub struct PreviewState {
    pub source_id: Option<u64>,
    pub before_img: Option<Arc<RenderImage>>,
    pub after_img: Option<Arc<RenderImage>>,
    pub diff_img: Option<Arc<RenderImage>>,
    pub after_rgba: Option<DecodedRgba>,
    pub after_bytes: Option<Vec<u8>>,
    pub after_format: ImageFormat,
    pub img_size: (u32, u32),
    pub out_img_size: (u32, u32),
    pub target_size_kb: Option<u32>,
    pub original_size: u64,
    pub output_size: Option<u64>,
    pub status: Option<StatusCode>,
    pub output_color: ColorTypeCode,
    pub palette_colors: u16,
    pub selected_colors: u16,
    pub achieved_ssim2: Option<f32>,
    pub selected_quality: Option<f32>,
    pub decision_flags: u32,
    pub elapsed_ms: u64,
    pub diff_metrics: Option<DiffMetrics>,
    pub error_text: Option<String>,
    pub computing: bool,
    pub suggestion_webp_saving: Option<(u64, String)>,
}

impl Default for PreviewState {
    fn default() -> Self {
        Self {
            source_id: None,
            before_img: None,
            after_img: None,
            diff_img: None,
            after_rgba: None,
            after_bytes: None,
            after_format: ImageFormat::Auto,
            img_size: (0, 0),
            out_img_size: (0, 0),
            target_size_kb: None,
            original_size: 0,
            output_size: None,
            status: None,
            output_color: ColorTypeCode::Unknown,
            palette_colors: 0,
            selected_colors: 0,
            achieved_ssim2: None,
            selected_quality: None,
            decision_flags: 0,
            elapsed_ms: 0,
            diff_metrics: None,
            error_text: None,
            computing: false,
            suggestion_webp_saving: None,
        }
    }
}

enum BatchMsg {
    Started(u64),
    Progress(u64, u32, u8),
    Finished {
        id: u64,
        output_path: Option<PathBuf>,
        output_size: u64,
        original_size: u64,
        out: CompressionOutput,
        error_override: Option<String>,
    },
    AllDone {
        processed: usize,
        orig_sum: u64,
        out_sum: u64,
        error_count: usize,
        elapsed: Duration,
        open_target: Option<PathBuf>,
        cancelled: bool,
    },
}

struct PreviewResult {
    seq: u64,
    item_id: u64,
    before_img: Option<Arc<RenderImage>>,
    after_img: Option<Arc<RenderImage>>,
    diff_img: Option<Arc<RenderImage>>,
    after_rgba: Option<DecodedRgba>,
    after_bytes: Option<Vec<u8>>,
    after_format: ImageFormat,
    img_size: (u32, u32),
    out_img_size: (u32, u32),
    target_size_kb: Option<u32>,
    original_size: u64,
    out: CompressionOutput,
    elapsed_ms: u64,
    diff_metrics: Option<DiffMetrics>,
    webp_suggestion: Option<(u64, String)>,
}

pub struct OripixView {
    pub settings: AppSettings,
    pub theme: Theme,
    pub focus_handle: FocusHandle,
    pub main_hwnd: Option<HwndHandle>,

    // Queue & selection
    pub items: Vec<QueueItem>,
    next_item_id: u64,
    pub selected_item_id: Option<u64>,
    pub selected_filter_index: usize,
    pub selected_format_tab: usize,
    pub is_drag_over: bool,

    // Preview
    pub preview: PreviewState,
    pub compare: CompareCanvasState,
    pub hold_original: bool,
    preview_seq: u64,
    preview_cancel: Arc<AtomicBool>,

    // Batch state
    pub is_running: bool,
    batch_cancel: Arc<AtomicBool>,
    pub overall_progress: f32,
    pub batch_summary: Option<BatchSummary>,
    pub status_message: String,

    // Text inputs
    pub suffix_input: Entity<TextInput>,
    pub output_dir_input: Entity<TextInput>,
    pub target_kb_input: Entity<TextInput>,

    // Sliders
    pub active_slider: Option<SliderId>,
    pub slider_bounds: HashMap<&'static str, Rc<Cell<Option<Bounds<Pixels>>>>>,

    // Modals & overlays
    pub is_dialog_open: bool,
    pub settings_modal_open: bool,
    #[cfg(not(feature = "offline"))]
    pub update_modal_open: bool,
    pub active_dropdown: Option<DropdownKind>,
    pub context_menu: Option<ContextMenuState>,
    pub confirm_modal: Option<ConfirmAction>,
    pub palette: CommandPaletteState,
    pub sendto_registered: bool,
    pub toast: Option<ToastState>,
    toast_seq: u64,

    // Updater
    #[cfg(not(feature = "offline"))]
    pub update_state: UpdateUiState,
    #[cfg(not(feature = "offline"))]
    pub update_available: Option<UpdateInfo>,
    #[cfg(not(feature = "offline"))]
    pub update_busy: bool,
}

impl Focusable for OripixView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl OripixView {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        mut settings: AppSettings,
        cli_paths: Vec<PathBuf>,
    ) -> Self {
        settings.sanitize();
        let theme = settings.theme.to_theme();
        let loc = Localizer::new(settings.language);
        let focus_handle = cx.focus_handle();
        let main_hwnd = win32::extract_hwnd(window);

        let suffix_initial = settings.output_suffix.clone();
        let suffix_input = cx.new(|cx| {
            TextInput::new("output-suffix-input", "_min", suffix_initial, 28.0, theme, cx)
        });
        cx.subscribe(&suffix_input, |this, input, event: &TextInputEvent, cx| {
            if matches!(event, TextInputEvent::Changed) {
                this.settings.output_suffix = input.read(cx).text().to_string();
                save_settings(&this.settings);
                cx.notify();
            }
        })
        .detach();

        let dir_initial = settings.output_directory.clone();
        let dir_placeholder = loc.get("output.folder_placeholder").to_string();
        let output_dir_input = cx.new(|cx| {
            TextInput::new(
                "output-dir-input",
                dir_placeholder,
                dir_initial,
                28.0,
                theme,
                cx,
            )
        });
        cx.subscribe(&output_dir_input, |this, input, event: &TextInputEvent, cx| {
            if matches!(event, TextInputEvent::Changed) {
                this.settings.output_directory = input.read(cx).text().to_string();
                save_settings(&this.settings);
                cx.notify();
            }
        })
        .detach();

        let target_kb_initial = settings.target_size_kb.to_string();
        let target_kb_input = cx.new(|cx| {
            TextInput::new(
                "target-kb-input",
                "250",
                target_kb_initial,
                26.0,
                theme,
                cx,
            )
        });
        cx.subscribe_in(&target_kb_input, window, |this, input, event: &TextInputEvent, window, cx| {
            match event {
                TextInputEvent::Changed => {
                    let raw = input.read(cx).text().trim().to_string();
                    if let Ok(kb) = raw.parse::<u32>()
                        && (10..=20_000).contains(&kb)
                        && (this.settings.target_size_kb != kb || !this.settings.target_size_enabled)
                    {
                        this.settings.target_size_kb = kb;
                        this.settings.target_size_enabled = true;
                        this.settings.preset = PresetKind::Custom;
                        save_settings(&this.settings);
                        this.schedule_preview(cx);
                        cx.notify();
                    }
                }
                TextInputEvent::Submit => {
                    let raw = input.read(cx).text().trim().to_string();
                    if let Ok(kb) = raw.parse::<u32>() {
                        let clamped = kb.clamp(10, 20_000);
                        this.settings.target_size_kb = clamped;
                        this.settings.target_size_enabled = true;
                        this.settings.preset = PresetKind::Custom;
                        save_settings(&this.settings);
                        this.schedule_preview(cx);
                    }
                    let synced = this.settings.target_size_kb.to_string();
                    this.target_kb_input
                        .update(cx, |inp, cx| inp.set_text_silent(synced, cx));
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }
                TextInputEvent::Escape => {
                    let synced = this.settings.target_size_kb.to_string();
                    this.target_kb_input
                        .update(cx, |inp, cx| inp.set_text_silent(synced, cx));
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }
            }
        })
        .detach();

        let mut slider_bounds = HashMap::new();
        for key in [
            "slider-ssim2",
            "slider-target-kb",
            "slider-colors",
            "slider-dither",
            "slider-oxipng",
            "slider-jpeg-q",
            "slider-webp-q",
            "slider-webp-m",
        ] {
            slider_bounds.insert(key, Rc::new(Cell::new(None)));
        }

        let palette = CommandPaletteState::new(loc.get("palette.placeholder").to_string(), theme, cx);
        let palette_input = palette.input.clone();
        cx.subscribe_in(&palette_input, window, |this, _, event: &TextInputEvent, window, cx| {
            match event {
                TextInputEvent::Changed => {
                    this.palette.selected_index = 0;
                    cx.notify();
                }
                TextInputEvent::Submit => {
                    this.execute_selected_palette_item(window, cx);
                }
                TextInputEvent::Escape => {
                    this.close_command_palette(window, cx);
                }
            }
        })
        .detach();

        let sendto_registered = sendto::is_registered();
        let initial_status = loc.get("status.ready").to_string();

        let mut view = Self {
            settings,
            theme,
            focus_handle: focus_handle.clone(),
            main_hwnd,
            items: Vec::new(),
            next_item_id: 1,
            selected_item_id: None,
            selected_filter_index: 0,
            selected_format_tab: 0,
            is_drag_over: false,
            preview: PreviewState::default(),
            compare: CompareCanvasState::default(),
            hold_original: false,
            preview_seq: 0,
            preview_cancel: Arc::new(AtomicBool::new(false)),
            is_running: false,
            batch_cancel: Arc::new(AtomicBool::new(false)),
            overall_progress: 0.0,
            batch_summary: None,
            status_message: initial_status,
            suffix_input,
            output_dir_input,
            target_kb_input,
            active_slider: None,
            slider_bounds,
            is_dialog_open: false,
            settings_modal_open: false,
            #[cfg(not(feature = "offline"))]
            update_modal_open: false,
            active_dropdown: None,
            context_menu: None,
            confirm_modal: None,
            palette,
            sendto_registered,
            toast: None,
            toast_seq: 0,
            #[cfg(not(feature = "offline"))]
            update_state: UpdateUiState::Idle,
            #[cfg(not(feature = "offline"))]
            update_available: None,
            #[cfg(not(feature = "offline"))]
            update_busy: false,
        };

        window.focus(&focus_handle, cx);

        if !cli_paths.is_empty() {
            view.add_paths(cli_paths, cx);
        }

        // Auto update check with 24h cooldown
        #[cfg(not(feature = "offline"))]
        if updater::should_auto_check(
            view.settings.auto_check_updates,
            view.settings.last_update_check_epoch,
            updater::current_epoch_secs(),
        ) {
            view.start_update_check(false, cx);
        }

        view
    }

    pub fn loc(&self) -> Localizer {
        Localizer::new(self.settings.language)
    }

    pub fn is_modal_blocking(&self) -> bool {
        #[cfg(not(feature = "offline"))]
        let update_open = self.update_modal_open;
        #[cfg(feature = "offline")]
        let update_open = false;

        self.is_dialog_open
            || self.settings_modal_open
            || update_open
            || self.confirm_modal.is_some()
            || self.palette.open
    }

    pub fn is_update_in_progress(&self) -> bool {
        #[cfg(not(feature = "offline"))]
        {
            matches!(
                self.update_state,
                UpdateUiState::Downloading { .. }
                    | UpdateUiState::Verifying
                    | UpdateUiState::Replacing
                    | UpdateUiState::Launching
            )
        }
        #[cfg(feature = "offline")]
        {
            false
        }
    }

    pub fn shutdown_and_save(&mut self, w: f64, h: f64, maximized: bool) {
        self.preview_cancel.store(true, Ordering::Relaxed);
        self.settings.window_width = Some(w);
        self.settings.window_height = Some(h);
        self.settings.window_maximized = maximized;
        save_settings(&self.settings);
    }

    pub fn cancel_running_batch(&mut self) {
        self.batch_cancel.store(true, Ordering::Relaxed);
    }

    pub fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.settings.theme = self.settings.theme.toggle();
        self.apply_theme(cx);
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        if self.settings.theme == mode {
            return;
        }
        self.settings.theme = mode;
        self.apply_theme(cx);
    }

    fn apply_theme(&mut self, cx: &mut Context<Self>) {
        self.theme = self.settings.theme.to_theme();
        let t = self.theme;
        self.suffix_input.update(cx, |inp, cx| inp.set_theme(t, cx));
        self.output_dir_input
            .update(cx, |inp, cx| inp.set_theme(t, cx));
        self.target_kb_input
            .update(cx, |inp, cx| inp.set_theme(t, cx));
        self.palette.set_theme(t, cx);
        save_settings(&self.settings);
        cx.notify();
    }

    pub fn set_language(&mut self, lang: AppLanguage, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.language = lang;
        let loc = self.loc();
        window.set_window_title(loc.get("window.title"));
        let placeholder = loc.get("output.folder_placeholder").to_string();
        self.output_dir_input
            .update(cx, |inp, cx| inp.set_placeholder(placeholder, cx));
        self.palette
            .set_placeholder(loc.get("palette.placeholder").to_string(), cx);
        if self.items.is_empty() && !self.is_running {
            self.status_message = loc.get("status.ready").to_string();
        }
        save_settings(&self.settings);
        cx.notify();
    }

    pub fn show_toast(&mut self, message: impl Into<String>, is_error: bool, cx: &mut Context<Self>) {
        let msg = message.into();
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let seq = self.toast_seq;
        self.status_message = msg.clone();
        self.toast = Some(ToastState {
            message: msg,
            is_error,
            seq,
        });
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(3200))
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.toast.as_ref().is_some_and(|t| t.seq == seq) {
                    view.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn toggle_sendto(&mut self, cx: &mut Context<Self>) {
        let loc = self.loc();
        let result = if sendto::is_registered() {
            sendto::unregister().map(|_| loc.get("sendto.toast_unregistered").to_string())
        } else {
            sendto::register().map(|_| loc.get("sendto.toast_registered").to_string())
        };
        self.sendto_registered = sendto::is_registered();
        match result {
            Ok(msg) => self.show_toast(msg, false, cx),
            Err(err) => self.show_toast(loc.fmt1("sendto.toast_failed", &err), true, cx),
        }
    }

    pub fn load_sample_demo_image(&mut self, cx: &mut Context<Self>) {
        let loc = self.loc();
        match sample_image::ensure_sample_demo_png() {
            Ok(path) => {
                if !self.settings.is_preview_open {
                    self.settings.is_preview_open = true;
                    save_settings(&self.settings);
                }
                let key = engine::normalize_key(&path);
                if let Some(existing_id) = self
                    .items
                    .iter()
                    .find(|i| i.key == key)
                    .map(|i| i.id)
                {
                    self.select_item(existing_id, cx);
                    self.schedule_preview(cx);
                } else {
                    self.add_paths(vec![path], cx);
                }
                self.show_toast(loc.get("onboarding.sample_loaded"), false, cx);
            }
            Err(err) => {
                self.show_toast(loc.fmt1("onboarding.sample_failed", &err), true, cx);
            }
        }
    }

    pub fn cycle_compare_mode(&mut self, cx: &mut Context<Self>) {
        self.settings.preview_view_mode_index = (self.settings.preview_view_mode_index + 1) % 3;
        if !self.settings.is_preview_open {
            self.settings.is_preview_open = true;
            self.schedule_preview(cx);
        }
        save_settings(&self.settings);
        let label = self.preview_mode_label(self.settings.preview_view_mode_index);
        self.show_toast(label, false, cx);
    }

    pub fn open_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_dialog_open || self.is_update_in_progress() {
            return;
        }
        self.active_dropdown = None;
        self.context_menu = None;
        self.confirm_modal = None;
        self.settings_modal_open = false;
        #[cfg(not(feature = "offline"))]
        {
            self.update_modal_open = false;
        }
        self.sendto_registered = sendto::is_registered();
        self.palette.open(window, cx);
        cx.notify();
    }

    pub fn close_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.palette.open {
            return;
        }
        self.palette.close(&self.focus_handle, window, cx);
        cx.notify();
    }

    pub fn toggle_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.open {
            self.close_command_palette(window, cx);
        } else {
            self.open_command_palette(window, cx);
        }
    }

    fn build_palette_items(&self) -> Vec<PaletteItem<PaletteAction>> {
        let loc = self.loc();
        let can_compress = !self.is_running && !self.items.is_empty();
        let next_mode_idx = (self.settings.preview_view_mode_index + 1) % 3;
        let next_mode_label = self.preview_mode_label(next_mode_idx);
        let next_theme_label = loc.resolved.theme_label(!self.theme.is_dark);
        let cur_lang_label = self.settings.language.native_label(&loc);
        let sendto_title = if self.sendto_registered {
            loc.get("palette.cmd.sendto_unregister").to_string()
        } else {
            loc.get("palette.cmd.sendto_register").to_string()
        };

        vec![
            PaletteItem {
                action: PaletteAction::OpenFiles,
                title: loc.get("palette.cmd.open_files").to_string(),
                subtitle: Some(loc.get("palette.cmd.open_files_sub").to_string()),
                shortcut: Some("Ctrl+O"),
                keywords: "open file add image png jpg webp ファイル 開く 追加 画像".into(),
                enabled: !self.is_dialog_open,
            },
            PaletteItem {
                action: PaletteAction::AddFolder,
                title: loc.get("palette.cmd.add_folder").to_string(),
                subtitle: Some(loc.get("palette.cmd.add_folder_sub").to_string()),
                shortcut: None,
                keywords: "folder directory batch add フォルダ 追加 ディレクトリ".into(),
                enabled: !self.is_dialog_open,
            },
            PaletteItem {
                action: PaletteAction::PasteClipboard,
                title: loc.get("palette.cmd.paste_clipboard").to_string(),
                subtitle: Some(loc.get("palette.cmd.paste_clipboard_sub").to_string()),
                shortcut: Some("Ctrl+V"),
                keywords: "paste clipboard screenshot dib image 貼り付け クリップボード スクショ".into(),
                enabled: !self.is_dialog_open,
            },
            PaletteItem {
                action: PaletteAction::CopyPreview,
                title: loc.get("palette.cmd.copy_preview").to_string(),
                subtitle: Some(loc.get("palette.cmd.copy_preview_sub").to_string()),
                shortcut: Some("Ctrl+C"),
                keywords: "copy clipboard dib compressed output コピー クリップボード 圧縮後".into(),
                enabled: self.preview.after_rgba.is_some(),
            },
            PaletteItem {
                action: PaletteAction::TrySampleImage,
                title: loc.get("palette.cmd.try_sample").to_string(),
                subtitle: Some(loc.get("palette.cmd.try_sample_sub").to_string()),
                shortcut: None,
                keywords: "sample demo try test preview ssimulacra2 サンプル 試す デモ".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::PresetBlogWeb,
                title: loc.get("palette.cmd.preset_blog_web").to_string(),
                subtitle: Some(loc.get("palette.cmd.preset_blog_web_sub").to_string()),
                shortcut: None,
                keywords: "preset blog web webp 1600 250kb target プリセット ブログ 目標容量".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::PresetSnsShare,
                title: loc.get("palette.cmd.preset_sns_share").to_string(),
                subtitle: Some(loc.get("palette.cmd.preset_sns_share_sub").to_string()),
                shortcut: None,
                keywords: "preset sns x twitter social webp jpeg 2048 500kb プリセット シェア 目標容量".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::PresetMailAttach,
                title: loc.get("palette.cmd.preset_mail_attach").to_string(),
                subtitle: Some(loc.get("palette.cmd.preset_mail_attach_sub").to_string()),
                shortcut: None,
                keywords: "preset mail email attach jpeg 1600 200kb プリセット メール 添付 目標容量".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::PresetSmartAuto,
                title: loc.get("palette.cmd.preset_smart_auto").to_string(),
                subtitle: Some(loc.get("palette.cmd.preset_smart_auto_sub").to_string()),
                shortcut: None,
                keywords: "preset smart auto ssimulacra2 perceptual プリセット おまかせ 自動".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::StartCompression,
                title: loc.get("palette.cmd.compress_all").to_string(),
                subtitle: Some(loc.get("palette.cmd.compress_all_sub").to_string()),
                shortcut: Some("F5"),
                keywords: "compress start run batch optimize 圧縮 実行 一括".into(),
                enabled: can_compress,
            },
            PaletteItem {
                action: PaletteAction::RecompressSelected,
                title: loc.get("palette.cmd.recompress_selected").to_string(),
                subtitle: Some(loc.get("palette.cmd.recompress_selected_sub").to_string()),
                shortcut: None,
                keywords: "recompress single selected gallery one 再圧縮 この1枚 個別".into(),
                enabled: !self.is_running && self.selected_item_id.is_some(),
            },
            PaletteItem {
                action: PaletteAction::TogglePreview,
                title: loc.get("palette.cmd.toggle_preview").to_string(),
                subtitle: None,
                shortcut: Some("Ctrl+P"),
                keywords: "preview compare panel show hide プレビュー 比較 表示".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::CycleCompareMode,
                title: loc.fmt1("palette.cmd.cycle_compare_mode", &next_mode_label),
                subtitle: Some(loc.get("palette.cmd.cycle_compare_mode_sub").to_string()),
                shortcut: None,
                keywords: "compare split side diff heatmap mode 比較 スプリット 差分".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::ToggleTheme,
                title: loc.fmt1("palette.cmd.toggle_theme", next_theme_label),
                subtitle: None,
                shortcut: None,
                keywords: "theme dark light mode appearance テーマ ダーク ライト 外観".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::SwitchLanguage,
                title: loc.fmt1("palette.cmd.switch_language", &cur_lang_label),
                subtitle: Some(loc.get("palette.cmd.switch_language_sub").to_string()),
                shortcut: None,
                keywords: "language locale japanese english chinese thai spanish 言語 日本語 英語".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::ToggleSendTo,
                title: sendto_title,
                subtitle: Some(loc.get("palette.cmd.sendto_sub").to_string()),
                shortcut: None,
                keywords: "sendto explorer shell context menu shortcut 送る 登録 解除".into(),
                enabled: true,
            },
            #[cfg(not(feature = "offline"))]
            PaletteItem {
                action: PaletteAction::CheckUpdates,
                title: loc.get("palette.cmd.check_updates").to_string(),
                subtitle: None,
                shortcut: None,
                keywords: "update release version check 更新 アップデート バージョン".into(),
                enabled: !self.is_update_in_progress(),
            },
            PaletteItem {
                action: PaletteAction::OpenSettings,
                title: loc.get("palette.cmd.open_settings").to_string(),
                subtitle: None,
                shortcut: None,
                keywords: "settings preferences threads options 設定 動作設定".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::ClearQueue,
                title: loc.get("palette.cmd.clear_queue").to_string(),
                subtitle: Some(loc.get("palette.cmd.clear_queue_sub").to_string()),
                shortcut: None,
                keywords: "clear reset remove list queue クリア リスト 削除".into(),
                enabled: can_compress,
            },
        ]
    }

    fn execute_selected_palette_item(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.palette.open {
            return;
        }
        let items = self.build_palette_items();
        let filtered = command_palette::filter_items(&items, self.palette.query(cx));
        if filtered.is_empty() {
            return;
        }
        let pos = self.palette.selected_index.min(filtered.len() - 1);
        let item = &items[filtered[pos]];
        if !item.enabled {
            return;
        }
        let action = item.action;
        self.execute_palette_action(action, window, cx);
    }

    fn execute_palette_action(
        &mut self,
        action: PaletteAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_command_palette(window, cx);
        match action {
            PaletteAction::OpenFiles => self.open_add_files_dialog(cx),
            PaletteAction::AddFolder => self.open_add_folder_dialog(cx),
            PaletteAction::PasteClipboard => self.paste_from_clipboard(cx),
            PaletteAction::CopyPreview => self.copy_compressed_image(cx),
            PaletteAction::TrySampleImage => self.load_sample_demo_image(cx),
            PaletteAction::PresetSmartAuto => {
                self.select_preset(PresetKind::SmartAuto, cx);
                let name = self.loc().get("preset.smart_auto.name").to_string();
                self.show_toast(name, false, cx);
            }
            PaletteAction::PresetBlogWeb => {
                self.select_preset(PresetKind::BlogWeb, cx);
                let name = self.loc().get("preset.blog_web.name").to_string();
                self.show_toast(name, false, cx);
            }
            PaletteAction::PresetSnsShare => {
                self.select_preset(PresetKind::SnsShare, cx);
                let name = self.loc().get("preset.sns_share.name").to_string();
                self.show_toast(name, false, cx);
            }
            PaletteAction::PresetMailAttach => {
                self.select_preset(PresetKind::MailAttach, cx);
                let name = self.loc().get("preset.mail_attach.name").to_string();
                self.show_toast(name, false, cx);
            }
            PaletteAction::StartCompression => self.request_start_compression(false, None, cx),
            PaletteAction::RecompressSelected => {
                if let Some(id) = self.selected_item_id {
                    self.request_start_compression(false, Some(id), cx);
                }
            }
            PaletteAction::TogglePreview => {
                self.settings.is_preview_open = !self.settings.is_preview_open;
                save_settings(&self.settings);
                if self.settings.is_preview_open {
                    self.schedule_preview(cx);
                }
                cx.notify();
            }
            PaletteAction::CycleCompareMode => self.cycle_compare_mode(cx),
            PaletteAction::ToggleTheme => self.toggle_theme(cx),
            PaletteAction::SwitchLanguage => {
                self.active_dropdown = Some(DropdownKind::Language);
                cx.notify();
            }
            PaletteAction::ToggleSendTo => self.toggle_sendto(cx),
            #[cfg(not(feature = "offline"))]
            PaletteAction::CheckUpdates => self.open_update_modal(true, cx),
            PaletteAction::OpenSettings => {
                self.sendto_registered = sendto::is_registered();
                self.settings_modal_open = true;
                cx.notify();
            }
            PaletteAction::ClearQueue => self.request_clear_all(cx),
        }
    }

    fn on_palette_select_prev(
        &mut self,
        _: &PaletteSelectPrev,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.build_palette_items();
        let len = command_palette::filter_items(&items, self.palette.query(cx)).len();
        self.palette.move_selection(-1, len);
        cx.notify();
    }

    fn on_palette_select_next(
        &mut self,
        _: &PaletteSelectNext,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.build_palette_items();
        let len = command_palette::filter_items(&items, self.palette.query(cx)).len();
        self.palette.move_selection(1, len);
        cx.notify();
    }

    fn render_command_palette_overlay(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if !self.palette.open {
            return None;
        }
        let loc = self.loc();
        let items = self.build_palette_items();
        let labels = PaletteLabels {
            empty_message: loc.get("palette.empty").to_string(),
            hint_navigate: loc.get("palette.hint_navigate").to_string(),
            hint_run: loc.get("palette.hint_run").to_string(),
            hint_close: loc.get("palette.hint_close").to_string(),
        };
        command_palette::render_command_palette(
            &self.palette,
            &items,
            self.theme,
            labels,
            Self::close_command_palette,
            Self::on_palette_select_prev,
            Self::on_palette_select_next,
            |this, pos, cx| {
                if this.palette.selected_index != pos {
                    this.palette.selected_index = pos;
                    cx.notify();
                }
            },
            Self::execute_palette_action,
            cx,
        )
    }

    fn render_toast_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let toast = self.toast.as_ref()?;
        let t = self.theme;
        let bg = if toast.is_error {
            t.danger_bg
        } else {
            t.accent_soft
        };
        let border = if toast.is_error {
            t.danger
        } else {
            t.accent_border
        };
        let fg = if toast.is_error {
            t.danger
        } else {
            t.text_primary
        };
        let msg = toast.message.clone();

        Some(
            div()
                .id("oripix-toast")
                .w_full()
                .px(px(12.0))
                .py(px(5.0))
                .bg(bg)
                .border_b_1()
                .border_color(border)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(11.5))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(fg)
                        .truncate()
                        .child(msg),
                )
                .child(
                    div()
                        .id("btn-dismiss-toast")
                        .flex_shrink_0()
                        .px(px(5.0))
                        .py(px(1.0))
                        .rounded(px(4.0))
                        .text_size(px(11.5))
                        .text_color(t.text_secondary)
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(t.card_hover).text_color(t.text_primary))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toast = None;
                            cx.notify();
                        }))
                        .child("×"),
                ),
        )
    }

    pub fn select_preset(&mut self, kind: PresetKind, cx: &mut Context<Self>) {
        self.settings.apply_preset(kind);
        let kb_str = self.settings.target_size_kb.to_string();
        self.target_kb_input
            .update(cx, |inp, cx| inp.set_text_silent(kb_str, cx));
        save_settings(&self.settings);
        self.schedule_preview(cx);
        cx.notify();
    }

    pub fn set_target_size_kb_quick(&mut self, kb: u32, cx: &mut Context<Self>) {
        let clamped = kb.clamp(10, 20_000);
        self.settings.target_size_enabled = true;
        self.settings.target_size_kb = clamped;
        let kb_str = clamped.to_string();
        self.target_kb_input
            .update(cx, |inp, cx| inp.set_text_silent(kb_str, cx));
        self.mark_custom_and_refresh(cx);
    }

    pub fn mark_custom_and_refresh(&mut self, cx: &mut Context<Self>) {
        self.settings.preset = PresetKind::Custom;
        save_settings(&self.settings);
        self.schedule_preview(cx);
        cx.notify();
    }

    pub fn select_smart_tier(&mut self, tier: usize, cx: &mut Context<Self>) {
        let target = match tier {
            0 => 89.0,
            2 => 75.0,
            _ => 83.0,
        };
        self.settings.smart_enabled = true;
        self.settings.target_ssim2 = target;
        self.mark_custom_and_refresh(cx);
    }

    pub fn slider_bounds_for(&self, key: &'static str) -> Rc<Cell<Option<Bounds<Pixels>>>> {
        self.slider_bounds
            .get(key)
            .cloned()
            .unwrap_or_else(|| Rc::new(Cell::new(None)))
    }

    pub fn apply_slider_value(&mut self, slider: SliderId, val: f64, cx: &mut Context<Self>) {
        let mut changed = false;
        match slider {
            SliderId::TargetSsim2 => {
                if (self.settings.target_ssim2 - val).abs() >= 0.5 {
                    self.settings.target_ssim2 = val;
                    changed = true;
                }
            }
            SliderId::TargetSizeKb => {
                let v = (val.round() as u32).clamp(10, 20_000);
                if self.settings.target_size_kb != v || !self.settings.target_size_enabled {
                    self.settings.target_size_kb = v;
                    self.settings.target_size_enabled = true;
                    let kb_str = v.to_string();
                    self.target_kb_input
                        .update(cx, |inp, cx| inp.set_text_silent(kb_str, cx));
                    changed = true;
                }
            }
            SliderId::MaxColors => {
                let v = val.round() as i32;
                if self.settings.max_colors != v {
                    self.settings.max_colors = v;
                    changed = true;
                }
            }
            SliderId::Dithering => {
                let v = val.round() as i32;
                if self.settings.dithering_percent != v {
                    self.settings.dithering_percent = v;
                    changed = true;
                }
            }
            SliderId::OptimizationLevel => {
                let v = val.round() as i32;
                if self.settings.optimization_level != v {
                    self.settings.optimization_level = v;
                    changed = true;
                }
            }
            SliderId::JpegQuality => {
                let v = val.round() as i32;
                if self.settings.jpeg_quality != v {
                    self.settings.jpeg_quality = v;
                    changed = true;
                }
            }
            SliderId::WebPQuality => {
                let v = val.round() as i32;
                if self.settings.web_p_quality != v {
                    self.settings.web_p_quality = v;
                    changed = true;
                }
            }
            SliderId::WebPMethod => {
                let v = val.round() as i32;
                if self.settings.web_p_method != v {
                    self.settings.web_p_method = v;
                    changed = true;
                }
            }
        }
        if changed {
            self.settings.preset = PresetKind::Custom;
            save_settings(&self.settings);
            cx.notify();
        }
    }

    fn slider_key(slider: SliderId) -> &'static str {
        match slider {
            SliderId::TargetSsim2 => "slider-ssim2",
            SliderId::TargetSizeKb => "slider-target-kb",
            SliderId::MaxColors => "slider-colors",
            SliderId::Dithering => "slider-dither",
            SliderId::OptimizationLevel => "slider-oxipng",
            SliderId::JpegQuality => "slider-jpeg-q",
            SliderId::WebPQuality => "slider-webp-q",
            SliderId::WebPMethod => "slider-webp-m",
        }
    }

    // ========================================================================
    // Async native file / folder dialogs (rfd::AsyncFileDialog ONLY!)
    // ========================================================================

    pub fn open_add_files_dialog(&mut self, cx: &mut Context<Self>) {
        if self.is_modal_blocking() {
            return;
        }
        self.is_dialog_open = true;
        self.active_dropdown = None;
        self.context_menu = None;
        cx.notify();

        let loc = self.loc();
        let title = loc.get("dialog.select_images_title").to_string();
        let all_label = loc.get("dialog.filter_all_images").to_string();
        let png_label = loc.get("dialog.filter_png").to_string();
        let jpg_label = loc.get("dialog.filter_jpeg").to_string();
        let webp_label = loc.get("dialog.filter_webp").to_string();
        let tiff_label = loc.get("dialog.filter_tiff").to_string();

        let mut dialog = rfd::AsyncFileDialog::new()
            .set_title(title)
            .add_filter(
                all_label,
                &["png", "jpg", "jpeg", "jfif", "webp", "tif", "tiff", "bmp", "gif"],
            )
            .add_filter(png_label, &["png"])
            .add_filter(jpg_label, &["jpg", "jpeg", "jfif"])
            .add_filter(webp_label, &["webp"])
            .add_filter(tiff_label, &["tif", "tiff"]);

        if let Some(hwnd) = self.main_hwnd.as_ref() {
            dialog = dialog.set_parent(hwnd);
        }

        cx.spawn(async move |this, cx| {
            let paths: Vec<PathBuf> = dialog
                .pick_files()
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|h| h.path().to_path_buf())
                .collect();

            let _ = this.update(cx, |view, cx| {
                view.is_dialog_open = false;
                if !paths.is_empty() {
                    view.add_paths(paths, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_add_folder_dialog(&mut self, cx: &mut Context<Self>) {
        if self.is_modal_blocking() {
            return;
        }
        self.is_dialog_open = true;
        self.active_dropdown = None;
        self.context_menu = None;
        cx.notify();

        let title = self.loc().get("dialog.select_folders_title").to_string();
        let mut dialog = rfd::AsyncFileDialog::new().set_title(title);
        if let Some(hwnd) = self.main_hwnd.as_ref() {
            dialog = dialog.set_parent(hwnd);
        }

        cx.spawn(async move |this, cx| {
            let folder = dialog.pick_folder().await.map(|h| h.path().to_path_buf());
            let _ = this.update(cx, |view, cx| {
                view.is_dialog_open = false;
                if let Some(dir) = folder {
                    view.add_paths(vec![dir], cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_output_folder_dialog(&mut self, cx: &mut Context<Self>) {
        if self.is_modal_blocking() {
            return;
        }
        self.is_dialog_open = true;
        self.active_dropdown = None;
        self.context_menu = None;
        cx.notify();

        let title = self
            .loc()
            .get("dialog.select_output_folder_title")
            .to_string();
        let mut dialog = rfd::AsyncFileDialog::new().set_title(title);
        if !self.settings.output_directory.trim().is_empty() {
            let p = PathBuf::from(&self.settings.output_directory);
            if p.is_dir() {
                dialog = dialog.set_directory(p);
            }
        }
        if let Some(hwnd) = self.main_hwnd.as_ref() {
            dialog = dialog.set_parent(hwnd);
        }

        cx.spawn(async move |this, cx| {
            let folder = dialog.pick_folder().await.map(|h| h.path().to_path_buf());
            let _ = this.update(cx, |view, cx| {
                view.is_dialog_open = false;
                if let Some(dir) = folder {
                    let s = dir.to_string_lossy().into_owned();
                    view.settings.output_directory = s.clone();
                    view.output_dir_input
                        .update(cx, |inp, cx| inp.set_text_silent(s, cx));
                    save_settings(&view.settings);
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ========================================================================
    // Queue Management & Thumbnails
    // ========================================================================

    pub fn add_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let existing: HashSet<String> = self.items.iter().map(|i| i.key.clone()).collect();
        let discovered = engine::discover_images(&paths, &existing);
        let loc = self.loc();

        if discovered.is_empty() {
            self.status_message = loc.get("status.no_new_images").to_string();
            cx.notify();
            return;
        }

        let mut added_ids = Vec::with_capacity(discovered.len());
        let mut thumb_jobs = Vec::with_capacity(discovered.len());

        for d in discovered {
            let id = self.next_item_id;
            self.next_item_id += 1;
            let key = engine::normalize_key(&d.full_path);
            let file_name = d
                .full_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| d.full_path.to_string_lossy().into_owned());
            let dir_display = d
                .full_path
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let fmt = engine::guess_format_from_extension(&d.full_path);
            let badge = engine::format_short_name(fmt);

            thumb_jobs.push((id, d.full_path.clone()));
            added_ids.push(id);

            self.items.push(QueueItem {
                id,
                key,
                full_path: d.full_path,
                base_root: d.base_root,
                file_name,
                dir_display,
                format_badge: badge,
                original_size: d.original_size,
                output_size: None,
                output_path: None,
                output_format: None,
                width: 0,
                height: 0,
                output_width: None,
                output_height: None,
                original_color: ColorTypeCode::Unknown,
                output_color: ColorTypeCode::Unknown,
                palette_colors: 0,
                selected_colors: 0,
                achieved_ssim2: None,
                selected_quality: None,
                decision_flags: 0,
                state: QueueItemState::Pending,
                error_message: None,
                thumbnail: None,
            });
        }

        let added_count = added_ids.len();
        self.status_message = loc.fmt1("status.added_images", &added_count.to_string());

        if self.selected_item_id.is_none()
            && let Some(&first_id) = added_ids.first()
        {
            self.select_item(first_id, cx);
        }

        self.spawn_thumbnail_jobs(thumb_jobs, cx);
        cx.notify();
    }

    fn spawn_thumbnail_jobs(&self, jobs: Vec<(u64, PathBuf)>, cx: &mut Context<Self>) {
        if jobs.is_empty() {
            return;
        }
        let (tx, rx) = async_channel::unbounded::<(u64, u32, u32, Option<Arc<RenderImage>>)>();
        let _ = std::thread::Builder::new()
            .name("oripix-thumbs".into())
            .spawn(move || {
                for (id, path) in jobs {
                    let Ok(bytes) = fs::read(&path) else {
                        continue;
                    };
                    if let Ok(decoded) = engine::decode_rgba(&bytes) {
                        let thumb = engine::make_thumbnail(&decoded.rgba, decoded.width, decoded.height, 72);
                        if tx.send_blocking((id, decoded.width, decoded.height, thumb)).is_err() {
                            break;
                        }
                    }
                }
            });

        cx.spawn(async move |this, cx| {
            while let Ok((id, w, h, thumb)) = rx.recv().await {
                let updated = this.update(cx, |view, cx| {
                    if let Some(item) = view.items.iter_mut().find(|i| i.id == id) {
                        item.width = w;
                        item.height = h;
                        item.thumbnail = thumb;
                        cx.notify();
                    }
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn paste_from_clipboard(&mut self, cx: &mut Context<Self>) {
        if self.is_modal_blocking() {
            return;
        }
        let loc = self.loc();
        match win32::read_clipboard_image_or_files() {
            win32::ClipboardPaste::Files(paths) => {
                self.add_paths(paths, cx);
            }
            win32::ClipboardPaste::ImagePng(bytes) => {
                let dir = std::env::temp_dir().join("Oripix").join("ClipboardIn");
                let _ = fs::create_dir_all(&dir);
                let ts = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis());
                let file = dir.join(format!("clipboard_{ts}.png"));
                if fs::write(&file, &bytes).is_ok() {
                    if !self.settings.is_preview_open {
                        self.settings.is_preview_open = true;
                        save_settings(&self.settings);
                    }
                    let key = engine::normalize_key(&file);
                    self.add_paths(vec![file], cx);
                    if let Some(new_id) = self.items.iter().find(|i| i.key == key).map(|i| i.id) {
                        self.select_item(new_id, cx);
                    }
                    self.show_toast(loc.get("status.clipboard_pasted_preview"), false, cx);
                } else {
                    self.show_toast(loc.get("status.clipboard_empty"), true, cx);
                }
            }
            win32::ClipboardPaste::OpenFailed => {
                self.show_toast(loc.get("status.clipboard_open_failed"), true, cx);
            }
            win32::ClipboardPaste::Empty => {
                self.show_toast(loc.get("status.clipboard_empty"), true, cx);
            }
        }
    }

    pub fn copy_compressed_image(&mut self, cx: &mut Context<Self>) {
        let loc = self.loc();
        let Some(rgba) = self.preview.after_rgba.as_ref() else {
            self.show_toast(loc.get("status.copy_no_preview"), true, cx);
            return;
        };
        let staged = self.preview.after_bytes.as_ref().and_then(|bytes| {
            let dir = std::env::temp_dir().join("Oripix").join("ClipboardOut");
            let _ = fs::create_dir_all(&dir);
            let stem = self
                .selected_item_id
                .and_then(|id| self.items.iter().find(|i| i.id == id))
                .and_then(|i| i.full_path.file_stem())
                .and_then(|s| s.to_str())
                .unwrap_or("oripix");
            let ext = match self.preview.after_format {
                ImageFormat::Png => ".png",
                ImageFormat::Jpeg => ".jpg",
                ImageFormat::WebP => ".webp",
                ImageFormat::Tiff => ".tif",
                _ => ".png",
            };
            let path = dir.join(format!("{stem}_min{ext}"));
            fs::write(&path, bytes).ok().map(|()| path)
        });

        match win32::copy_image_to_clipboard(&rgba.rgba, rgba.width, rgba.height, staged.as_deref()) {
            Ok(()) => {
                let msg = if let Some(b) = self.preview.after_bytes.as_ref() {
                    loc.fmt1(
                        "status.copied_clipboard_with_size",
                        &engine::format_bytes(b.len() as u64),
                    )
                } else {
                    loc.get("status.copied_clipboard").to_string()
                };
                self.show_toast(msg, false, cx);
            }
            Err(win32::ClipboardCopyError::OpenFailed) => {
                self.show_toast(loc.get("status.clipboard_open_failed"), true, cx);
            }
            Err(_) => {
                self.show_toast(loc.get("status.copy_failed"), true, cx);
            }
        }
    }

    pub fn select_item(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.selected_item_id == Some(id) && self.preview.source_id == Some(id) {
            return;
        }
        self.selected_item_id = Some(id);
        self.compare.reset_fit();
        // Auto-switch format tab in Advanced mode if OutputFormat is Auto
        if self.settings.output_format_index == 0
            && let Some(item) = self.items.iter().find(|i| i.id == id)
        {
            match engine::guess_format_from_extension(&item.full_path) {
                ImageFormat::Png => self.selected_format_tab = 0,
                ImageFormat::Jpeg => self.selected_format_tab = 1,
                ImageFormat::WebP => self.selected_format_tab = 2,
                ImageFormat::Tiff => self.selected_format_tab = 3,
                _ => {}
            }
        }
        self.schedule_preview(cx);
        cx.notify();
    }

    pub fn remove_item(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.is_running {
            return;
        }
        self.items.retain(|i| i.id != id);
        if self.selected_item_id == Some(id) {
            self.selected_item_id = self.items.first().map(|i| i.id);
            if let Some(next) = self.selected_item_id {
                self.compare.reset_fit();
                self.select_item(next, cx);
            } else {
                self.preview = PreviewState::default();
            }
        }
        cx.notify();
    }

    pub fn clear_completed(&mut self, cx: &mut Context<Self>) {
        if self.is_running {
            return;
        }
        self.items.retain(|i| !i.is_completed());
        if let Some(sel) = self.selected_item_id
            && !self.items.iter().any(|i| i.id == sel)
        {
            self.selected_item_id = self.items.first().map(|i| i.id);
            if let Some(next) = self.selected_item_id {
                self.select_item(next, cx);
            } else {
                self.preview = PreviewState::default();
            }
        }
        cx.notify();
    }

    pub fn request_clear_all(&mut self, cx: &mut Context<Self>) {
        if self.is_running || self.items.is_empty() {
            return;
        }
        if self.items.len() >= 10 {
            self.confirm_modal = Some(ConfirmAction::ClearAll(self.items.len()));
            cx.notify();
        } else {
            self.execute_clear_all(cx);
        }
    }

    pub fn execute_clear_all(&mut self, cx: &mut Context<Self>) {
        self.preview_cancel.store(true, Ordering::Relaxed);
        self.items.clear();
        self.selected_item_id = None;
        self.preview = PreviewState::default();
        self.batch_summary = None;
        self.overall_progress = 0.0;
        self.status_message = self.loc().get("status.queue_cleared").to_string();
        cx.notify();
    }

    pub fn open_item_original(&self, id: u64) {
        if let Some(item) = self.items.iter().find(|i| i.id == id) {
            let _ = win32::open_in_explorer(&item.full_path);
        }
    }

    pub fn open_item_output(&self, id: u64) {
        if let Some(item) = self.items.iter().find(|i| i.id == id)
            && let Some(out) = item.output_path.as_ref()
        {
            let _ = win32::open_in_explorer(out);
        }
    }

    pub fn copy_item_path(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(item) = self.items.iter().find(|i| i.id == id) {
            cx.write_to_clipboard(ClipboardItem::new_string(
                item.full_path.to_string_lossy().into_owned(),
            ));
            self.status_message = self.loc().get("status.path_copied").to_string();
            cx.notify();
        }
    }

    // ========================================================================
    // Live Preview Worker
    // ========================================================================

    pub fn schedule_preview(&mut self, cx: &mut Context<Self>) {
        if !self.settings.is_preview_open {
            return;
        }
        let Some(item_id) = self.selected_item_id else {
            self.preview = PreviewState::default();
            return;
        };
        let Some(item) = self.items.iter().find(|i| i.id == item_id) else {
            return;
        };

        self.preview_cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.preview_cancel = Arc::clone(&cancel);

        self.preview_seq = self.preview_seq.wrapping_add(1);
        let seq = self.preview_seq;
        let path = item.full_path.clone();
        let config = CompressionConfig::from_settings(&self.settings, true);
        let target_kb_opt = self
            .settings
            .target_size_enabled
            .then_some(self.settings.target_size_kb);
        let want_webp_hint = self.settings.output_format_index == 0
            && !self.settings.target_size_enabled
            && matches!(
                engine::guess_format_from_extension(&path),
                ImageFormat::Png | ImageFormat::Jpeg
            );

        self.preview.computing = true;
        self.preview.source_id = Some(item_id);
        cx.notify();

        let (tx, rx) = async_channel::bounded::<PreviewResult>(1);
        let _ = std::thread::Builder::new()
            .name("oripix-preview".into())
            .spawn(move || {
                let start = Instant::now();
                let Ok(input_bytes) = fs::read(&path) else {
                    return;
                };
                let original_size = input_bytes.len() as u64;
                if cancel.load(Ordering::Relaxed) {
                    return;
                }

                let before_decoded = engine::decode_rgba(&input_bytes).ok();
                let before_img = before_decoded
                    .as_ref()
                    .and_then(|d| engine::rgba_to_render_image(&d.rgba, d.width, d.height));
                let img_size = before_decoded
                    .as_ref()
                    .map_or((0, 0), |d| (d.width, d.height));

                let out = engine::compress_bytes(&input_bytes, &config, &cancel, None);
                if cancel.load(Ordering::Relaxed) || out.status == StatusCode::ErrCancelled {
                    return;
                }

                let (after_rgba, after_img, after_bytes) = match out.status {
                    StatusCode::Ok | StatusCode::FallbackLossless => {
                        if let Some(bytes) = out.data.clone() {
                            let dec = engine::decode_rgba(&bytes).ok();
                            let img = dec.as_ref().and_then(|d| {
                                engine::rgba_to_render_image(&d.rgba, d.width, d.height)
                            });
                            (dec, img, Some(bytes))
                        } else {
                            (before_decoded.clone(), before_img.clone(), None)
                        }
                    }
                    StatusCode::FallbackOriginal => {
                        (before_decoded.clone(), before_img.clone(), Some(input_bytes.clone()))
                    }
                    _ => (None, None, None),
                };

                let (diff_img, diff_metrics) =
                    if let (Some(b), Some(a)) = (before_decoded.as_ref(), after_rgba.as_ref()) {
                        let (img, m) = engine::generate_diff_heatmap(b, a);
                        (img, Some(m))
                    } else {
                        (None, None)
                    };

                // Optional WebP suggestion when PNG/JPEG is significantly larger than WebP
                let mut webp_suggestion = None;
                if want_webp_hint
                    && !cancel.load(Ordering::Relaxed)
                    && let Some(cur_len) = after_bytes.as_ref().map(|b| b.len() as u64)
                    && cur_len > 10_240
                {
                    let mut webp_cfg = config.clone();
                    webp_cfg.output_format = ImageFormat::WebP;
                    webp_cfg.format_auto_select = false;
                    let w_out = engine::compress_bytes(&input_bytes, &webp_cfg, &cancel, None);
                    if matches!(w_out.status, StatusCode::Ok)
                        && let Some(wb) = w_out.data.as_ref()
                    {
                        let wlen = wb.len() as u64;
                        if wlen < cur_len {
                            let extra_saved = cur_len - wlen;
                            let pct = (extra_saved as f64 / cur_len as f64) * 100.0;
                            if pct >= 15.0 && extra_saved >= 4096 {
                                webp_suggestion = Some((extra_saved, format!("-{pct:.0}%")));
                            }
                        }
                    }
                }

                let out_img_size = if out.width > 0 && out.height > 0 {
                    (out.width, out.height)
                } else {
                    img_size
                };
                let elapsed_ms = start.elapsed().as_millis() as u64;
                let _ = tx.send_blocking(PreviewResult {
                    seq,
                    item_id,
                    before_img,
                    after_img,
                    diff_img,
                    after_rgba,
                    after_bytes,
                    after_format: out.detected_format,
                    img_size,
                    out_img_size,
                    target_size_kb: target_kb_opt,
                    original_size,
                    out,
                    elapsed_ms,
                    diff_metrics,
                    webp_suggestion,
                });
            });

        cx.spawn(async move |this, cx| {
            match rx.recv().await {
                Ok(res) => {
                    let _ = this.update(cx, |view, cx| {
                        if view.preview_seq != res.seq {
                            return;
                        }
                        view.preview.computing = false;
                        view.preview.source_id = Some(res.item_id);
                        view.preview.before_img = res.before_img;
                        view.preview.after_img = res.after_img;
                        view.preview.diff_img = res.diff_img;
                        view.preview.after_rgba = res.after_rgba;
                        view.preview.output_size = res.after_bytes.as_ref().map(|b| b.len() as u64);
                        view.preview.after_bytes = res.after_bytes;
                        view.preview.after_format = res.after_format;
                        view.preview.img_size = res.img_size;
                        view.preview.out_img_size = res.out_img_size;
                        view.preview.target_size_kb = res.target_size_kb;
                        view.preview.original_size = res.original_size;
                        view.preview.status = Some(res.out.status);
                        view.preview.output_color = res.out.output_color_type;
                        view.preview.palette_colors = res.out.palette_colors;
                        view.preview.selected_colors = res.out.selected_colors;
                        view.preview.achieved_ssim2 = res.out.achieved_ssim2;
                        view.preview.selected_quality = res.out.selected_quality;
                        view.preview.decision_flags = res.out.decision_flags;
                        view.preview.elapsed_ms = res.elapsed_ms;
                        view.preview.diff_metrics = res.diff_metrics;
                        view.preview.error_text = if !matches!(
                            res.out.status,
                            StatusCode::Ok
                                | StatusCode::FallbackOriginal
                                | StatusCode::FallbackLossless
                        ) {
                            Some(engine::format_error_message(
                                &view.loc(),
                                res.out.status,
                                res.out.error_message.as_deref(),
                            ))
                        } else {
                            None
                        };
                        view.preview.suggestion_webp_saving = res.webp_suggestion;
                        cx.notify();
                    });
                }
                Err(_) => {
                    let _ = this.update(cx, |view, cx| {
                        if view.preview_seq == seq && view.preview.computing {
                            view.preview.computing = false;
                            cx.notify();
                        }
                    });
                }
            }
        })
        .detach();
    }

    // ========================================================================
    // Batch Compression Worker Pool
    // ========================================================================

    pub fn request_start_compression(
        &mut self,
        recompress_all: bool,
        single_item: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        if self.is_running || self.items.is_empty() {
            return;
        }
        let loc = self.loc();
        let out_cfg = OutputConfig::from_settings(&self.settings);
        if out_cfg.mode == OutputMode::OutputFolder && out_cfg.output_directory.trim().is_empty() {
            self.status_message = loc.get("status.specify_output_folder").to_string();
            cx.notify();
            return;
        }

        let target_count = self
            .collect_batch_targets(recompress_all, single_item)
            .len();
        if target_count == 0 {
            self.status_message = loc.get("status.all_already_compressed").to_string();
            cx.notify();
            return;
        }

        if out_cfg.mode == OutputMode::OverwriteOriginal && !out_cfg.backup_to_recycle_bin {
            self.confirm_modal = Some(ConfirmAction::PermanentOverwrite {
                count: target_count,
                recompress_all,
                single_item,
            });
            cx.notify();
            return;
        }

        self.execute_batch(recompress_all, single_item, cx);
    }

    fn collect_batch_targets(
        &self,
        recompress_all: bool,
        single_item: Option<u64>,
    ) -> Vec<(u64, PathBuf, Option<PathBuf>, u64)> {
        self.items
            .iter()
            .filter(|i| {
                if let Some(target_id) = single_item {
                    i.id == target_id
                } else if recompress_all {
                    true
                } else {
                    !i.is_completed()
                }
            })
            .map(|i| (i.id, i.full_path.clone(), i.base_root.clone(), i.original_size))
            .collect()
    }

    pub fn execute_batch(
        &mut self,
        recompress_all: bool,
        single_item: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let targets = self.collect_batch_targets(recompress_all, single_item);
        if targets.is_empty() {
            return;
        }
        let total = targets.len();
        for (id, _, _, _) in &targets {
            if let Some(item) = self.items.iter_mut().find(|i| i.id == *id) {
                item.state = QueueItemState::Pending;
                item.error_message = None;
                item.output_size = None;
            }
        }

        self.is_running = true;
        self.batch_summary = None;
        self.overall_progress = 0.0;
        let cancel = Arc::new(AtomicBool::new(false));
        self.batch_cancel = Arc::clone(&cancel);

        let loc = self.loc();
        self.status_message = loc.fmt2("status.compressing", "0", &total.to_string());
        cx.notify();

        let comp_cfg = CompressionConfig::from_settings(&self.settings, false);
        let out_cfg = OutputConfig::from_settings(&self.settings);
        let workers = if self.settings.parallelism_degree > 0 {
            self.settings.parallelism_degree
        } else {
            engine::default_parallelism()
        }
        .min(total)
        .max(1);

        let (tx, rx) = async_channel::unbounded::<BatchMsg>();

        let _ = std::thread::Builder::new()
            .name("oripix-batch-coord".into())
            .spawn(move || {
                let start = Instant::now();
                let queue = Arc::new(targets);
                let cursor = Arc::new(AtomicUsize::new(0));
                let stats_processed = Arc::new(AtomicUsize::new(0));
                let stats_errors = Arc::new(AtomicUsize::new(0));
                let stats_orig = Arc::new(std::sync::atomic::AtomicU64::new(0));
                let stats_out = Arc::new(std::sync::atomic::AtomicU64::new(0));
                let first_open = Arc::new(std::sync::Mutex::new(None::<PathBuf>));

                let mut handles = Vec::with_capacity(workers);
                for w_idx in 0..workers {
                    let q = Arc::clone(&queue);
                    let cur = Arc::clone(&cursor);
                    let cancel = Arc::clone(&cancel);
                    let tx = tx.clone();
                    let cfg = comp_cfg.clone();
                    let out_cfg = out_cfg.clone();
                    let s_proc = Arc::clone(&stats_processed);
                    let s_err = Arc::clone(&stats_errors);
                    let s_orig = Arc::clone(&stats_orig);
                    let s_out = Arc::clone(&stats_out);
                    let f_open = Arc::clone(&first_open);

                    if let Ok(h) = std::thread::Builder::new()
                        .name(format!("oripix-worker-{w_idx}"))
                        .spawn(move || {
                            loop {
                                if cancel.load(Ordering::Relaxed) {
                                    break;
                                }
                                let idx = cur.fetch_add(1, Ordering::Relaxed);
                                let Some((id, path, base_root, orig_len)) = q.get(idx) else {
                                    break;
                                };
                                let id = *id;
                                let _ = tx.send_blocking(BatchMsg::Started(id));

                                let meta = fs::metadata(path).ok();
                                let mtime = meta.as_ref().and_then(|m| m.modified().ok());
                                let input_bytes = match fs::read(path) {
                                    Ok(b) => b,
                                    Err(err) => {
                                        s_err.fetch_add(1, Ordering::Relaxed);
                                        let _ = tx.send_blocking(BatchMsg::Finished {
                                            id,
                                            output_path: None,
                                            output_size: *orig_len,
                                            original_size: *orig_len,
                                            out: CompressionOutput {
                                                status: StatusCode::ErrInvalidArg,
                                                detected_format: ImageFormat::Auto,
                                                data: None,
                                                error_message: Some(err.to_string()),
                                                width: 0,
                                                height: 0,
                                                original_color_type: ColorTypeCode::Unknown,
                                                output_color_type: ColorTypeCode::Unknown,
                                                palette_colors: 0,
                                                selected_colors: 0,
                                                achieved_ssim2: None,
                                                selected_quality: None,
                                                decision_flags: 0,
                                            },
                                            error_override: None,
                                        });
                                        continue;
                                    }
                                };
                                let real_orig = input_bytes.len() as u64;

                                let tx_prog = tx.clone();
                                let progress_cb = move |stage: u32, pct: u8| {
                                    let _ = tx_prog.try_send(BatchMsg::Progress(id, stage, pct));
                                };

                                let out = engine::compress_bytes(
                                    &input_bytes,
                                    &cfg,
                                    &cancel,
                                    Some(&progress_cb),
                                );

                                let dest_res = engine::resolve_output_path(
                                    path,
                                    base_root.as_deref(),
                                    &out_cfg,
                                    out.detected_format,
                                );

                                match (out.status, dest_res) {
                                    (
                                        StatusCode::Ok | StatusCode::FallbackLossless,
                                        Ok(dest_path),
                                    ) if out.data.is_some() => {
                                        let bytes = out.data.as_deref().unwrap();
                                        let out_len = bytes.len() as u64;
                                        match engine::write_output_safely(
                                            path, &dest_path, bytes, &out_cfg, mtime,
                                        ) {
                                            Ok(()) => {
                                                s_proc.fetch_add(1, Ordering::Relaxed);
                                                s_orig.fetch_add(real_orig, Ordering::Relaxed);
                                                s_out.fetch_add(out_len, Ordering::Relaxed);
                                                if let Ok(mut g) = f_open.lock()
                                                    && g.is_none()
                                                {
                                                    *g = dest_path.parent().map(PathBuf::from);
                                                }
                                                let _ = tx.send_blocking(BatchMsg::Finished {
                                                    id,
                                                    output_path: Some(dest_path),
                                                    output_size: out_len,
                                                    original_size: real_orig,
                                                    out,
                                                    error_override: None,
                                                });
                                            }
                                            Err(err) => {
                                                s_err.fetch_add(1, Ordering::Relaxed);
                                                let _ = tx.send_blocking(BatchMsg::Finished {
                                                    id,
                                                    output_path: None,
                                                    output_size: real_orig,
                                                    original_size: real_orig,
                                                    out,
                                                    error_override: Some(err),
                                                });
                                            }
                                        }
                                    }
                                    (StatusCode::FallbackOriginal, Ok(dest_path)) => {
                                        let is_overwrite = engine::normalize_key(path)
                                            == engine::normalize_key(&dest_path);
                                        let write_res = if is_overwrite {
                                            Ok(())
                                        } else {
                                            engine::write_output_safely(
                                                path,
                                                &dest_path,
                                                &input_bytes,
                                                &out_cfg,
                                                mtime,
                                            )
                                        };
                                        match write_res {
                                            Ok(()) => {
                                                s_proc.fetch_add(1, Ordering::Relaxed);
                                                s_orig.fetch_add(real_orig, Ordering::Relaxed);
                                                s_out.fetch_add(real_orig, Ordering::Relaxed);
                                                if let Ok(mut g) = f_open.lock()
                                                    && g.is_none()
                                                {
                                                    *g = dest_path.parent().map(PathBuf::from);
                                                }
                                                let _ = tx.send_blocking(BatchMsg::Finished {
                                                    id,
                                                    output_path: Some(dest_path),
                                                    output_size: real_orig,
                                                    original_size: real_orig,
                                                    out,
                                                    error_override: None,
                                                });
                                            }
                                            Err(err) => {
                                                s_err.fetch_add(1, Ordering::Relaxed);
                                                let _ = tx.send_blocking(BatchMsg::Finished {
                                                    id,
                                                    output_path: None,
                                                    output_size: real_orig,
                                                    original_size: real_orig,
                                                    out,
                                                    error_override: Some(err),
                                                });
                                            }
                                        }
                                    }
                                    (_, Err(err_key)) => {
                                        s_err.fetch_add(1, Ordering::Relaxed);
                                        let _ = tx.send_blocking(BatchMsg::Finished {
                                            id,
                                            output_path: None,
                                            output_size: real_orig,
                                            original_size: real_orig,
                                            out,
                                            error_override: Some(err_key),
                                        });
                                    }
                                    _ => {
                                        if out.status != StatusCode::ErrCancelled {
                                            s_err.fetch_add(1, Ordering::Relaxed);
                                        }
                                        let _ = tx.send_blocking(BatchMsg::Finished {
                                            id,
                                            output_path: None,
                                            output_size: real_orig,
                                            original_size: real_orig,
                                            out,
                                            error_override: None,
                                        });
                                    }
                                }
                            }
                        })
                    {
                        handles.push(h);
                    }
                }

                for h in handles {
                    let _ = h.join();
                }

                let open_target = if out_cfg.mode == OutputMode::OutputFolder
                    && !out_cfg.output_directory.trim().is_empty()
                {
                    Some(PathBuf::from(&out_cfg.output_directory))
                } else {
                    first_open.lock().ok().and_then(|g| g.clone())
                };

                let _ = tx.send_blocking(BatchMsg::AllDone {
                    processed: stats_processed.load(Ordering::Relaxed),
                    orig_sum: stats_orig.load(Ordering::Relaxed),
                    out_sum: stats_out.load(Ordering::Relaxed),
                    error_count: stats_errors.load(Ordering::Relaxed),
                    elapsed: start.elapsed(),
                    open_target,
                    cancelled: cancel.load(Ordering::Relaxed),
                });
            });

        cx.spawn(async move |this, cx| {
            let mut finished_count = 0usize;
            while let Ok(msg) = rx.recv().await {
                let stop = this.update(cx, |view, cx| match msg {
                    BatchMsg::Started(id) => {
                        if let Some(item) = view.items.iter_mut().find(|i| i.id == id) {
                            item.state = QueueItemState::Running { stage: 0, percent: 0 };
                            cx.notify();
                        }
                        false
                    }
                    BatchMsg::Progress(id, stage, pct) => {
                        if let Some(item) = view.items.iter_mut().find(|i| i.id == id) {
                            item.state = QueueItemState::Running { stage, percent: pct };
                            cx.notify();
                        }
                        false
                    }
                    BatchMsg::Finished {
                        id,
                        output_path,
                        output_size,
                        original_size,
                        out,
                        error_override,
                    } => {
                        finished_count += 1;
                        let loc = view.loc();
                        if let Some(item) = view.items.iter_mut().find(|i| i.id == id) {
                            item.original_size = original_size;
                            if out.width > 0 && out.height > 0 {
                                if (out.decision_flags & DECISION_RESIZED) != 0 {
                                    item.output_width = Some(out.width);
                                    item.output_height = Some(out.height);
                                } else {
                                    item.width = out.width;
                                    item.height = out.height;
                                    item.output_width = None;
                                    item.output_height = None;
                                }
                            }
                            item.original_color = out.original_color_type;
                            item.output_color = out.output_color_type;
                            item.palette_colors = out.palette_colors;
                            item.selected_colors = out.selected_colors;
                            item.achieved_ssim2 = out.achieved_ssim2;
                            item.selected_quality = out.selected_quality;
                            item.decision_flags = out.decision_flags;
                            item.output_format = Some(out.detected_format);

                            if let Some(err) = error_override {
                                item.state = QueueItemState::Error;
                                item.error_message = Some(if err.starts_with("error.") {
                                    loc.get(&err).to_string()
                                } else {
                                    err
                                });
                            } else {
                                match out.status {
                                    StatusCode::Ok | StatusCode::FallbackLossless => {
                                        item.state = QueueItemState::Done;
                                        item.output_size = Some(output_size);
                                        item.output_path = output_path;
                                        item.error_message = None;
                                    }
                                    StatusCode::FallbackOriginal => {
                                        item.state = QueueItemState::KeptOriginal;
                                        item.output_size = Some(original_size);
                                        item.output_path = output_path;
                                        item.error_message = None;
                                    }
                                    StatusCode::ErrCancelled => {
                                        item.state = QueueItemState::Cancelled;
                                        item.error_message = Some(loc.get("error.cancelled").to_string());
                                    }
                                    _ => {
                                        item.state = QueueItemState::Error;
                                        item.error_message = Some(engine::format_error_message(
                                            &loc,
                                            out.status,
                                            out.error_message.as_deref(),
                                        ));
                                    }
                                }
                            }
                        }
                        view.overall_progress =
                            ((finished_count as f32 / total.max(1) as f32) * 100.0).min(100.0);
                        view.status_message = loc.fmt2(
                            "status.compressing",
                            &finished_count.to_string(),
                            &total.to_string(),
                        );
                        cx.notify();
                        false
                    }
                    BatchMsg::AllDone {
                        processed,
                        orig_sum,
                        out_sum,
                        error_count,
                        elapsed,
                        open_target,
                        cancelled,
                    } => {
                        view.is_running = false;
                        let loc = view.loc();
                        if cancelled {
                            view.status_message = loc.get("status.cancelled").to_string();
                        } else {
                            view.overall_progress = 100.0;
                            view.status_message = loc.fmt2(
                                "status.done",
                                &processed.to_string(),
                                &total.to_string(),
                            );
                            if processed > 0 || error_count > 0 {
                                if single_item.is_some() && processed == 1 && error_count == 0 {
                                    let msg = loc.fmt3(
                                        "status.recompressed_single",
                                        &engine::format_bytes(orig_sum),
                                        &engine::format_bytes(out_sum),
                                        &engine::format_savings_percent(orig_sum, out_sum),
                                    );
                                    view.show_toast(msg, false, cx);
                                } else {
                                    view.batch_summary = Some(BatchSummary {
                                        processed_count: processed,
                                        orig_sum,
                                        out_sum,
                                        elapsed,
                                        error_count,
                                        open_target,
                                    });
                                }
                            }
                            if view.settings.is_preview_open && view.selected_item_id.is_some() {
                                view.schedule_preview(cx);
                            }
                        }
                        cx.notify();
                        true
                    }
                });
                if stop.unwrap_or(true) {
                    break;
                }
            }
        })
        .detach();
    }

    // ========================================================================
    // Self-Updater Flow (WinHTTP + BCrypt SHA-256)
    // ========================================================================

    #[cfg(not(feature = "offline"))]
    pub fn open_update_modal(&mut self, check_now: bool, cx: &mut Context<Self>) {
        self.active_dropdown = None;
        self.context_menu = None;
        self.settings_modal_open = false;
        self.update_modal_open = true;
        if let Some(info) = self.update_available.clone()
            && !self.is_update_in_progress()
            && !check_now
        {
            self.update_state = UpdateUiState::Available(info);
        }
        if check_now {
            self.start_update_check(true, cx);
        }
        cx.notify();
    }

    #[cfg(not(feature = "offline"))]
    pub fn close_update_modal(&mut self, cx: &mut Context<Self>) {
        if self.is_update_in_progress() {
            return;
        }
        self.update_modal_open = false;
        cx.notify();
    }

    #[cfg(not(feature = "offline"))]
    pub fn start_update_check(&mut self, manual: bool, cx: &mut Context<Self>) {
        if self.update_busy || self.is_update_in_progress() {
            return;
        }
        self.update_busy = true;
        if manual || self.update_modal_open {
            self.update_state = UpdateUiState::Checking;
        }
        cx.notify();

        let (tx, rx) = async_channel::bounded::<Result<CheckOutcome, String>>(1);
        let _ = std::thread::Builder::new()
            .name("oripix-updater-check".into())
            .spawn(move || {
                let res = updater::check_latest_release();
                let _ = tx.send_blocking(res);
            });

        cx.spawn(async move |this, cx| {
            match rx.recv().await {
                Ok(result) => {
                    let _ = this.update(cx, |view, cx| {
                        view.update_busy = false;
                        match result {
                            Ok(CheckOutcome::UpdateAvailable(info)) => {
                                view.settings.last_update_check_epoch =
                                    updater::current_epoch_secs();
                                save_settings(&view.settings);
                                view.update_available = Some(info.clone());
                                if manual || view.update_modal_open {
                                    view.update_state = UpdateUiState::Available(info);
                                }
                            }
                            Ok(CheckOutcome::UpToDate) => {
                                view.settings.last_update_check_epoch =
                                    updater::current_epoch_secs();
                                save_settings(&view.settings);
                                view.update_available = None;
                                if manual || view.update_modal_open {
                                    view.update_state = UpdateUiState::UpToDate;
                                }
                            }
                            Err(err) => {
                                if manual || view.update_modal_open {
                                    view.update_state = UpdateUiState::Error(err);
                                }
                            }
                        }
                        cx.notify();
                    });
                }
                Err(_) => {
                    let _ = this.update(cx, |view, cx| {
                        view.update_busy = false;
                        if manual || view.update_modal_open {
                            view.update_state = UpdateUiState::Error(
                                view.loc().get("update.check_failed").to_string(),
                            );
                        }
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    #[cfg(not(feature = "offline"))]
    pub fn start_self_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_running || self.is_update_in_progress() {
            return;
        }
        let Some(info) = self.update_available.clone() else {
            return;
        };
        if !info.can_self_update() {
            self.update_state =
                UpdateUiState::Error(self.loc().get("update.err_checksum_missing").to_string());
            cx.notify();
            return;
        }

        self.update_busy = true;
        self.update_state = UpdateUiState::Downloading {
            downloaded: 0,
            total: info.asset_size,
        };
        cx.notify();

        let (tx, rx) = async_channel::unbounded::<UpdateProgress>();
        let _ = std::thread::Builder::new()
            .name("oripix-updater-dl".into())
            .spawn(move || {
                let tx_p = tx.clone();
                match updater::download_and_verify_update(&info, move |p| {
                    let _ = tx_p.try_send(p);
                }) {
                    Ok(verified) => {
                        let _ = tx.send_blocking(UpdateProgress::Ready(verified));
                    }
                    Err(err) => {
                        let _ = tx.send_blocking(UpdateProgress::Failed(err));
                    }
                }
            });

        let view_entity = cx.entity();
        window
            .spawn(cx, async move |cx| {
                let mut completed = false;
                while let Ok(progress) = rx.recv().await {
                    let done = cx.update(|window, cx| {
                        view_entity.update(cx, |view, cx| match progress {
                            UpdateProgress::Downloading { downloaded, total } => {
                                view.update_state =
                                    UpdateUiState::Downloading { downloaded, total };
                                cx.notify();
                                false
                            }
                            UpdateProgress::Verifying => {
                                view.update_state = UpdateUiState::Verifying;
                                cx.notify();
                                false
                            }
                            UpdateProgress::Ready(verified) => {
                                view.update_state = UpdateUiState::Replacing;
                                cx.notify();
                                if let Err(err) = updater::swap_executable(
                                    &verified.exe_path,
                                    &verified.part_path,
                                    &verified.old_path,
                                ) {
                                    view.update_busy = false;
                                    view.update_state = UpdateUiState::Error(err);
                                    cx.notify();
                                    return true;
                                }
                                view.update_state = UpdateUiState::Launching;
                                cx.notify();
                                let (w, h, max) = crate::capture_window_size(window);
                                view.shutdown_and_save(w, h, max);
                                if let Err(err) =
                                    updater::launch_updated_executable(&verified.exe_path)
                                {
                                    view.update_busy = false;
                                    view.update_state = UpdateUiState::Error(err);
                                    cx.notify();
                                    return true;
                                }
                                window.remove_window();
                                true
                            }
                            UpdateProgress::Failed(err) => {
                                view.update_busy = false;
                                view.update_state = UpdateUiState::Error(err);
                                cx.notify();
                                true
                            }
                        })
                    });
                    if done.unwrap_or(true) {
                        completed = true;
                        break;
                    }
                }
                if !completed {
                    let _ = cx.update(|_, cx| {
                        view_entity.update(cx, |view, cx| {
                            view.update_busy = false;
                            view.update_state =
                                UpdateUiState::Error(view.loc().get("update.err_failed").to_string());
                            cx.notify();
                        });
                    });
                }
            })
            .detach();
    }

    // ========================================================================
    // Action & Pointer Handlers
    // ========================================================================

    fn on_action_open_files(&mut self, _: &OpenFiles, _: &mut Window, cx: &mut Context<Self>) {
        self.open_add_files_dialog(cx);
    }

    fn on_action_toggle_palette(
        &mut self,
        _: &ToggleCommandPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_command_palette(window, cx);
    }

    fn on_action_paste(&mut self, _: &PasteClipboard, _: &mut Window, cx: &mut Context<Self>) {
        self.paste_from_clipboard(cx);
    }

    fn on_action_copy(&mut self, _: &CopyPreview, _: &mut Window, cx: &mut Context<Self>) {
        self.copy_compressed_image(cx);
    }

    fn on_action_toggle_preview(
        &mut self,
        _: &TogglePreview,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_modal_blocking() {
            return;
        }
        self.settings.is_preview_open = !self.settings.is_preview_open;
        save_settings(&self.settings);
        if self.settings.is_preview_open {
            self.schedule_preview(cx);
        }
        cx.notify();
    }

    fn on_action_start(&mut self, _: &StartCompression, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_modal_blocking() {
            return;
        }
        self.request_start_compression(false, None, cx);
    }

    fn on_action_cancel_or_close(
        &mut self,
        _: &CancelOrClose,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.palette.open {
            self.close_command_palette(window, cx);
            return;
        }
        if self.active_dropdown.is_some() {
            self.active_dropdown = None;
            cx.notify();
            return;
        }
        if self.context_menu.is_some() {
            self.context_menu = None;
            cx.notify();
            return;
        }
        if self.confirm_modal.is_some() {
            self.confirm_modal = None;
            cx.notify();
            return;
        }
        #[cfg(not(feature = "offline"))]
        if self.update_modal_open {
            self.close_update_modal(cx);
            return;
        }
        if self.settings_modal_open {
            self.settings_modal_open = false;
            cx.notify();
            return;
        }
        if self.is_running {
            self.batch_cancel.store(true, Ordering::Relaxed);
            self.status_message = self.loc().get("status.cancelling").to_string();
            cx.notify();
        }
    }

    fn on_root_key_down(
        &mut self,
        ev: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ev.keystroke.key == "space"
            && !ev.keystroke.modifiers.control
            && !ev.keystroke.modifiers.alt
            && !self.is_modal_blocking()
            && self.active_dropdown.is_none()
            && self.context_menu.is_none()
            && self.preview.before_img.is_some()
            && !self.suffix_input.read(cx).focus_handle(cx).is_focused(window)
            && !self
                .output_dir_input
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
            && !self
                .target_kb_input
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
        {
            self.hold_original = !self.hold_original;
            cx.notify();
        }
    }

    fn on_compare_mouse_down(
        &mut self,
        ev: &MouseDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.preview.before_img.is_none() {
            return;
        }
        if ev.click_count >= 2 {
            self.compare.reset_fit();
            cx.notify();
            return;
        }
        let mode = CompareViewMode::from_index(self.settings.preview_view_mode_index);
        self.compare.last_mouse = Some(ev.position);
        if mode == CompareViewMode::Split && self.compare.is_near_divider(ev.position.x) {
            self.compare.drag_kind = CompareDragKind::Divider;
            self.compare.update_split_from_x(ev.position.x);
        } else {
            self.compare.drag_kind = CompareDragKind::Pan;
        }
        cx.notify();
    }

    fn on_compare_wheel(&mut self, ev: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.preview.before_img.is_none() {
            return;
        }
        let mode = CompareViewMode::from_index(self.settings.preview_view_mode_index);
        self.compare
            .handle_wheel(ev.delta, ev.position, self.preview.img_size, mode);
        cx.notify();
    }

    fn on_root_mouse_move(&mut self, ev: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_drag_over {
            self.is_drag_over = false;
            cx.notify();
        }
        if let Some(slider) = self.active_slider {
            if let Some(slot) = self.slider_bounds.get(Self::slider_key(slider))
                && let Some(bounds) = slot.get()
            {
                let next_val = slider.value_from_x(ev.position.x, bounds);
                self.apply_slider_value(slider, next_val, cx);
            }
            return;
        }

        match self.compare.drag_kind {
            CompareDragKind::Divider => {
                self.compare.update_split_from_x(ev.position.x);
                cx.notify();
            }
            CompareDragKind::Pan => {
                if let Some(prev) = self.compare.last_mouse {
                    self.compare.pan_x += f32::from(ev.position.x - prev.x);
                    self.compare.pan_y += f32::from(ev.position.y - prev.y);
                }
                self.compare.last_mouse = Some(ev.position);
                cx.notify();
            }
            CompareDragKind::None => {}
        }
    }

    fn on_root_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.active_slider.take().is_some() {
            self.schedule_preview(cx);
            cx.notify();
        }
        if self.compare.drag_kind != CompareDragKind::None {
            self.compare.drag_kind = CompareDragKind::None;
            self.compare.last_mouse = None;
            cx.notify();
        }
    }

    // ========================================================================
    // Helper Labels
    // ========================================================================

    pub fn filter_label(&self, idx: usize) -> String {
        let loc = self.loc();
        if self.items.is_empty() {
            return match idx {
                1 => loc.get("queue.filter.pending"),
                2 => loc.get("queue.filter.done"),
                3 => loc.get("queue.filter.fallback"),
                4 => loc.get("queue.filter.error"),
                _ => loc.get("queue.filter.all"),
            }
            .to_string();
        }
        let count = self.items.iter().filter(|i| i.matches_filter(idx)).count();
        let key = match idx {
            1 => "queue.filter.pending_count",
            2 => "queue.filter.done_count",
            3 => "queue.filter.fallback_count",
            4 => "queue.filter.error_count",
            _ => "queue.filter.all_count",
        };
        loc.fmt1(key, &count.to_string())
    }

    pub fn sort_label(&self, idx: usize) -> String {
        let loc = self.loc();
        match idx {
            1 => loc.get("queue.sort.savings_desc"),
            2 => loc.get("queue.sort.savings_asc"),
            3 => loc.get("queue.sort.size_desc"),
            _ => loc.get("queue.sort.added"),
        }
        .to_string()
    }

    pub fn max_long_edge_options() -> [u32; 6] {
        [0, 1200, 1600, 2048, 2560, 3840]
    }

    pub fn max_long_edge_label(&self, edge_px: u32) -> String {
        let loc = self.loc();
        if edge_px == 0 {
            loc.get("option.long_edge.none").to_string()
        } else {
            loc.fmt1("option.long_edge.px", &edge_px.to_string())
        }
    }

    pub fn output_format_label(&self, idx: usize) -> String {
        let loc = self.loc();
        match idx {
            1 => loc.get("option.output_format.png"),
            2 => loc.get("option.output_format.jpeg"),
            3 => loc.get("option.output_format.webp"),
            4 => loc.get("option.output_format.tiff"),
            5 => loc.get("option.output_format.best_auto"),
            _ => loc.get("option.output_format.auto"),
        }
        .to_string()
    }

    pub fn preview_mode_label(&self, idx: usize) -> String {
        let loc = self.loc();
        match idx {
            1 => loc.get("preview.mode.side_by_side"),
            2 => loc.get("preview.mode.diff"),
            _ => loc.get("preview.mode.split"),
        }
        .to_string()
    }

    pub fn preview_backdrop_label(&self, idx: usize) -> String {
        let loc = self.loc();
        match idx {
            1 => loc.get("preview.backdrop.white"),
            2 => loc.get("preview.backdrop.black"),
            3 => loc.get("preview.backdrop.chroma_green"),
            _ => loc.get("preview.backdrop.checkerboard"),
        }
        .to_string()
    }

    pub fn parallelism_options(&self) -> Vec<(usize, String)> {
        let loc = self.loc();
        let auto = engine::default_parallelism();
        let max_cpu = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let mut opts = vec![
            (0, loc.fmt1("option.parallelism.auto", &auto.to_string())),
            (1, loc.get("option.parallelism.single").to_string()),
        ];
        for n in [2usize, 4, 8] {
            if n < max_cpu {
                opts.push((n, loc.fmt1("option.parallelism.threads", &n.to_string())));
            }
        }
        if max_cpu > 1 {
            opts.push((
                max_cpu,
                loc.fmt1("option.parallelism.max", &max_cpu.to_string()),
            ));
        }
        opts
    }

    fn total_summary_text(&self) -> String {
        let loc = self.loc();
        if self.items.is_empty() {
            return loc.get("bottom.no_files").to_string();
        }
        let total = self.items.len();
        let done_items: Vec<&QueueItem> = self.items.iter().filter(|i| i.is_completed()).collect();
        if done_items.is_empty() {
            let sum: u64 = self.items.iter().map(|i| i.original_size).sum();
            return loc.fmt2(
                "bottom.total_files",
                &total.to_string(),
                &engine::format_bytes(sum),
            );
        }
        let orig_sum: u64 = done_items.iter().map(|i| i.original_size).sum();
        let out_sum: u64 = done_items
            .iter()
            .map(|i| i.output_size.unwrap_or(i.original_size))
            .sum();
        loc.fmt5(
            "bottom.total_files_done",
            &total.to_string(),
            &done_items.len().to_string(),
            &engine::format_bytes(orig_sum),
            &engine::format_bytes(out_sum),
            &engine::format_savings_percent(orig_sum, out_sum),
        )
    }

    // ========================================================================
    // Render Sections
    // ========================================================================

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let loc = self.loc();
        let preset_name = loc.get(&format!("{}.name", self.settings.preset.definition().loc_prefix)).to_string();
        #[cfg(not(feature = "offline"))]
        let update_btn = {
            let has_update = self.update_available.is_some();
            let is_checking =
                self.update_busy && matches!(self.update_state, UpdateUiState::Checking);
            let update_tooltip: SharedString = if is_checking {
                loc.get("update.checking").to_string().into()
            } else if let Some(info) = self.update_available.as_ref() {
                loc.fmt1("update.badge_tooltip", &info.version).into()
            } else {
                loc.get("update.check_now_button").to_string().into()
            };
            Some(
                div()
                    .id("btn-update-toolbar")
                    .relative()
                    .flex_shrink_0()
                    .w(px(30.0))
                    .h(px(28.0))
                    .rounded(px(6.0))
                    .bg(if has_update { t.success_bg } else { t.card_bg })
                    .border_1()
                    .border_color(if has_update {
                        t.success_border
                    } else {
                        t.border
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor(CursorStyle::PointingHand)
                    .hover(move |s| s.bg(t.card_hover).border_color(t.accent))
                    .tooltip(move |_, cx| SimpleTooltip::build(update_tooltip.clone(), t, cx))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let should_check = this.update_available.is_none();
                        this.open_update_modal(should_check, cx);
                    }))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(if has_update {
                                t.success
                            } else if is_checking {
                                t.text_muted
                            } else {
                                t.text_primary
                            })
                            .child("↻"),
                    )
                    .when(has_update, |el| {
                        el.child(
                            div()
                                .absolute()
                                .top(px(2.0))
                                .right(px(2.0))
                                .w(px(7.0))
                                .h(px(7.0))
                                .rounded(px(999.0))
                                .bg(t.success),
                        )
                    }),
            )
        };
        #[cfg(feature = "offline")]
        let update_btn: Option<gpui::Stateful<gpui::Div>> = None;

        let theme_icon = if t.is_dark { "☀" } else { "🌙" };
        let theme_tip: SharedString = loc.resolved.theme_label(!t.is_dark).into();
        let palette_tip: SharedString = loc.get("toolbar.palette_tooltip").to_string().into();
        let paste_tip: SharedString = loc.get("toolbar.paste_tooltip").to_string().into();
        let preview_tip: SharedString = loc.get("toolbar.preview_tooltip").to_string().into();
        let settings_tip: SharedString = loc.get("toolbar.settings_tooltip").to_string().into();

        div()
            .w_full()
            .px(px(12.0))
            .py(px(7.0))
            .bg(t.bar_bg)
            .border_b_1()
            .border_color(t.border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            // Left: Brand + Preset Badge + Action Buttons
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .min_w_0()
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(16.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .child("Oripix"),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .px(px(8.0))
                            .py(px(2.5))
                            .rounded(px(10.0))
                            .bg(t.accent_soft)
                            .border_1()
                            .border_color(t.accent_border)
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .child(preset_name),
                    )
                    .child(toolbar_btn(
                        "btn-add-files",
                        loc.get("toolbar.add_files"),
                        None,
                        false,
                        t,
                        cx.listener(|this, _, _, cx| this.open_add_files_dialog(cx)),
                    ))
                    .child(toolbar_btn(
                        "btn-add-folders",
                        loc.get("toolbar.add_folders"),
                        None,
                        false,
                        t,
                        cx.listener(|this, _, _, cx| this.open_add_folder_dialog(cx)),
                    ))
                    .child(toolbar_btn(
                        "btn-paste",
                        loc.get("toolbar.paste"),
                        Some(paste_tip),
                        false,
                        t,
                        cx.listener(|this, _, _, cx| this.paste_from_clipboard(cx)),
                    )),
            )
            // Right: Command Palette, Update icon, Theme toggle, Preview toggle, Settings
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("btn-palette-toolbar")
                            .flex_shrink_0()
                            .h(px(28.0))
                            .px(px(7.0))
                            .rounded(px(6.0))
                            .bg(if self.palette.open { t.accent } else { t.card_bg })
                            .border_1()
                            .border_color(if self.palette.open { t.accent } else { t.border })
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor(CursorStyle::PointingHand)
                            .hover(move |s| s.bg(t.card_hover).border_color(t.accent))
                            .tooltip(move |_, cx| SimpleTooltip::build(palette_tip.clone(), t, cx))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_command_palette(window, cx);
                            }))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(if self.palette.open {
                                        t.accent_text
                                    } else {
                                        t.text_primary
                                    })
                                    .child(">_"),
                            ),
                    )
                    .children(update_btn)
                    .child(
                        div()
                            .id("btn-theme-toggle")
                            .flex_shrink_0()
                            .w(px(30.0))
                            .h(px(28.0))
                            .rounded(px(6.0))
                            .bg(t.card_bg)
                            .border_1()
                            .border_color(t.border)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor(CursorStyle::PointingHand)
                            .hover(move |s| s.bg(t.card_hover).border_color(t.accent))
                            .tooltip(move |_, cx| SimpleTooltip::build(theme_tip.clone(), t, cx))
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_theme(cx)))
                            .child(div().text_size(px(13.0)).text_color(t.text_primary).child(theme_icon)),
                    )
                    .child(toolbar_btn(
                        "btn-preview-toggle",
                        loc.get("toolbar.preview"),
                        Some(preview_tip),
                        self.settings.is_preview_open,
                        t,
                        cx.listener(|this, _, _, cx| {
                            this.settings.is_preview_open = !this.settings.is_preview_open;
                            save_settings(&this.settings);
                            if this.settings.is_preview_open {
                                this.schedule_preview(cx);
                            }
                            cx.notify();
                        }),
                    ))
                    .child(toolbar_btn(
                        "btn-settings",
                        loc.get("toolbar.settings"),
                        Some(settings_tip),
                        self.settings_modal_open,
                        t,
                        cx.listener(|this, _, _, cx| {
                            this.active_dropdown = None;
                            this.context_menu = None;
                            this.sendto_registered = sendto::is_registered();
                            this.settings_modal_open = !this.settings_modal_open;
                            cx.notify();
                        }),
                    )),
            )
    }

    fn render_queue_and_preview(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let loc = self.loc();
        let has_completed = self.items.iter().any(|i| i.is_completed());
        let mut filtered_items: Vec<&QueueItem> = self
            .items
            .iter()
            .filter(|i| i.matches_filter(self.selected_filter_index))
            .collect();
        engine::sort_queue_refs(
            &mut filtered_items,
            QueueSortMode::from_index(self.settings.queue_sort_index),
            |i| (i.id, i.original_size, i.output_size),
        );
        let queue_rows: Vec<_> = filtered_items
            .into_iter()
            .map(|item| self.render_queue_row(item, cx))
            .collect();

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .p(px(10.0))
            // Queue Toolbar
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(5.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_wrap()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_secondary)
                                    .child(loc.get("queue.filter_label").to_string()),
                            )
                            .child(self.render_dropdown_trigger(
                                "dd-filter",
                                DropdownKind::Filter,
                                self.filter_label(self.selected_filter_index),
                                Some(112.0),
                                cx,
                            ))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_secondary)
                                    .child(loc.get("queue.sort_label").to_string()),
                            )
                            .child(self.render_dropdown_trigger(
                                "dd-sort",
                                DropdownKind::Sort,
                                self.sort_label(self.settings.queue_sort_index),
                                Some(116.0),
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .when(has_completed, |el| {
                                let tip: SharedString =
                                    loc.get("queue.recompress_all_tooltip").to_string().into();
                                el.child(toolbar_btn(
                                    "btn-recompress-all",
                                    loc.get("queue.recompress_all"),
                                    Some(tip),
                                    false,
                                    t,
                                    cx.listener(|this, _, _, cx| {
                                        this.request_start_compression(true, None, cx);
                                    }),
                                ))
                            })
                            .child(toolbar_btn(
                                "btn-clear-done",
                                loc.get("queue.clear_completed"),
                                None,
                                false,
                                t,
                                cx.listener(|this, _, _, cx| this.clear_completed(cx)),
                            ))
                            .child(toolbar_btn(
                                "btn-clear-all",
                                loc.get("queue.clear_all"),
                                None,
                                false,
                                t,
                                cx.listener(|this, _, _, cx| this.request_clear_all(cx)),
                            )),
                    ),
            )
            // Batch Summary Banner
            .when_some(self.batch_summary.as_ref(), |el, summary| {
                let headline = loc.fmt4(
                    "batch.summary_headline",
                    &summary.processed_count.to_string(),
                    &engine::format_bytes(summary.orig_sum),
                    &engine::format_bytes(summary.out_sum),
                    &engine::format_savings_percent(summary.orig_sum, summary.out_sum),
                );
                let saved = summary.orig_sum.saturating_sub(summary.out_sum);
                let elapsed_s = engine::format_elapsed_secs(summary.elapsed);
                let detail = if summary.error_count > 0 {
                    loc.fmt3(
                        "batch.summary_detail_errors",
                        &engine::format_bytes(saved),
                        &elapsed_s,
                        &summary.error_count.to_string(),
                    )
                } else {
                    loc.fmt2("batch.summary_detail", &engine::format_bytes(saved), &elapsed_s)
                };
                let open_target = summary.open_target.clone();

                el.child(
                    div()
                        .w_full()
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(8.0))
                        .bg(t.success_bg)
                        .border_1()
                        .border_color(t.success_border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(1.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .truncate()
                                        .child(headline),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_secondary)
                                        .truncate()
                                        .child(detail),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .flex_shrink_0()
                                .when_some(open_target, |el, target| {
                                    el.child(toolbar_btn(
                                        "btn-open-batch-out",
                                        loc.get("queue.open_output_folder"),
                                        None,
                                        false,
                                        t,
                                        cx.listener(move |_, _, _, _| {
                                            let _ = win32::open_in_explorer(&target);
                                        }),
                                    ))
                                })
                                .child(toolbar_btn(
                                    "btn-dismiss-summary",
                                    "×",
                                    None,
                                    false,
                                    t,
                                    cx.listener(|this, _, _, cx| {
                                        this.batch_summary = None;
                                        cx.notify();
                                    }),
                                )),
                        ),
                )
            })
            // Queue List / Empty Drop Zone
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(92.0))
                    .w_full()
                    .rounded(px(8.0))
                    .bg(t.card_bg)
                    .border_1()
                    .border_color(if self.is_drag_over { t.accent } else { t.border })
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .when(self.items.is_empty(), |el| {
                        let sample_tip: SharedString =
                            loc.get("onboarding.try_sample_tooltip").to_string().into();
                        el.items_center()
                            .justify_center()
                            .p(px(14.0))
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child(loc.get("queue.drop_title").to_string()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_muted)
                                    .child(loc.get("queue.drop_subtitle").to_string()),
                            )
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .flex()
                                    .items_center()
                                    .flex_wrap()
                                    .justify_center()
                                    .gap(px(7.0))
                                    .child(toolbar_btn(
                                        "btn-empty-try-sample",
                                        loc.get("onboarding.try_sample"),
                                        Some(sample_tip),
                                        true,
                                        t,
                                        cx.listener(|this, _, _, cx| {
                                            this.load_sample_demo_image(cx);
                                        }),
                                    ))
                                    .child(toolbar_btn(
                                        "btn-empty-select-images",
                                        loc.get("queue.select_images"),
                                        None,
                                        false,
                                        t,
                                        cx.listener(|this, _, _, cx| this.open_add_files_dialog(cx)),
                                    ))
                                    .child(toolbar_btn(
                                        "btn-empty-select-folders",
                                        loc.get("queue.select_folders"),
                                        None,
                                        false,
                                        t,
                                        cx.listener(|this, _, _, cx| this.open_add_folder_dialog(cx)),
                                    )),
                            )
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .flex()
                                    .items_center()
                                    .flex_wrap()
                                    .justify_center()
                                    .gap(px(12.0))
                                    .child(shortcut_hint(
                                        "Ctrl+O",
                                        loc.get("onboarding.shortcut_open"),
                                        t,
                                    ))
                                    .child(shortcut_hint(
                                        "Ctrl+V",
                                        loc.get("onboarding.shortcut_paste"),
                                        t,
                                    ))
                                    .child(shortcut_hint(
                                        "Ctrl+K",
                                        loc.get("onboarding.shortcut_palette"),
                                        t,
                                    ))
                                    .child(shortcut_hint(
                                        "F5",
                                        loc.get("onboarding.shortcut_compress"),
                                        t,
                                    )),
                            )
                    })
                    .when(!self.items.is_empty(), |el| {
                        el.child(
                            div()
                                .id("queue-scroll-list")
                                .flex_1()
                                .w_full()
                                .overflow_y_scroll()
                                .p(px(4.0))
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .children(queue_rows),
                        )
                    })
                    .when(self.is_drag_over, |el| {
                        el.child(
                            div()
                                .absolute()
                                .inset_0()
                                .bg(t.accent_soft)
                                .border_2()
                                .border_color(t.accent)
                                .rounded(px(8.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(loc.get("queue.drop_overlay").to_string()),
                                ),
                        )
                    }),
            )
            // Before / After Comparison Preview Pane
            .when(self.settings.is_preview_open, |el| {
                el.child(self.render_preview_pane(cx))
            })
    }

    fn render_queue_row(&self, item: &QueueItem, cx: &mut Context<Self>) -> gpui::AnyElement {
        let t = self.theme;
        let loc = self.loc();
        let is_selected = self.selected_item_id == Some(item.id);
        let item_id = item.id;

        let dims_text = if item.width > 0 && item.height > 0 {
            if let (Some(ow), Some(oh)) = (item.output_width, item.output_height)
                && (ow != item.width || oh != item.height)
            {
                format!("{}×{} → {}×{}", item.width, item.height, ow, oh)
            } else {
                format!("{}×{}", item.width, item.height)
            }
        } else if let (Some(ow), Some(oh)) = (item.output_width, item.output_height) {
            format!("{}×{}", ow, oh)
        } else {
            String::new()
        };

        let color_flow = if item.original_color != ColorTypeCode::Unknown
            && item.output_color != ColorTypeCode::Unknown
        {
            let out_label = if item.output_color == ColorTypeCode::Indexed && item.palette_colors > 0
            {
                loc.fmt1("queue.color.indexed", &item.palette_colors.to_string())
            } else {
                engine::color_type_name(item.output_color).to_string()
            };
            format!("{} → {out_label}", engine::color_type_name(item.original_color))
        } else {
            String::new()
        };

        let decision_tag = item
            .output_format
            .map(|fmt| {
                engine::format_queue_decision_tag(
                    &loc,
                    fmt,
                    item.selected_quality,
                    item.selected_colors,
                    item.decision_flags,
                    item.achieved_ssim2,
                )
            })
            .unwrap_or_default();

        let size_line = if let Some(out_sz) = item.output_size {
            format!(
                "{} → {}",
                engine::format_bytes(item.original_size),
                engine::format_bytes(out_sz)
            )
        } else {
            engine::format_bytes(item.original_size)
        };

        let (savings_line, savings_color) = match item.output_size {
            Some(out_sz) => {
                let color = if out_sz < item.original_size {
                    t.success
                } else if out_sz > item.original_size {
                    t.warning
                } else {
                    t.text_muted
                };
                (engine::format_savings_percent(item.original_size, out_sz), color)
            }
            None => (String::new(), t.text_muted),
        };

        let (badge_text, badge_bg, badge_fg) = match item.state {
            QueueItemState::Pending => (
                loc.get("queue.status.pending").to_string(),
                t.badge_neutral_bg,
                t.text_secondary,
            ),
            QueueItemState::Running { stage, percent } => {
                let k = match stage {
                    1 => "queue.status.searching",
                    3 => "queue.status.optimizing",
                    _ => "queue.status.compressing",
                };
                (loc.fmt1(k, &percent.to_string()), t.accent_soft, t.accent)
            }
            QueueItemState::Done => (
                loc.get("queue.status.done").to_string(),
                t.success_bg,
                t.success,
            ),
            QueueItemState::KeptOriginal => (
                loc.get("queue.status.kept_orig").to_string(),
                t.warning_bg,
                t.warning,
            ),
            QueueItemState::Cancelled => (
                loc.get("queue.status.cancelled").to_string(),
                t.badge_neutral_bg,
                t.text_muted,
            ),
            QueueItemState::Error => (
                loc.get("queue.status.error").to_string(),
                t.danger_bg,
                t.danger,
            ),
        };

        let can_open = item.can_open_output();
        let file_name = item.file_name.clone();
        let dir_display = item.dir_display.clone();
        let format_badge = item.format_badge;
        let thumb = item.thumbnail.clone();
        let err_msg = item.error_message.clone();

        div()
            .id(("queue-row", item_id))
            .w_full()
            .px(px(8.0))
            .py(px(5.0))
            .rounded(px(6.0))
            .bg(if is_selected {
                t.card_selected_bg
            } else {
                gpui::transparent_black()
            })
            .border_1()
            .border_color(if is_selected {
                t.accent_border
            } else {
                gpui::transparent_black()
            })
            .hover(move |s| {
                if is_selected {
                    s
                } else {
                    s.bg(t.card_hover)
                }
            })
            .cursor(CursorStyle::PointingHand)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.select_item(item_id, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.selected_item_id = Some(item_id);
                    this.context_menu = Some(ContextMenuState {
                        item_id,
                        position: ev.position,
                    });
                    cx.notify();
                }),
            )
            .flex()
            .items_center()
            .gap(px(8.0))
            // Thumbnail
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(36.0))
                    .h(px(36.0))
                    .rounded(px(6.0))
                    .bg(t.badge_neutral_bg)
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when_some(thumb, |el, img_data| {
                        el.child(
                            img(img_data)
                                .w(px(36.0))
                                .h(px(36.0))
                                .object_fit(gpui::ObjectFit::Cover),
                        )
                    })
                    .when(item.thumbnail.is_none(), |el| {
                        el.child(
                            div()
                                .text_size(px(9.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(t.text_muted)
                                .child(format_badge),
                        )
                    }),
            )
            // Name + meta
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.5))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .truncate()
                            .child(file_name),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .min_w_0()
                            .when(!dims_text.is_empty(), |el| {
                                el.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child(dims_text),
                                )
                            })
                            .when(!color_flow.is_empty(), |el| {
                                el.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .child(color_flow),
                                )
                            })
                            .when(!decision_tag.is_empty(), |el| {
                                el.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(px(11.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.accent)
                                        .child(decision_tag),
                                )
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .truncate()
                                    .child(dir_display),
                            ),
                    )
                    .when_some(err_msg, |el, msg| {
                        el.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.danger)
                                .truncate()
                                .child(msg),
                        )
                    }),
            )
            // Size & Savings
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(1.0))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_secondary)
                            .child(size_line),
                    )
                    .when(!savings_line.is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(savings_color)
                                .child(savings_line),
                        )
                    }),
            )
            // Status Pill
            .child(
                div()
                    .flex_shrink_0()
                    .min_w(px(74.0))
                    .px(px(7.0))
                    .py(px(3.0))
                    .rounded(px(10.0))
                    .bg(badge_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(badge_fg)
                            .child(badge_text),
                    ),
            )
            // Open & Remove buttons
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .id(("btn-open-item", item_id))
                            .px(px(7.0))
                            .py(px(3.0))
                            .rounded(px(5.0))
                            .bg(t.bar_bg)
                            .border_1()
                            .border_color(t.border)
                            .text_size(px(11.0))
                            .text_color(if can_open { t.text_primary } else { t.text_muted })
                            .when(can_open, |el| {
                                el.cursor(CursorStyle::PointingHand)
                                    .hover(move |s| s.border_color(t.accent))
                                    .on_click(cx.listener(move |this, _, _, _| {
                                        this.open_item_output(item_id);
                                    }))
                            })
                            .when(!can_open, |el| el.opacity(0.45))
                            .child(loc.get("queue.open_item").to_string()),
                    )
                    .child(
                        div()
                            .id(("btn-rm-item", item_id))
                            .px(px(6.0))
                            .py(px(3.0))
                            .rounded(px(5.0))
                            .bg(t.bar_bg)
                            .border_1()
                            .border_color(t.border)
                            .text_size(px(11.0))
                            .text_color(t.text_secondary)
                            .cursor(CursorStyle::PointingHand)
                            .hover(move |s| s.bg(t.danger_bg).text_color(t.danger))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_item(item_id, cx);
                            }))
                            .child("×"),
                    ),
            )
            .into_any_element()
    }

    fn render_preview_pane(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let loc = self.loc();
        let p = &self.preview;

        let before_label: SharedString = if p.original_size > 0 {
            loc.fmt1("preview.before_with_size", &engine::format_bytes(p.original_size))
                .into()
        } else {
            loc.get("preview.before_default").to_string().into()
        };

        let after_label: SharedString = if p.error_text.is_some() {
            loc.get("preview.after_error").to_string().into()
        } else if p.status == Some(StatusCode::FallbackOriginal) {
            loc.fmt1("preview.after_kept_orig", &engine::format_bytes(p.original_size))
                .into()
        } else if let Some(out_sz) = p.output_size {
            let fmt = engine::format_short_name(p.after_format);
            let sz = engine::format_bytes(out_sz);
            let pct = engine::format_savings_percent(p.original_size, out_sz);
            if p.after_format == ImageFormat::Png && p.palette_colors > 0 {
                let colors_txt =
                    loc.fmt1("decision.queue_png_colors", &p.palette_colors.to_string());
                format!("{fmt} {colors_txt} ({sz} / {pct})").into()
            } else {
                format!("{fmt} ({sz} / {pct})").into()
            }
        } else {
            loc.get("preview.after_default").to_string().into()
        };

        let computing_text = if p.computing {
            let key = if self.settings.smart_enabled {
                "preview.searching"
            } else {
                "preview.computing"
            };
            Some(SharedString::from(loc.get(key).to_string()))
        } else {
            None
        };

        let status_text = if let Some(err) = p.error_text.as_ref() {
            loc.fmt1("preview.failed", err)
        } else if p.status == Some(StatusCode::FallbackOriginal) {
            loc.fmt1(
                "preview.status_kept_orig",
                &engine::format_bytes(p.original_size),
            )
        } else if let Some(out_sz) = p.output_size {
            loc.fmt3(
                "preview.status_estimate",
                &engine::format_bytes(p.original_size),
                &engine::format_bytes(out_sz),
                &engine::format_savings_percent(p.original_size, out_sz),
            )
        } else {
            loc.get("preview.select_prompt").to_string()
        };

        let quality_badge = p
            .achieved_ssim2
            .map(|s| engine::format_perceptual_quality_label(&loc, s))
            .unwrap_or_default();

        let detail_text = if p.output_size.is_some() {
            let fmt_str = engine::format_short_name(p.after_format);
            let color_desc = if p.output_color == ColorTypeCode::Indexed && p.palette_colors > 0 {
                loc.fmt2(
                    "preview.color_indexed_short",
                    fmt_str,
                    &p.palette_colors.to_string(),
                )
            } else {
                format!("{fmt_str} / {}", engine::color_type_name(p.output_color))
            };
            loc.fmt2("preview.status_detail", &color_desc, &p.elapsed_ms.to_string())
        } else {
            String::new()
        };

        let decision_text = if p.output_size.is_some() {
            engine::format_decision_summary(
                &loc,
                p.after_format,
                p.selected_quality,
                p.selected_colors,
                p.palette_colors,
                p.decision_flags,
            )
        } else {
            String::new()
        };

        let diff_text = if CompareViewMode::from_index(self.settings.preview_view_mode_index)
            == CompareViewMode::Diff
            && let Some(dm) = p.diff_metrics
        {
            loc.fmt2(
                "preview.diff_metrics",
                &format!("{:.1}", dm.changed_pixel_percent),
                &dm.max_channel_delta.to_string(),
            )
        } else {
            String::new()
        };

        let is_fit = self.compare.is_fit;
        let z = self.compare.zoom_factor;
        let z100 = !is_fit && (z - 1.0).abs() < 0.02;
        let z200 = !is_fit && (z - 2.0).abs() < 0.02;
        let z400 = !is_fit && (z - 4.0).abs() < 0.02;
        let custom_zoom = (!is_fit && !z100 && !z200 && !z400)
            .then(|| format!("{}%", (z * 100.0).round() as i32));

        let paint_input = ComparePaintInput {
            before: p.before_img.clone(),
            after: p.after_img.clone(),
            diff: p.diff_img.clone(),
            img_size: p.img_size,
            view_mode: CompareViewMode::from_index(self.settings.preview_view_mode_index),
            backdrop: BackdropMode::from_index(self.settings.preview_backdrop_index),
            split_ratio: self.compare.split_ratio,
            zoom_factor: self.compare.zoom_factor,
            is_fit: self.compare.is_fit,
            pan_x: self.compare.pan_x,
            pan_y: self.compare.pan_y,
            hold_original: self.hold_original,
            is_dragging_divider: self.compare.drag_kind == CompareDragKind::Divider,
            accent: t.accent,
            before_label,
            after_label,
            diff_banner: loc.get("preview.diff_banner").to_string().into(),
            original_overlay: loc.get("preview.original_overlay").to_string().into(),
            empty_message: loc.get("preview.empty_canvas").to_string().into(),
            computing_text,
        };

        let hold_tip: SharedString = loc.get("preview.hold_original_tooltip").to_string().into();
        let copy_tip: SharedString = loc.get("preview.copy_tooltip").to_string().into();
        let recomp_tip: SharedString = loc.get("preview.recompress_one_tooltip").to_string().into();
        let can_recomp_selected = self.selected_item_id.is_some() && !self.is_running;
        let selected_id_for_recomp = self.selected_item_id;
        let preview_savings_badge = p.output_size.map(|out_sz| {
            let text = engine::format_savings_percent(p.original_size, out_sz);
            let saved = out_sz < p.original_size;
            (text, saved)
        });
        let target_unreachable_msg =
            if (p.decision_flags & DECISION_TARGET_SIZE_UNREACHABLE) != 0
                && let (Some(kb), Some(out_sz)) = (p.target_size_kb, p.output_size)
            {
                Some(loc.fmt2(
                    "preview.target_unreachable_banner",
                    &kb.to_string(),
                    &engine::format_bytes(out_sz),
                ))
            } else {
                None
            };
        let resized_dims_text = if p.out_img_size.0 > 0
            && p.out_img_size.1 > 0
            && p.img_size.0 > 0
            && p.out_img_size != p.img_size
        {
            Some(format!(
                "{}×{} → {}×{}",
                p.img_size.0, p.img_size.1, p.out_img_size.0, p.out_img_size.1
            ))
        } else {
            None
        };

        div()
            .flex_1()
            .min_h(px(228.0))
            .w_full()
            .rounded(px(8.0))
            .bg(t.card_bg)
            .border_1()
            .border_color(t.border)
            .overflow_hidden()
            .flex()
            .flex_col()
            // Preview Header Bar
            .child(
                div()
                    .w_full()
                    .px(px(6.0))
                    .py(px(4.0))
                    .bg(t.bar_bg)
                    .border_b_1()
                    .border_color(t.border)
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap(px(4.0))
                    .child(self.render_dropdown_trigger(
                        "dd-preview-mode",
                        DropdownKind::PreviewMode,
                        self.preview_mode_label(self.settings.preview_view_mode_index),
                        Some(86.0),
                        cx,
                    ))
                    .child(self.render_dropdown_trigger(
                        "dd-preview-backdrop",
                        DropdownKind::PreviewBackdrop,
                        self.preview_backdrop_label(self.settings.preview_backdrop_index),
                        Some(92.0),
                        cx,
                    ))
                    .child(compact_preview_btn(
                        "btn-hold-original",
                        loc.get("preview.hold_original"),
                        Some(hold_tip),
                        self.hold_original,
                        t,
                        cx.listener(|this, _, _, cx| {
                            this.hold_original = !this.hold_original;
                            cx.notify();
                        }),
                    ))
                    .child(compact_preview_btn(
                        "btn-copy-preview",
                        loc.get("preview.copy"),
                        Some(copy_tip),
                        false,
                        t,
                        cx.listener(|this, _, _, cx| this.copy_compressed_image(cx)),
                    ))
                    .when(can_recomp_selected, |el| {
                        el.child(compact_preview_btn(
                            "btn-recompress-selected",
                            loc.get("preview.recompress_one"),
                            Some(recomp_tip),
                            true,
                            t,
                            cx.listener(move |this, _, _, cx| {
                                if let Some(id) = selected_id_for_recomp {
                                    this.request_start_compression(false, Some(id), cx);
                                }
                            }),
                        ))
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .p(px(2.0))
                            .rounded(px(6.0))
                            .bg(t.card_bg)
                            .border_1()
                            .border_color(t.border)
                            .child(zoom_btn(
                                "z-fit",
                                loc.get("preview.zoom_fit"),
                                is_fit,
                                t,
                                cx.listener(|this, _, _, cx| {
                                    this.compare.reset_fit();
                                    cx.notify();
                                }),
                            ))
                            .child(zoom_btn(
                                "z-100",
                                "100%",
                                z100,
                                t,
                                cx.listener(|this, _, _, cx| {
                                    this.compare.set_zoom(1.0);
                                    cx.notify();
                                }),
                            ))
                            .child(zoom_btn(
                                "z-200",
                                "200%",
                                z200,
                                t,
                                cx.listener(|this, _, _, cx| {
                                    this.compare.set_zoom(2.0);
                                    cx.notify();
                                }),
                            ))
                            .child(zoom_btn(
                                "z-400",
                                "400%",
                                z400,
                                t,
                                cx.listener(|this, _, _, cx| {
                                    this.compare.set_zoom(4.0);
                                    cx.notify();
                                }),
                            )),
                    )
                    .when_some(custom_zoom, |el, label| {
                        el.child(
                            div()
                                .px(px(6.0))
                                .py(px(3.0))
                                .rounded(px(5.0))
                                .bg(t.accent_soft)
                                .border_1()
                                .border_color(t.accent_border)
                                .text_size(px(11.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(label),
                        )
                    }),
            )
            // Interactive Canvas
            .child(render_compare_canvas(
                paint_input,
                Rc::clone(&self.compare.last_bounds),
                Self::on_compare_mouse_down,
                Self::on_compare_wheel,
                cx,
            ))
            // Target Size Unreachable Warning Banner
            .when_some(target_unreachable_msg, |el, msg| {
                el.child(
                    div()
                        .w_full()
                        .px(px(8.0))
                        .py(px(4.0))
                        .bg(t.warning_bg)
                        .border_t_1()
                        .border_color(t.warning_border)
                        .text_size(px(11.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(t.warning)
                        .truncate()
                        .child(msg),
                )
            })
            // WebP Suggestion Chip
            .when_some(p.suggestion_webp_saving.as_ref(), |el, (extra_bytes, pct)| {
                let msg = loc.fmt2("preview.suggest_webp", &engine::format_bytes(*extra_bytes), pct);
                el.child(
                    div()
                        .w_full()
                        .px(px(8.0))
                        .py(px(4.0))
                        .bg(t.accent_soft)
                        .border_t_1()
                        .border_color(t.accent_border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(11.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .truncate()
                                .child(msg),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .flex_shrink_0()
                                .child(toolbar_btn(
                                    "btn-try-webp",
                                    loc.get("preview.try_webp"),
                                    None,
                                    false,
                                    t,
                                    cx.listener(|this, _, _, cx| {
                                        this.settings.output_format_index = 3;
                                        this.preview.suggestion_webp_saving = None;
                                        this.mark_custom_and_refresh(cx);
                                    }),
                                ))
                                .child(toolbar_btn(
                                    "btn-dismiss-webp",
                                    "×",
                                    None,
                                    false,
                                    t,
                                    cx.listener(|this, _, _, cx| {
                                        this.preview.suggestion_webp_saving = None;
                                        cx.notify();
                                    }),
                                )),
                        ),
                )
            })
            // Preview Status Footer
            .child(
                div()
                    .w_full()
                    .px(px(8.0))
                    .py(px(5.0))
                    .bg(t.bar_bg)
                    .border_t_1()
                    .border_color(t.border)
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(11.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(t.text_primary)
                                    .truncate()
                                    .child(status_text),
                            )
                            .when_some(preview_savings_badge, |el, (badge, saved)| {
                                el.child(
                                    div()
                                        .flex_shrink_0()
                                        .px(px(7.0))
                                        .py(px(2.0))
                                        .rounded(px(9.0))
                                        .bg(if saved { t.success_bg } else { t.warning_bg })
                                        .border_1()
                                        .border_color(if saved {
                                            t.success_border
                                        } else {
                                            t.warning_border
                                        })
                                        .text_size(px(10.5))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(if saved { t.success } else { t.warning })
                                        .child(badge),
                                )
                            })
                            .when(!quality_badge.is_empty(), |el| {
                                el.child(
                                    div()
                                        .flex_shrink_0()
                                        .px(px(7.0))
                                        .py(px(2.0))
                                        .rounded(px(9.0))
                                        .bg(t.success_bg)
                                        .border_1()
                                        .border_color(t.success_border)
                                        .text_size(px(10.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.success)
                                        .child(quality_badge),
                                )
                            }),
                    )
                    .when(
                        !detail_text.is_empty() || !decision_text.is_empty() || !diff_text.is_empty(),
                        |el| {
                            el.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .flex_wrap()
                                    .gap(px(10.0))
                                    .when(!detail_text.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(t.text_muted)
                                                .child(detail_text),
                                        )
                                    })
                                    .when_some(resized_dims_text, |el, dims| {
                                        el.child(
                                            div()
                                                .text_size(px(10.5))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(t.text_secondary)
                                                .child(dims),
                                        )
                                    })
                                    .when(!decision_text.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .text_size(px(10.5))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(t.accent)
                                                .child(decision_text),
                                        )
                                    })
                                    .when(!diff_text.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .text_size(px(10.5))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(t.text_secondary)
                                                .child(diff_text),
                                        )
                                    }),
                            )
                        },
                    ),
            )
    }

    fn render_bottom_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let loc = self.loc();
        let can_start = !self.is_running && !self.items.is_empty();
        let start_tip: SharedString = loc
            .get("bottom.start_compression_tooltip")
            .to_string()
            .into();

        div()
            .w_full()
            .px(px(12.0))
            .py(px(8.0))
            .bg(t.bar_bg)
            .border_t_1()
            .border_color(t.border)
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(11.5))
                                    .text_color(t.text_secondary)
                                    .truncate()
                                    .child(self.status_message.clone()),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(11.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child(self.total_summary_text()),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(4.0))
                            .rounded(px(2.0))
                            .bg(t.border)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative((self.overall_progress / 100.0).clamp(0.0, 1.0)))
                                    .bg(t.accent),
                            ),
                    ),
            )
            .when(self.is_running, |el| {
                el.child(
                    div()
                        .id("btn-cancel-batch")
                        .flex_shrink_0()
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .bg(t.danger_bg)
                        .border_1()
                        .border_color(t.danger)
                        .text_size(px(12.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(t.danger)
                        .cursor(CursorStyle::PointingHand)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.batch_cancel.store(true, Ordering::Relaxed);
                            this.status_message = this.loc().get("status.cancelling").to_string();
                            cx.notify();
                        }))
                        .child(loc.get("bottom.cancel").to_string()),
                )
            })
            .child(
                div()
                    .id("btn-start-compression")
                    .flex_shrink_0()
                    .px(px(16.0))
                    .py(px(7.0))
                    .rounded(px(6.0))
                    .bg(if can_start { t.accent } else { t.border })
                    .text_size(px(12.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(if can_start { t.accent_text } else { t.text_muted })
                    .tooltip(move |_, cx| SimpleTooltip::build(start_tip.clone(), t, cx))
                    .when(can_start, |el| {
                        el.cursor(CursorStyle::PointingHand)
                            .hover(move |s| s.bg(t.accent_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.request_start_compression(false, None, cx);
                            }))
                    })
                    .child(loc.get("bottom.start_compression").to_string()),
            )
    }

    pub fn render_dropdown_trigger(
        &self,
        id: &'static str,
        kind: DropdownKind,
        label: String,
        min_w_px: Option<f32>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme;
        let is_open = self.active_dropdown == Some(kind);
        div()
            .id(id)
            .when_some(min_w_px, |el, w| el.min_w(px(w)))
            .when(min_w_px.is_none(), |el| el.w_full())
            .px(px(7.0))
            .py(px(4.0))
            .rounded(px(6.0))
            .bg(t.input_bg)
            .border_1()
            .border_color(if is_open { t.accent } else { t.border_subtle })
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            .cursor(CursorStyle::PointingHand)
            .hover(move |s| s.border_color(t.accent))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.context_menu = None;
                this.active_dropdown = if this.active_dropdown == Some(kind) {
                    None
                } else {
                    Some(kind)
                };
                cx.notify();
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(11.5))
                    .text_color(t.text_primary)
                    .truncate()
                    .child(label),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(10.0))
                    .text_color(t.text_muted)
                    .child("▾"),
            )
    }
}

impl Render for OripixView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let font_family = self.settings.language.font_family();
        let vp = window.viewport_size();

        div()
            .id("oripix-root")
            .key_context("OripixRoot")
            .track_focus(&self.focus_handle(cx))
            .relative()
            .w_full()
            .h_full()
            .bg(t.bg)
            .text_color(t.text_primary)
            .font_family(font_family)
            .flex()
            .flex_col()
            .overflow_hidden()
            .on_action(cx.listener(Self::on_action_open_files))
            .on_action(cx.listener(Self::on_action_toggle_palette))
            .on_action(cx.listener(Self::on_action_paste))
            .on_action(cx.listener(Self::on_action_copy))
            .on_action(cx.listener(Self::on_action_toggle_preview))
            .on_action(cx.listener(Self::on_action_start))
            .on_action(cx.listener(Self::on_action_cancel_or_close))
            .on_key_down(cx.listener(Self::on_root_key_down))
            .on_mouse_move(cx.listener(Self::on_root_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_root_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_root_mouse_up))
            .on_drag_move::<ExternalPaths>(cx.listener(|this, _, _, cx| {
                if !this.is_drag_over {
                    this.is_drag_over = true;
                    cx.notify();
                }
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.is_drag_over = false;
                let list: Vec<PathBuf> = paths.paths().to_vec();
                if !list.is_empty() {
                    this.add_paths(list, cx);
                }
                cx.notify();
            }))
            // Main layout: Toolbar / Inline Toast / Workspace / Bottom bar
            .child(self.render_toolbar(cx))
            .children(self.render_toast_banner(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .overflow_hidden()
                    .child(self.render_queue_and_preview(cx))
                    .child(self.render_right_panel(vp, cx)),
            )
            .child(self.render_bottom_bar(cx))
            // Top-level .occlude() Overlays
            .children(self.render_settings_modal(cx))
            .children({
                #[cfg(not(feature = "offline"))]
                {
                    self.render_update_modal(cx)
                }
                #[cfg(feature = "offline")]
                {
                    Option::<gpui::Stateful<gpui::Div>>::None
                }
            })
            .children(self.render_confirm_modal(cx))
            .children(self.render_dropdown_overlay(cx))
            .children(self.render_context_menu_overlay(vp, cx))
            .children(self.render_command_palette_overlay(cx))
            .when(self.is_dialog_open, |el| {
                // Occlude main UI while native #32770 dialog is open
                el.child(
                    div()
                        .id("native-dialog-shield")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(rgba(0x00000018))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                )
            })
    }
}

pub(crate) fn toolbar_btn(
    id: &'static str,
    label: &str,
    tooltip: Option<SharedString>,
    active: bool,
    t: Theme,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let label_str = label.to_string();
    div()
        .id(id)
        .flex_shrink_0()
        .px(px(9.0))
        .py(px(5.0))
        .rounded(px(6.0))
        .bg(if active { t.accent } else { t.card_bg })
        .border_1()
        .border_color(if active { t.accent } else { t.border })
        .text_size(px(12.0))
        .font_weight(if active {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::NORMAL
        })
        .text_color(if active { t.accent_text } else { t.text_primary })
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| {
            if active {
                s.bg(t.accent_hover)
            } else {
                s.bg(t.card_hover).border_color(t.accent)
            }
        })
        .when_some(tooltip, |el, tip| {
            el.tooltip(move |_, cx| SimpleTooltip::build(tip.clone(), t, cx))
        })
        .on_click(on_click)
        .child(label_str)
}

fn compact_preview_btn(
    id: &'static str,
    label: &str,
    tooltip: Option<SharedString>,
    active: bool,
    t: Theme,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let label_str = label.to_string();
    div()
        .id(id)
        .flex_shrink_0()
        .px(px(7.0))
        .py(px(3.5))
        .rounded(px(5.0))
        .bg(if active { t.accent } else { t.card_bg })
        .border_1()
        .border_color(if active { t.accent } else { t.border })
        .text_size(px(11.0))
        .font_weight(if active {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::NORMAL
        })
        .text_color(if active { t.accent_text } else { t.text_primary })
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| {
            if active {
                s.bg(t.accent_hover)
            } else {
                s.bg(t.card_hover).border_color(t.accent)
            }
        })
        .when_some(tooltip, |el, tip| {
            el.tooltip(move |_, cx| SimpleTooltip::build(tip.clone(), t, cx))
        })
        .on_click(on_click)
        .child(label_str)
}

fn shortcut_hint(keys: &str, label: &str, t: Theme) -> impl IntoElement {
    let text = label.to_string();
    div()
        .flex()
        .items_center()
        .gap(px(5.0))
        .child(keycap(keys, t))
        .child(
            div()
                .text_size(px(11.0))
                .text_color(t.text_muted)
                .child(text),
        )
}

fn zoom_btn(
    id: &'static str,
    label: &str,
    active: bool,
    t: Theme,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let text = label.to_string();
    div()
        .id(id)
        .flex_shrink_0()
        .px(px(6.0))
        .py(px(3.0))
        .rounded(px(4.0))
        .bg(if active {
            t.accent_soft
        } else {
            gpui::transparent_black()
        })
        .border_1()
        .border_color(if active {
            t.accent
        } else {
            gpui::transparent_black()
        })
        .text_size(px(11.0))
        .font_weight(if active {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::NORMAL
        })
        .text_color(t.text_primary)
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| s.bg(t.card_hover))
        .on_click(on_click)
        .child(text)
}
