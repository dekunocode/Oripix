use gpui::{Context, CursorStyle, MouseButton, div, prelude::*, px};

use crate::engine;
use crate::i18n::AppLanguage;
use crate::presets::PresetKind;
use crate::settings::save_settings;
use crate::ui::app_view::{ConfirmAction, DropdownKind, OripixView, UpdateUiState, toolbar_btn};
use crate::ui::settings_panel::checkbox_row;
use crate::ui::theme::{Theme, ThemeMode};
use crate::updater::{self, CURRENT_VERSION};

impl OripixView {
    /// Settings modal (Language 6-lang + Auto, Theme Dark/Light, Parallelism, Updates, Engine ABI).
    pub fn render_settings_modal(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if !self.settings_modal_open {
            return None;
        }
        let t = self.theme;
        let loc = self.loc();
        let lang_label = self.settings.language.native_label(&loc);
        let par_opts = self.parallelism_options();
        let par_label = par_opts
            .iter()
            .find(|(d, _)| *d == self.settings.parallelism_degree)
            .or_else(|| par_opts.first())
            .map(|(_, l)| l.clone())
            .unwrap_or_default();
        let abi_badge = loc.fmt1("toolbar.engine_badge", &engine::abi_version().to_string());

        let update_status_line: Option<String> = match &self.update_state {
            UpdateUiState::Checking => Some(loc.get("update.checking").to_string()),
            UpdateUiState::UpToDate => Some(loc.fmt1("update.up_to_date", CURRENT_VERSION)),
            UpdateUiState::Available(info) => {
                Some(loc.fmt1("update.available_status", &info.version))
            }
            UpdateUiState::Error(e) => Some(e.clone()),
            _ => None,
        };

        Some(
            div()
                .id("settings-modal-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .bg(t.overlay_bg)
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.settings_modal_open = false;
                    this.active_dropdown = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("settings-modal-card")
                        .w(px(360.0))
                        .p(px(14.0))
                        .rounded(px(10.0))
                        .bg(t.card_bg)
                        .border_1()
                        .border_color(t.border_subtle)
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        // Header
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(14.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(loc.get("toolbar.settings_title").to_string()),
                                )
                                .child(toolbar_btn(
                                    "btn-close-settings",
                                    "×",
                                    None,
                                    false,
                                    t,
                                    cx.listener(|this, _, _, cx| {
                                        this.settings_modal_open = false;
                                        this.active_dropdown = None;
                                        cx.notify();
                                    }),
                                )),
                        )
                        // Language
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(t.text_secondary)
                                        .child(loc.get("toolbar.language").to_string()),
                                )
                                .child(self.render_dropdown_trigger(
                                    "dd-language",
                                    DropdownKind::Language,
                                    lang_label,
                                    None,
                                    cx,
                                )),
                        )
                        // Theme Dark / Light
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(t.text_secondary)
                                        .child(loc.resolved.theme_section_label()),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .p(px(3.0))
                                        .rounded(px(7.0))
                                        .bg(t.bar_bg)
                                        .flex()
                                        .gap(px(4.0))
                                        .child(theme_pill(
                                            "btn-theme-light",
                                            &format!("☀ {}", loc.resolved.theme_label(false)),
                                            !t.is_dark,
                                            t,
                                            cx.listener(|this, _, _, cx| {
                                                this.set_theme_mode(ThemeMode::Light, cx);
                                            }),
                                        ))
                                        .child(theme_pill(
                                            "btn-theme-dark",
                                            &format!("🌙 {}", loc.resolved.theme_label(true)),
                                            t.is_dark,
                                            t,
                                            cx.listener(|this, _, _, cx| {
                                                this.set_theme_mode(ThemeMode::Dark, cx);
                                            }),
                                        )),
                                ),
                        )
                        // Parallelism
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(t.text_secondary)
                                        .child(loc.get("toolbar.parallelism").to_string()),
                                )
                                .child(self.render_dropdown_trigger(
                                    "dd-parallelism",
                                    DropdownKind::Parallelism,
                                    par_label,
                                    None,
                                    cx,
                                )),
                        )
                        .child(div().w_full().h(px(1.0)).bg(t.border))
                        // Explorer SendTo Integration
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(t.text_primary)
                                                .child(loc.get("sendto.section_title").to_string()),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .px(px(7.0))
                                                .py(px(2.0))
                                                .rounded(px(9.0))
                                                .bg(if self.sendto_registered {
                                                    t.success_bg
                                                } else {
                                                    t.badge_neutral_bg
                                                })
                                                .text_size(px(10.5))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(if self.sendto_registered {
                                                    t.success
                                                } else {
                                                    t.text_muted
                                                })
                                                .child(
                                                    if self.sendto_registered {
                                                        loc.get("sendto.status_registered")
                                                    } else {
                                                        loc.get("sendto.status_not_registered")
                                                    }
                                                    .to_string(),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("btn-settings-sendto")
                                        .w_full()
                                        .py(px(6.0))
                                        .rounded(px(6.0))
                                        .bg(if self.sendto_registered {
                                            t.bar_bg
                                        } else {
                                            t.accent_soft
                                        })
                                        .border_1()
                                        .border_color(if self.sendto_registered {
                                            t.border
                                        } else {
                                            t.accent_border
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(12.0))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(t.text_primary)
                                        .cursor(CursorStyle::PointingHand)
                                        .hover(move |s| s.bg(t.card_hover).border_color(t.accent))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_sendto(cx);
                                        }))
                                        .child(
                                            if self.sendto_registered {
                                                loc.get("sendto.btn_unregister")
                                            } else {
                                                loc.get("sendto.btn_register")
                                            }
                                            .to_string(),
                                        ),
                                )
                                .when_some(self.toast.as_ref(), |el, toast| {
                                    el.child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(if toast.is_error {
                                                t.danger
                                            } else {
                                                t.success
                                            })
                                            .child(toast.message.clone()),
                                    )
                                }),
                        )
                        .child(div().w_full().h(px(1.0)).bg(t.border))
                        // Updates section
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(7.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(loc.get("update.section_title").to_string()),
                                )
                                .child(checkbox_row(
                                    "chk-settings-auto-update",
                                    loc.get("update.auto_check_checkbox"),
                                    self.settings.auto_check_updates,
                                    t,
                                    cx.listener(|this, _, _, cx| {
                                        this.settings.auto_check_updates =
                                            !this.settings.auto_check_updates;
                                        save_settings(&this.settings);
                                        cx.notify();
                                    }),
                                ))
                                .child(
                                    div()
                                        .id("btn-settings-check-update")
                                        .w_full()
                                        .py(px(6.0))
                                        .rounded(px(6.0))
                                        .bg(t.bar_bg)
                                        .border_1()
                                        .border_color(t.border)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(12.0))
                                        .text_color(t.text_primary)
                                        .cursor(CursorStyle::PointingHand)
                                        .hover(move |s| s.bg(t.card_hover).border_color(t.accent))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.open_update_modal(true, cx);
                                        }))
                                        .child(loc.get("update.check_now_button").to_string()),
                                )
                                .when_some(update_status_line, |el, s| {
                                    el.child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(t.text_secondary)
                                            .child(s),
                                    )
                                }),
                        )
                        .child(div().w_full().h(px(1.0)).bg(t.border))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(format!("Oripix v{CURRENT_VERSION} · {abi_badge}")),
                        ),
                ),
        )
    }

    /// Update modal with `.occlude()`, SHA-256 verification info, release notes, progress bar, and busy guard.
    pub fn render_update_modal(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if !self.update_modal_open {
            return None;
        }
        let t = self.theme;
        let loc = self.loc();
        let in_progress = self.is_update_in_progress();
        let is_busy_compressing = self.is_running;
        let state = self.update_state.clone();

        let modal_title = if matches!(
            state,
            UpdateUiState::Available(_)
                | UpdateUiState::Downloading { .. }
                | UpdateUiState::Verifying
                | UpdateUiState::Replacing
                | UpdateUiState::Launching
        ) {
            loc.get("update.dialog_title").to_string()
        } else {
            loc.get("update.section_title").to_string()
        };

        let body = match state {
            UpdateUiState::Checking => div()
                .py(px(12.0))
                .text_size(px(12.5))
                .text_color(t.text_secondary)
                .child(loc.get("update.checking").to_string()),
            UpdateUiState::UpToDate | UpdateUiState::Idle => div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .p(px(10.0))
                        .rounded(px(7.0))
                        .bg(t.success_bg)
                        .border_1()
                        .border_color(t.success_border)
                        .text_size(px(12.5))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(t.text_primary)
                        .child(loc.fmt1("update.up_to_date", CURRENT_VERSION)),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.0))
                        .child(toolbar_btn(
                            "btn-upd-recheck",
                            loc.get("update.check_now_button"),
                            None,
                            false,
                            t,
                            cx.listener(|this, _, _, cx| this.start_update_check(true, cx)),
                        ))
                        .child(toolbar_btn(
                            "btn-upd-site-idle",
                            loc.get("update.dialog_btn_official"),
                            None,
                            false,
                            t,
                            cx.listener(|_, _, _, _| {
                                let _ = updater::open_fallback_url();
                            }),
                        ))
                        .child(toolbar_btn(
                            "btn-upd-close-idle",
                            loc.get("update.dialog_btn_later"),
                            None,
                            false,
                            t,
                            cx.listener(|this, _, _, cx| this.close_update_modal(cx)),
                        )),
                ),
            UpdateUiState::Available(info) => {
                let can_self = info.can_self_update() && !is_busy_compressing;
                let ver_line = loc.fmt2("update.dialog_version_line", CURRENT_VERSION, &info.version);
                let size_str = info
                    .asset_size
                    .map(|b| format!(" ({})", engine::format_bytes(b)))
                    .unwrap_or_default();
                let notes = summarize_release_notes(&info.release_notes);

                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .p(px(10.0))
                            .rounded(px(7.0))
                            .bg(t.accent_soft)
                            .border_1()
                            .border_color(t.accent_border)
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child(format!("{ver_line}{size_str}")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .line_height(px(15.5))
                                    .text_color(t.text_secondary)
                                    .child(loc.get("update.dialog_description").to_string()),
                            ),
                    )
                    .when_some(notes, |el, text| {
                        el.child(
                            div()
                                .p(px(8.0))
                                .rounded(px(6.0))
                                .bg(t.bar_bg)
                                .border_1()
                                .border_color(t.border)
                                .text_size(px(11.0))
                                .line_height(px(15.5))
                                .text_color(t.text_secondary)
                                .child(text),
                        )
                    })
                    .when(is_busy_compressing, |el| {
                        el.child(
                            div()
                                .p(px(8.0))
                                .rounded(px(6.0))
                                .bg(t.warning_bg)
                                .border_1()
                                .border_color(t.warning_border)
                                .text_size(px(11.0))
                                .text_color(t.warning)
                                .child(loc.get("update.dialog_busy_guard").to_string()),
                        )
                    })
                    .when(!info.can_self_update(), |el| {
                        el.child(
                            div()
                                .p(px(8.0))
                                .rounded(px(6.0))
                                .bg(t.warning_bg)
                                .border_1()
                                .border_color(t.warning_border)
                                .text_size(px(11.0))
                                .text_color(t.warning)
                                .child(loc.get("update.err_checksum_missing").to_string()),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .flex_wrap()
                            .gap(px(8.0))
                            .child(toolbar_btn(
                                "btn-upd-later",
                                loc.get("update.dialog_btn_later"),
                                None,
                                false,
                                t,
                                cx.listener(|this, _, _, cx| this.close_update_modal(cx)),
                            ))
                            .child(toolbar_btn(
                                "btn-upd-official",
                                loc.get("update.dialog_btn_official"),
                                None,
                                false,
                                t,
                                cx.listener(|_, _, _, _| {
                                    let _ = updater::open_fallback_url();
                                }),
                            ))
                            .child(
                                div()
                                    .id("btn-upd-install")
                                    .px(px(12.0))
                                    .py(px(6.0))
                                    .rounded(px(6.0))
                                    .bg(if can_self { t.accent } else { t.border })
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(if can_self { t.accent_text } else { t.text_muted })
                                    .when(can_self, |el| {
                                        el.cursor(CursorStyle::PointingHand)
                                            .hover(move |s| s.bg(t.accent_hover))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.start_self_update(window, cx);
                                            }))
                                    })
                                    .child(loc.get("update.dialog_btn_update").to_string()),
                            ),
                    )
            }
            UpdateUiState::Downloading { downloaded, total } => {
                let ratio = total
                    .filter(|&tot| tot > 0)
                    .map(|tot| (downloaded as f32 / tot as f32).clamp(0.0, 1.0));
                let stage_text = if let Some(r) = ratio {
                    loc.fmt1("update.stage_downloading", &format!("{:.0}", r * 100.0))
                } else {
                    loc.fmt1("update.stage_downloading_bytes", &engine::format_bytes(downloaded))
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(t.text_primary)
                            .child(stage_text),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(6.0))
                            .rounded(px(3.0))
                            .bg(t.border)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative(ratio.unwrap_or(0.35)))
                                    .bg(t.accent),
                            ),
                    )
            }
            UpdateUiState::Verifying => div()
                .py(px(10.0))
                .text_size(px(12.5))
                .text_color(t.text_primary)
                .child(loc.get("update.stage_verifying").to_string()),
            UpdateUiState::Replacing => div()
                .py(px(10.0))
                .text_size(px(12.5))
                .text_color(t.text_primary)
                .child(loc.get("update.stage_replacing").to_string()),
            UpdateUiState::Launching => div()
                .py(px(10.0))
                .text_size(px(12.5))
                .text_color(t.text_primary)
                .child(loc.get("update.stage_launching").to_string()),
            UpdateUiState::Error(err) => div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .p(px(10.0))
                        .rounded(px(7.0))
                        .bg(t.danger_bg)
                        .border_1()
                        .border_color(t.danger)
                        .text_size(px(11.5))
                        .line_height(px(16.0))
                        .text_color(t.danger)
                        .child(err),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.0))
                        .child(toolbar_btn(
                            "btn-upd-retry",
                            loc.get("update.check_now_button"),
                            None,
                            false,
                            t,
                            cx.listener(|this, _, _, cx| this.start_update_check(true, cx)),
                        ))
                        .child(toolbar_btn(
                            "btn-upd-official-err",
                            loc.get("update.dialog_btn_official"),
                            None,
                            false,
                            t,
                            cx.listener(|_, _, _, _| {
                                let _ = updater::open_fallback_url();
                            }),
                        ))
                        .child(toolbar_btn(
                            "btn-upd-close-err",
                            loc.get("update.dialog_btn_later"),
                            None,
                            false,
                            t,
                            cx.listener(|this, _, _, cx| this.close_update_modal(cx)),
                        )),
                ),
        };

        Some(
            div()
                .id("update-modal-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .bg(t.overlay_bg)
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if !in_progress {
                        this.close_update_modal(cx);
                    }
                }))
                .child(
                    div()
                        .id("update-modal-card")
                        .w(px(440.0))
                        .p(px(16.0))
                        .rounded(px(10.0))
                        .bg(t.card_bg)
                        .border_1()
                        .border_color(t.border_subtle)
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(14.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(modal_title),
                                )
                                .when(!in_progress, |el| {
                                    el.child(toolbar_btn(
                                        "btn-close-update-x",
                                        "×",
                                        None,
                                        false,
                                        t,
                                        cx.listener(|this, _, _, cx| this.close_update_modal(cx)),
                                    ))
                                }),
                        )
                        .child(body)
                        .child(div().w_full().h(px(1.0)).bg(t.border))
                        .child(checkbox_row(
                            "chk-modal-auto-update",
                            loc.get("update.auto_check_checkbox"),
                            self.settings.auto_check_updates,
                            t,
                            cx.listener(|this, _, _, cx| {
                                this.settings.auto_check_updates = !this.settings.auto_check_updates;
                                save_settings(&this.settings);
                                cx.notify();
                            }),
                        )),
                ),
        )
    }

    /// Confirmation modal (Clear All >= 10 items, Permanent Overwrite without Recycle Bin).
    pub fn render_confirm_modal(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let action = self.confirm_modal.clone()?;
        let t = self.theme;
        let loc = self.loc();

        let (title, message, confirm_label, is_danger) = match &action {
            ConfirmAction::ClearAll(n) => (
                loc.get("confirm.clear_all_title").to_string(),
                loc.fmt1("confirm.clear_all_message", &n.to_string()),
                loc.get("confirm.clear_all_confirm").to_string(),
                false,
            ),
            ConfirmAction::PermanentOverwrite { count, .. } => (
                loc.get("confirm.overwrite_title").to_string(),
                loc.fmt1("confirm.overwrite_message", &count.to_string()),
                loc.get("confirm.overwrite_confirm").to_string(),
                true,
            ),
        };

        Some(
            div()
                .id("confirm-modal-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .bg(t.overlay_bg)
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.confirm_modal = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("confirm-modal-card")
                        .w(px(400.0))
                        .p(px(16.0))
                        .rounded(px(10.0))
                        .bg(t.card_bg)
                        .border_1()
                        .border_color(if is_danger { t.warning_border } else { t.border_subtle })
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .text_size(px(14.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(17.0))
                                .text_color(t.text_secondary)
                                .child(message),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.0))
                                .child(toolbar_btn(
                                    "btn-confirm-cancel",
                                    loc.get("confirm.cancel"),
                                    None,
                                    false,
                                    t,
                                    cx.listener(|this, _, _, cx| {
                                        this.confirm_modal = None;
                                        cx.notify();
                                    }),
                                ))
                                .child(
                                    div()
                                        .id("btn-confirm-ok")
                                        .px(px(12.0))
                                        .py(px(6.0))
                                        .rounded(px(6.0))
                                        .bg(if is_danger { t.danger } else { t.accent })
                                        .text_size(px(12.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.accent_text)
                                        .cursor(CursorStyle::PointingHand)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.confirm_modal = None;
                                            match &action {
                                                ConfirmAction::ClearAll(_) => {
                                                    this.execute_clear_all(cx);
                                                }
                                                ConfirmAction::PermanentOverwrite {
                                                    recompress_all,
                                                    single_item,
                                                    ..
                                                } => {
                                                    this.execute_batch(
                                                        *recompress_all,
                                                        *single_item,
                                                        cx,
                                                    );
                                                }
                                            }
                                        }))
                                        .child(confirm_label),
                                ),
                        ),
                ),
        )
    }

    /// Top-level `.occlude()` Dropdown picker modal so dropdowns never clip inside scroll areas
    /// and never leak hover/click events to underlying controls.
    pub fn render_dropdown_overlay(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let kind = self.active_dropdown?;
        let t = self.theme;
        let loc = self.loc();

        let (title, options, selected_idx): (String, Vec<String>, usize) = match kind {
            DropdownKind::Filter => (
                loc.get("queue.filter_label").to_string(),
                (0..5).map(|i| self.filter_label(i)).collect(),
                self.selected_filter_index,
            ),
            DropdownKind::Sort => (
                loc.get("queue.sort_label").to_string(),
                (0..4).map(|i| self.sort_label(i)).collect(),
                self.settings.queue_sort_index,
            ),
            DropdownKind::MaxLongEdge => {
                let edges = Self::max_long_edge_options();
                let sel = edges
                    .iter()
                    .position(|&e| e == self.settings.max_long_edge)
                    .unwrap_or(0);
                (
                    loc.get("panel.max_long_edge").to_string(),
                    edges
                        .into_iter()
                        .map(|e| self.max_long_edge_label(e))
                        .collect(),
                    sel,
                )
            }
            DropdownKind::PreviewMode => (
                loc.get("toolbar.preview").to_string(),
                (0..3).map(|i| self.preview_mode_label(i)).collect(),
                self.settings.preview_view_mode_index,
            ),
            DropdownKind::PreviewBackdrop => (
                loc.get("toolbar.preview").to_string(),
                (0..4).map(|i| self.preview_backdrop_label(i)).collect(),
                self.settings.preview_backdrop_index,
            ),
            DropdownKind::OutputFormat => (
                loc.get("panel.output_format").to_string(),
                (0..6).map(|i| self.output_format_label(i)).collect(),
                self.settings.output_format_index,
            ),
            DropdownKind::BasePreset => (
                loc.get("panel.base_preset").to_string(),
                PresetKind::ALL
                    .iter()
                    .map(|k| loc.get(&format!("{}.name", k.definition().loc_prefix)).to_string())
                    .collect(),
                PresetKind::ALL
                    .iter()
                    .position(|&k| k == self.settings.preset)
                    .unwrap_or(0),
            ),
            DropdownKind::TextGuard => (
                loc.get("panel.text_guard").to_string(),
                vec![
                    loc.get("option.text_guard.auto").to_string(),
                    loc.get("option.text_guard.force_on").to_string(),
                    loc.get("option.text_guard.off").to_string(),
                ],
                self.settings.text_guard_index,
            ),
            DropdownKind::JpegSubsampling => (
                loc.get("format.chroma_subsampling").to_string(),
                vec![
                    loc.get("option.jpeg_subsampling.420").to_string(),
                    loc.get("option.jpeg_subsampling.422").to_string(),
                    loc.get("option.jpeg_subsampling.444").to_string(),
                ],
                self.settings.jpeg_subsampling_index,
            ),
            DropdownKind::TiffCompression => (
                loc.get("format.tiff_compression").to_string(),
                vec![
                    loc.get("option.tiff_compression.deflate").to_string(),
                    loc.get("option.tiff_compression.lzw").to_string(),
                    loc.get("option.tiff_compression.packbits").to_string(),
                    loc.get("option.tiff_compression.none").to_string(),
                ],
                self.settings.tiff_compression_index,
            ),
            DropdownKind::MetadataPolicy => (
                loc.get("metadata.title").to_string(),
                vec![
                    loc.get("option.metadata.color_only").to_string(),
                    loc.get("option.metadata.strip_all").to_string(),
                    loc.get("option.metadata.keep_safe").to_string(),
                ],
                self.settings.metadata_policy_index,
            ),
            DropdownKind::OutputMode => (
                loc.get("output.title").to_string(),
                vec![
                    loc.get("option.output_mode.same_folder").to_string(),
                    loc.get("option.output_mode.custom_folder").to_string(),
                    loc.get("option.output_mode.overwrite").to_string(),
                ],
                self.settings.output_mode_index,
            ),
            DropdownKind::Language => (
                loc.get("toolbar.language").to_string(),
                AppLanguage::ALL_OPTIONS
                    .iter()
                    .map(|l| l.native_label(&loc))
                    .collect(),
                AppLanguage::ALL_OPTIONS
                    .iter()
                    .position(|&l| l == self.settings.language)
                    .unwrap_or(0),
            ),
            DropdownKind::Parallelism => {
                let opts = self.parallelism_options();
                let sel = opts
                    .iter()
                    .position(|(d, _)| *d == self.settings.parallelism_degree)
                    .unwrap_or(0);
                (
                    loc.get("toolbar.parallelism").to_string(),
                    opts.into_iter().map(|(_, l)| l).collect(),
                    sel,
                )
            }
        };

        Some(
            div()
                .id("dropdown-overlay-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .bg(t.overlay_bg)
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.active_dropdown = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("dropdown-overlay-card")
                        .w(px(330.0))
                        .max_h(px(420.0))
                        .p(px(12.0))
                        .rounded(px(10.0))
                        .bg(t.card_bg)
                        .border_1()
                        .border_color(t.border_subtle)
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(t.text_secondary)
                                .pb(px(4.0))
                                .border_b_1()
                                .border_color(t.border)
                                .child(title),
                        )
                        .child(
                            div()
                                .id("dropdown-options-scroll")
                                .flex_1()
                                .overflow_y_scroll()
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .children(options.into_iter().enumerate().map(|(idx, label)| {
                                    let is_sel = idx == selected_idx;
                                    div()
                                        .id(("dd-opt", idx))
                                        .w_full()
                                        .px(px(10.0))
                                        .py(px(7.0))
                                        .rounded(px(6.0))
                                        .bg(if is_sel {
                                            t.accent_soft
                                        } else {
                                            gpui::transparent_black()
                                        })
                                        .border_1()
                                        .border_color(if is_sel {
                                            t.accent
                                        } else {
                                            gpui::transparent_black()
                                        })
                                        .cursor(CursorStyle::PointingHand)
                                        .hover(move |s| s.bg(t.card_hover))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.apply_dropdown_choice(kind, idx, window, cx);
                                        }))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_size(px(12.0))
                                                .font_weight(if is_sel {
                                                    gpui::FontWeight::SEMIBOLD
                                                } else {
                                                    gpui::FontWeight::NORMAL
                                                })
                                                .text_color(t.text_primary)
                                                .child(label),
                                        )
                                        .when(is_sel, |el| {
                                            el.child(
                                                div()
                                                    .flex_shrink_0()
                                                    .text_size(px(11.5))
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .text_color(t.accent)
                                                    .child("✓"),
                                            )
                                        })
                                })),
                        ),
                ),
        )
    }

    fn apply_dropdown_choice(
        &mut self,
        kind: DropdownKind,
        idx: usize,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        self.active_dropdown = None;
        match kind {
            DropdownKind::Filter => {
                self.selected_filter_index = idx.min(4);
            }
            DropdownKind::Sort => {
                self.settings.queue_sort_index = idx.min(3);
                save_settings(&self.settings);
            }
            DropdownKind::MaxLongEdge => {
                let edges = Self::max_long_edge_options();
                if let Some(&edge) = edges.get(idx) {
                    self.settings.max_long_edge = edge;
                    self.mark_custom_and_refresh(cx);
                }
                return;
            }
            DropdownKind::PreviewMode => {
                self.settings.preview_view_mode_index = idx.min(2);
                save_settings(&self.settings);
            }
            DropdownKind::PreviewBackdrop => {
                self.settings.preview_backdrop_index = idx.min(3);
                save_settings(&self.settings);
            }
            DropdownKind::OutputFormat => {
                self.settings.output_format_index = idx.min(5);
                if (1..=4).contains(&idx) {
                    self.selected_format_tab = idx - 1;
                }
                self.mark_custom_and_refresh(cx);
                return;
            }
            DropdownKind::BasePreset => {
                if let Some(&preset) = PresetKind::ALL.get(idx) {
                    self.select_preset(preset, cx);
                }
                return;
            }
            DropdownKind::TextGuard => {
                self.settings.text_guard_index = idx.min(2);
                self.mark_custom_and_refresh(cx);
                return;
            }
            DropdownKind::JpegSubsampling => {
                self.settings.jpeg_subsampling_index = idx.min(2);
                self.mark_custom_and_refresh(cx);
                return;
            }
            DropdownKind::TiffCompression => {
                self.settings.tiff_compression_index = idx.min(3);
                self.mark_custom_and_refresh(cx);
                return;
            }
            DropdownKind::MetadataPolicy => {
                self.settings.metadata_policy_index = idx.min(2);
                self.mark_custom_and_refresh(cx);
                return;
            }
            DropdownKind::OutputMode => {
                self.settings.output_mode_index = idx.min(2);
                save_settings(&self.settings);
            }
            DropdownKind::Language => {
                if let Some(&lang) = AppLanguage::ALL_OPTIONS.get(idx) {
                    self.set_language(lang, window, cx);
                }
                return;
            }
            DropdownKind::Parallelism => {
                let opts = self.parallelism_options();
                if let Some((deg, _)) = opts.get(idx) {
                    self.settings.parallelism_degree = *deg;
                    save_settings(&self.settings);
                }
            }
        }
        cx.notify();
    }

    /// Right-click context menu for queue items (with `.occlude()`).
    pub fn render_context_menu_overlay(
        &self,
        viewport: gpui::Size<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let menu = self.context_menu.as_ref()?;
        let item = self.items.iter().find(|i| i.id == menu.item_id)?;
        let t = self.theme;
        let loc = self.loc();
        let item_id = item.id;
        let has_output = item.can_open_output();
        let is_running = self.is_running;
        let max_x = (f32::from(viewport.width) - 222.0).max(8.0);
        let max_y = (f32::from(viewport.height) - 230.0).max(8.0);
        let left_px = f32::from(menu.position.x).clamp(8.0, max_x);
        let top_px = f32::from(menu.position.y).clamp(8.0, max_y);

        Some(
            div()
                .id("ctx-menu-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.context_menu = None;
                    cx.notify();
                }))
                .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.context_menu = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("ctx-menu-card")
                        .absolute()
                        .left(px(left_px))
                        .top(px(top_px))
                        .w(px(210.0))
                        .p(px(5.0))
                        .rounded(px(8.0))
                        .bg(t.card_bg)
                        .border_1()
                        .border_color(t.border_subtle)
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(ctx_item(
                            "ctx-open-orig",
                            loc.get("queue.ctx.open_original"),
                            true,
                            false,
                            t,
                            cx.listener(move |this, _, _, cx| {
                                this.context_menu = None;
                                this.open_item_original(item_id);
                                cx.notify();
                            }),
                        ))
                        .child(ctx_item(
                            "ctx-open-out",
                            loc.get("queue.ctx.open_output"),
                            has_output,
                            false,
                            t,
                            cx.listener(move |this, _, _, cx| {
                                this.context_menu = None;
                                this.open_item_output(item_id);
                                cx.notify();
                            }),
                        ))
                        .child(div().w_full().h(px(1.0)).my(px(2.0)).bg(t.border))
                        .child(ctx_item(
                            "ctx-recomp-one",
                            loc.get("queue.ctx.recompress_item"),
                            !is_running,
                            false,
                            t,
                            cx.listener(move |this, _, _, cx| {
                                this.context_menu = None;
                                this.request_start_compression(false, Some(item_id), cx);
                            }),
                        ))
                        .child(ctx_item(
                            "ctx-recomp-all",
                            loc.get("queue.ctx.recompress_all"),
                            !is_running,
                            false,
                            t,
                            cx.listener(|this, _, _, cx| {
                                this.context_menu = None;
                                this.request_start_compression(true, None, cx);
                            }),
                        ))
                        .child(div().w_full().h(px(1.0)).my(px(2.0)).bg(t.border))
                        .child(ctx_item(
                            "ctx-copy-path",
                            loc.get("queue.ctx.copy_path"),
                            true,
                            false,
                            t,
                            cx.listener(move |this, _, _, cx| {
                                this.context_menu = None;
                                this.copy_item_path(item_id, cx);
                            }),
                        ))
                        .child(ctx_item(
                            "ctx-remove",
                            loc.get("queue.ctx.remove_item"),
                            !is_running,
                            true,
                            t,
                            cx.listener(move |this, _, _, cx| {
                                this.context_menu = None;
                                this.remove_item(item_id, cx);
                            }),
                        )),
                ),
        )
    }
}

fn theme_pill(
    id: &'static str,
    label: &str,
    active: bool,
    t: Theme,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let text = label.to_string();
    div()
        .id(id)
        .flex_1()
        .py(px(5.0))
        .rounded(px(5.0))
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
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.0))
        .font_weight(if active {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::NORMAL
        })
        .text_color(t.text_primary)
        .cursor(CursorStyle::PointingHand)
        .on_click(on_click)
        .child(text)
}

fn ctx_item(
    id: &'static str,
    label: &str,
    enabled: bool,
    danger: bool,
    t: Theme,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let text = label.to_string();
    div()
        .id(id)
        .w_full()
        .px(px(9.0))
        .py(px(5.5))
        .rounded(px(5.0))
        .text_size(px(12.0))
        .text_color(if !enabled {
            t.text_muted
        } else if danger {
            t.danger
        } else {
            t.text_primary
        })
        .when(enabled, |el| {
            el.cursor(CursorStyle::PointingHand)
                .hover(move |s| s.bg(if danger { t.danger_bg } else { t.card_hover }))
                .on_click(on_click)
        })
        .when(!enabled, |el| el.opacity(0.45))
        .child(text)
}

fn summarize_release_notes(notes: &str) -> Option<String> {
    let lines: Vec<&str> = notes
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(6)
        .collect();
    if lines.is_empty() {
        return None;
    }
    let mut joined = lines.join("\n");
    if joined.chars().count() > 360 {
        joined = joined.chars().take(357).collect::<String>() + "...";
    }
    Some(joined)
}
