use gpui::{Context, CursorStyle, div, prelude::*, px};

use crate::presets::PresetKind;
use crate::settings::save_settings;
use crate::ui::app_view::{DropdownKind, OripixView, toolbar_btn};
use crate::ui::slider::{SliderId, render_slider_track};
use crate::ui::theme::Theme;

impl OripixView {
    pub fn render_right_panel(
        &self,
        viewport: gpui::Size<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme;
        let loc = self.loc();
        let is_adv = self.settings.is_advanced_mode;
        let vp_w = f32::from(viewport.width);
        let max_panel = (vp_w - 500.0).clamp(290.0, 440.0);
        let panel_w = (self.settings.right_panel_width as f32).min(max_panel);

        div()
            .w(px(panel_w))
            .flex_shrink_0()
            .h_full()
            .bg(t.panel_bg)
            .border_l_1()
            .border_color(t.border)
            .p(px(8.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            // Simple / Advanced Segmented Switcher
            .child(
                div()
                    .w_full()
                    .p(px(3.0))
                    .rounded(px(8.0))
                    .bg(t.bar_bg)
                    .border_1()
                    .border_color(t.border)
                    .flex()
                    .gap(px(4.0))
                    .child(seg_btn(
                        "btn-mode-simple",
                        loc.get("panel.simple_mode"),
                        !is_adv,
                        t,
                        cx.listener(|this, _, _, cx| {
                            if this.settings.is_advanced_mode {
                                this.settings.is_advanced_mode = false;
                                save_settings(&this.settings);
                                cx.notify();
                            }
                        }),
                    ))
                    .child(seg_btn(
                        "btn-mode-advanced",
                        loc.get("panel.advanced_mode"),
                        is_adv,
                        t,
                        cx.listener(|this, _, _, cx| {
                            if !this.settings.is_advanced_mode {
                                this.settings.is_advanced_mode = true;
                                save_settings(&this.settings);
                                cx.notify();
                            }
                        }),
                    )),
            )
            // Scrollable Compression Settings
            .child(
                div()
                    .id("settings-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .pb(px(4.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .when(!is_adv, |el| el.child(self.render_simple_mode(cx)))
                    .when(is_adv, |el| el.child(self.render_advanced_mode(cx))),
            )
            // Pinned Output Destination Card (visually separated from scroll region)
            .child(
                div()
                    .w_full()
                    .pt(px(5.0))
                    .border_t_1()
                    .border_color(t.border)
                    .child(self.render_output_destination_card(cx)),
            )
    }

    fn render_simple_mode(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let loc = self.loc();
        let cur_preset = self.settings.preset;
        let preset_desc = loc
            .get(&format!("{}.desc", cur_preset.definition().loc_prefix))
            .to_string();

        let smart_on = self.settings.smart_enabled;
        let target_on = self.settings.target_size_enabled;
        let ssim = self.settings.target_ssim2;
        let tier_near = ssim >= 87.0;
        let tier_rec = (79.0..87.0).contains(&ssim);
        let tier_compact = ssim < 79.0;
        let target_short = loc.fmt1("panel.target_short", &format!("{ssim:.0}"));

        let preset_pairs: [(PresetKind, PresetKind); 4] = [
            (PresetKind::SmartAuto, PresetKind::BlogWeb),
            (PresetKind::SnsShare, PresetKind::MailAttach),
            (PresetKind::UiScreenshot, PresetKind::PhotoArchive),
            (PresetKind::PrintScan, PresetKind::MinSize),
        ];

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.0))
            // Scenario Modes Card (2x4 balanced grid including BlogWeb / SnsShare / MailAttach)
            .child(
                section_card(t)
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child(loc.get("panel.scenario_modes").to_string()),
                            )
                            .when(cur_preset == PresetKind::Custom, |el| {
                                el.child(
                                    div()
                                        .px(px(7.0))
                                        .py(px(1.5))
                                        .rounded(px(8.0))
                                        .bg(t.warning_bg)
                                        .text_size(px(10.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.warning)
                                        .child(loc.get("panel.custom_badge").to_string()),
                                )
                            }),
                    )
                    .children(preset_pairs.into_iter().map(|(left_k, right_k)| {
                        div()
                            .w_full()
                            .flex()
                            .gap(px(4.0))
                            .child(self.render_preset_tile(left_k, cx))
                            .child(self.render_preset_tile(right_k, cx))
                    }))
                    .child(
                        div()
                            .pt(px(2.0))
                            .text_size(px(11.0))
                            .line_height(px(15.5))
                            .text_color(t.text_muted)
                            .child(preset_desc),
                    ),
            )
            // Target File Size (KB) & Long-Edge Resize Card
            .child(self.render_target_size_card(false, cx))
            // Smart Quality Tier Card (shown when Target Size mode is OFF)
            .when(!target_on, |el| {
                el.child(
                    section_card(t)
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.text_primary)
                                        .child(loc.get("panel.smart_tier_title").to_string()),
                                )
                                .when(smart_on, |el| {
                                    el.child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(t.text_muted)
                                            .child(target_short),
                                    )
                                }),
                        )
                        .when(smart_on, |el| {
                            el.child(
                                div()
                                    .w_full()
                                    .p(px(3.0))
                                    .rounded(px(7.0))
                                    .bg(t.bar_bg)
                                    .flex()
                                    .gap(px(3.0))
                                    .child(seg_btn(
                                        "tier-near",
                                        loc.get("panel.tier_near_lossless"),
                                        tier_near,
                                        t,
                                        cx.listener(|this, _, _, cx| this.select_smart_tier(0, cx)),
                                    ))
                                    .child(seg_btn(
                                        "tier-rec",
                                        loc.get("panel.tier_recommended"),
                                        tier_rec,
                                        t,
                                        cx.listener(|this, _, _, cx| this.select_smart_tier(1, cx)),
                                    ))
                                    .child(seg_btn(
                                        "tier-compact",
                                        loc.get("panel.tier_compact"),
                                        tier_compact,
                                        t,
                                        cx.listener(|this, _, _, cx| this.select_smart_tier(2, cx)),
                                    )),
                            )
                        })
                        .when(!smart_on, |el| {
                            el.child(
                                div()
                                    .text_size(px(11.0))
                                    .line_height(px(15.5))
                                    .text_color(t.text_secondary)
                                    .child(loc.get("panel.lossless_notice").to_string()),
                            )
                        }),
                )
            })
            // Compact Output Format Card
            .child(
                section_card(t).child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(t.text_primary)
                                .child(loc.get("panel.output_format_short").to_string()),
                        )
                        .child(
                            div().flex_1().min_w_0().child(self.render_dropdown_trigger(
                                "dd-out-fmt-simple",
                                DropdownKind::OutputFormat,
                                self.output_format_label(self.settings.output_format_index),
                                None,
                                cx,
                            )),
                        ),
                ),
            )
    }

    fn render_preset_tile(&self, kind: PresetKind, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let loc = self.loc();
        let def = kind.definition();
        let selected = self.settings.preset == kind;
        let name = loc.get(&format!("{}.name", def.loc_prefix)).to_string();
        let badge = loc.get(&format!("{}.badge", def.loc_prefix)).to_string();

        div()
            .id(("preset-tile", kind as usize))
            .flex_1()
            .min_w_0()
            .px(px(7.0))
            .py(px(3.5))
            .rounded(px(6.0))
            .bg(if selected { t.accent_soft } else { t.bar_bg })
            .border_1()
            .border_color(if selected { t.accent } else { t.border })
            .cursor(CursorStyle::PointingHand)
            .hover(move |s| s.border_color(t.accent))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.select_preset(kind, cx);
            }))
            .flex()
            .flex_col()
            .gap(px(1.5))
            .child(
                div()
                    .text_size(px(11.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(t.text_primary)
                    .truncate()
                    .child(name),
            )
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(t.text_muted)
                    .truncate()
                    .child(badge),
            )
    }

    fn render_advanced_mode(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let loc = self.loc();
        let s = &self.settings;
        let manual_lossy = !s.smart_enabled;

        let preset_name = loc
            .get(&format!("{}.name", s.preset.definition().loc_prefix))
            .to_string();
        let preset_desc = loc
            .get(&format!("{}.desc", s.preset.definition().loc_prefix))
            .to_string();

        let ssim_tier_key = if s.target_ssim2 >= 88.0 {
            "quality.tier_near_lossless"
        } else if s.target_ssim2 >= 80.0 {
            "quality.tier_high"
        } else if s.target_ssim2 >= 72.0 {
            "quality.tier_balanced"
        } else {
            "quality.tier_compact"
        };
        let target_label = loc.fmt2(
            "panel.target_label_format",
            &format!("{:.0}", s.target_ssim2),
            loc.get(ssim_tier_key),
        );

        let text_guard_label = match s.text_guard_index {
            1 => loc.get("option.text_guard.force_on"),
            2 => loc.get("option.text_guard.off"),
            _ => loc.get("option.text_guard.auto"),
        }
        .to_string();

        let smart_hint = if s.smart_enabled {
            loc.get("panel.smart_hint_on")
        } else {
            loc.get("panel.smart_hint_off")
        }
        .to_string();

        let metadata_label = match s.metadata_policy_index {
            1 => loc.get("option.metadata.strip_all"),
            2 => loc.get("option.metadata.keep_safe"),
            _ => loc.get("option.metadata.color_only"),
        }
        .to_string();

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.0))
            // Base Preset Card
            .child(
                section_card(t)
                    .child(section_title(loc.get("panel.base_preset"), t))
                    .child(self.render_dropdown_trigger(
                        "dd-base-preset",
                        DropdownKind::BasePreset,
                        preset_name,
                        None,
                        cx,
                    ))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .line_height(px(15.0))
                            .text_color(t.text_muted)
                            .child(preset_desc),
                    ),
            )
            // Smart Auto Controls Card
            .child(
                section_card(t)
                    .child(checkbox_row(
                        "chk-smart-auto",
                        loc.get("panel.smart_auto_checkbox"),
                        s.smart_enabled,
                        t,
                        cx.listener(|this, _, _, cx| {
                            this.settings.smart_enabled = !this.settings.smart_enabled;
                            this.mark_custom_and_refresh(cx);
                        }),
                    ))
                    .child(self.render_labeled_slider(
                        "slider-ssim2",
                        SliderId::TargetSsim2,
                        loc.get("panel.target_quality"),
                        target_label,
                        s.target_ssim2,
                        !s.smart_enabled,
                        cx,
                    ))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .when(!s.smart_enabled, |el| el.opacity(0.55))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_secondary)
                                    .child(loc.get("panel.text_guard").to_string()),
                            )
                            .child(self.render_dropdown_trigger(
                                "dd-text-guard",
                                DropdownKind::TextGuard,
                                text_guard_label,
                                None,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .line_height(px(14.5))
                            .text_color(t.text_muted)
                            .child(smart_hint),
                    ),
            )
            // Target File Size (KB) & Long-Edge Resize Card
            .child(self.render_target_size_card(true, cx))
            // Output Format Card
            .child(
                section_card(t)
                    .child(section_title(loc.get("panel.output_format"), t))
                    .child(self.render_dropdown_trigger(
                        "dd-out-fmt-adv",
                        DropdownKind::OutputFormat,
                        self.output_format_label(s.output_format_index),
                        None,
                        cx,
                    )),
            )
            // Format-Specific Tabs (PNG / JPEG / WebP / TIFF)
            .child(self.render_format_tabs_card(manual_lossy, cx))
            // Metadata & Protection Card
            .child(
                section_card(t)
                    .child(section_title(loc.get("metadata.title"), t))
                    .child(self.render_dropdown_trigger(
                        "dd-metadata",
                        DropdownKind::MetadataPolicy,
                        metadata_label,
                        None,
                        cx,
                    ))
                    .child(checkbox_row(
                        "chk-keep-larger",
                        loc.get("metadata.keep_if_larger"),
                        s.keep_original_if_larger,
                        t,
                        cx.listener(|this, _, _, cx| {
                            this.settings.keep_original_if_larger =
                                !this.settings.keep_original_if_larger;
                            save_settings(&this.settings);
                            this.schedule_preview(cx);
                            cx.notify();
                        }),
                    ))
                    .child(checkbox_row(
                        "chk-preserve-ts",
                        loc.get("metadata.preserve_timestamps"),
                        s.preserve_timestamps,
                        t,
                        cx.listener(|this, _, _, cx| {
                            this.settings.preserve_timestamps = !this.settings.preserve_timestamps;
                            save_settings(&this.settings);
                            cx.notify();
                        }),
                    )),
            )
    }

    fn render_format_tabs_card(
        &self,
        manual_lossy: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme;
        let loc = self.loc();
        let s = &self.settings;
        let tab = self.selected_format_tab;

        let tabs = ["PNG", "JPEG", "WebP", "TIFF"];

        section_card(t)
            .child(
                div()
                    .w_full()
                    .flex()
                    .gap(px(3.0))
                    .pb(px(5.0))
                    .border_b_1()
                    .border_color(t.border)
                    .children(tabs.into_iter().enumerate().map(|(idx, name)| {
                        let active = tab == idx;
                        div()
                            .id(("fmt-tab", idx))
                            .flex_1()
                            .py(px(4.0))
                            .rounded(px(5.0))
                            .bg(if active { t.accent_soft } else { t.bar_bg })
                            .border_1()
                            .border_color(if active { t.accent } else { t.border })
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(11.5))
                            .font_weight(if active {
                                gpui::FontWeight::SEMIBOLD
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(t.text_primary)
                            .cursor(CursorStyle::PointingHand)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.selected_format_tab = idx;
                                cx.notify();
                            }))
                            .child(name)
                    })),
            )
            .when(tab == 0, |el| {
                // PNG Tab
                el.child(checkbox_row(
                    "chk-png-lossy",
                    loc.get("format.png_lossy"),
                    s.lossy_enabled,
                    t,
                    cx.listener(|this, _, _, cx| {
                        this.settings.lossy_enabled = !this.settings.lossy_enabled;
                        this.mark_custom_and_refresh(cx);
                    }),
                ))
                .child(self.render_labeled_slider(
                    "slider-colors",
                    SliderId::MaxColors,
                    loc.get("format.max_colors"),
                    loc.fmt1("format.max_colors_value", &s.max_colors.to_string()),
                    s.max_colors as f64,
                    !s.lossy_enabled || !manual_lossy,
                    cx,
                ))
                .child(self.render_labeled_slider(
                    "slider-dither",
                    SliderId::Dithering,
                    loc.get("format.dithering"),
                    format!("{}%", s.dithering_percent),
                    s.dithering_percent as f64,
                    !s.lossy_enabled,
                    cx,
                ))
                .child(self.render_labeled_slider(
                    "slider-oxipng",
                    SliderId::OptimizationLevel,
                    loc.get("format.oxipng_level"),
                    loc.fmt1(
                        "format.oxipng_level_value",
                        &s.optimization_level.to_string(),
                    ),
                    s.optimization_level as f64,
                    false,
                    cx,
                ))
                .child(checkbox_row(
                    "chk-zopfli",
                    loc.get("format.zopfli"),
                    s.zopfli_enabled,
                    t,
                    cx.listener(|this, _, _, cx| {
                        this.settings.zopfli_enabled = !this.settings.zopfli_enabled;
                        this.mark_custom_and_refresh(cx);
                    }),
                ))
            })
            .when(tab == 1, |el| {
                // JPEG Tab
                let sub_label = match s.jpeg_subsampling_index {
                    1 => loc.get("option.jpeg_subsampling.422"),
                    2 => loc.get("option.jpeg_subsampling.444"),
                    _ => loc.get("option.jpeg_subsampling.420"),
                }
                .to_string();
                el.child(self.render_labeled_slider(
                    "slider-jpeg-q",
                    SliderId::JpegQuality,
                    loc.get("format.jpeg_quality"),
                    s.jpeg_quality.to_string(),
                    s.jpeg_quality as f64,
                    !manual_lossy,
                    cx,
                ))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .child(loc.get("format.chroma_subsampling").to_string()),
                        )
                        .child(self.render_dropdown_trigger(
                            "dd-jpeg-sub",
                            DropdownKind::JpegSubsampling,
                            sub_label,
                            None,
                            cx,
                        )),
                )
                .child(checkbox_row(
                    "chk-jpeg-prog",
                    loc.get("format.jpeg_progressive"),
                    s.jpeg_progressive,
                    t,
                    cx.listener(|this, _, _, cx| {
                        this.settings.jpeg_progressive = !this.settings.jpeg_progressive;
                        this.mark_custom_and_refresh(cx);
                    }),
                ))
            })
            .when(tab == 2, |el| {
                // WebP Tab
                el.child(checkbox_row(
                    "chk-webp-lossless",
                    loc.get("format.webp_lossless"),
                    s.web_p_lossless,
                    t,
                    cx.listener(|this, _, _, cx| {
                        this.settings.web_p_lossless = !this.settings.web_p_lossless;
                        this.mark_custom_and_refresh(cx);
                    }),
                ))
                .child(self.render_labeled_slider(
                    "slider-webp-q",
                    SliderId::WebPQuality,
                    loc.get("format.webp_quality"),
                    s.web_p_quality.to_string(),
                    s.web_p_quality as f64,
                    !manual_lossy || s.web_p_lossless,
                    cx,
                ))
                .child(self.render_labeled_slider(
                    "slider-webp-m",
                    SliderId::WebPMethod,
                    loc.get("format.webp_method"),
                    s.web_p_method.to_string(),
                    s.web_p_method as f64,
                    false,
                    cx,
                ))
            })
            .when(tab == 3, |el| {
                // TIFF Tab
                let tiff_label = match s.tiff_compression_index {
                    1 => loc.get("option.tiff_compression.lzw"),
                    2 => loc.get("option.tiff_compression.packbits"),
                    3 => loc.get("option.tiff_compression.none"),
                    _ => loc.get("option.tiff_compression.deflate"),
                }
                .to_string();
                el.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .child(loc.get("format.tiff_compression").to_string()),
                        )
                        .child(self.render_dropdown_trigger(
                            "dd-tiff-comp",
                            DropdownKind::TiffCompression,
                            tiff_label,
                            None,
                            cx,
                        )),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .line_height(px(15.0))
                        .text_color(t.text_muted)
                        .child(loc.get("format.tiff_hint").to_string()),
                )
            })
    }

    fn render_target_size_card(
        &self,
        always_show_resize: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme;
        let loc = self.loc();
        let enabled = self.settings.target_size_enabled;
        let kb = self.settings.target_size_kb;
        let edge_label = self.max_long_edge_label(self.settings.max_long_edge);
        let quick_kbs: [u32; 4] = [200, 250, 500, 1000];

        section_card(t)
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .child(
                        div().flex_1().min_w_0().child(checkbox_row(
                            "chk-target-size-enable",
                            loc.get("panel.target_size_toggle"),
                            enabled,
                            t,
                            cx.listener(|this, _, _, cx| {
                                this.settings.target_size_enabled =
                                    !this.settings.target_size_enabled;
                                this.mark_custom_and_refresh(cx);
                            }),
                        )),
                    )
                    .when(enabled, |el| {
                        el.child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(div().w(px(64.0)).child(self.target_kb_input.clone()))
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(px(11.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.text_secondary)
                                        .child("KB"),
                                ),
                        )
                    }),
            )
            .when(enabled, |el| {
                el.child(self.render_labeled_slider(
                    "slider-target-kb",
                    SliderId::TargetSizeKb,
                    loc.get("panel.target_size_hint"),
                    format!("{kb} KB"),
                    (kb as f64).clamp(50.0, 2000.0),
                    false,
                    cx,
                ))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .children(quick_kbs.into_iter().map(|qkb| {
                            let active = kb == qkb;
                            let chip_text = if qkb >= 1000 {
                                "1 MB".to_string()
                            } else {
                                format!("{qkb} KB")
                            };
                            div()
                                .id(("target-kb-chip", qkb as usize))
                                .flex_1()
                                .py(px(3.0))
                                .rounded(px(5.0))
                                .bg(if active { t.accent_soft } else { t.bar_bg })
                                .border_1()
                                .border_color(if active { t.accent } else { t.border })
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(10.5))
                                .font_weight(if active {
                                    gpui::FontWeight::SEMIBOLD
                                } else {
                                    gpui::FontWeight::NORMAL
                                })
                                .text_color(t.text_primary)
                                .cursor(CursorStyle::PointingHand)
                                .hover(move |s| s.border_color(t.accent))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_target_size_kb_quick(qkb, cx);
                                }))
                                .child(chip_text)
                        })),
                )
            })
            .when(enabled || always_show_resize || self.settings.max_long_edge > 0, |el| {
                el.child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .child(loc.get("panel.max_long_edge").to_string()),
                        )
                        .child(
                            div().flex_1().min_w_0().child(self.render_dropdown_trigger(
                                "dd-max-long-edge",
                                DropdownKind::MaxLongEdge,
                                edge_label,
                                None,
                                cx,
                            )),
                        ),
                )
            })
    }

    fn render_output_destination_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let loc = self.loc();
        let mode_idx = self.settings.output_mode_index;
        let mode_label = match mode_idx {
            1 => loc.get("option.output_mode.custom_folder"),
            2 => loc.get("option.output_mode.overwrite"),
            _ => loc.get("option.output_mode.same_folder"),
        }
        .to_string();

        section_card(t)
            .child(section_title(loc.get("output.title"), t))
            .child(self.render_dropdown_trigger(
                "dd-output-mode",
                DropdownKind::OutputMode,
                mode_label,
                None,
                cx,
            ))
            .when(mode_idx == 0, |el| {
                el.child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(11.0))
                                .text_color(t.text_secondary)
                                .child(loc.get("output.suffix_label").to_string()),
                        )
                        .child(div().flex_1().min_w_0().child(self.suffix_input.clone())),
                )
            })
            .when(mode_idx == 1, |el| {
                el.child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().flex_1().min_w_0().child(self.output_dir_input.clone()))
                        .child(toolbar_btn(
                            "btn-browse-out-dir",
                            loc.get("output.browse"),
                            None,
                            false,
                            t,
                            cx.listener(|this, _, _, cx| this.open_output_folder_dialog(cx)),
                        )),
                )
                .child(checkbox_row(
                    "chk-preserve-struct",
                    loc.get("output.preserve_structure"),
                    self.settings.preserve_folder_structure,
                    t,
                    cx.listener(|this, _, _, cx| {
                        this.settings.preserve_folder_structure =
                            !this.settings.preserve_folder_structure;
                        save_settings(&this.settings);
                        cx.notify();
                    }),
                ))
            })
            .when(mode_idx == 2, |el| {
                el.child(
                    div()
                        .w_full()
                        .p(px(7.0))
                        .rounded(px(6.0))
                        .bg(t.warning_bg)
                        .border_1()
                        .border_color(t.warning_border)
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(checkbox_row(
                            "chk-recycle-bin",
                            loc.get("output.backup_recycle_bin"),
                            self.settings.backup_to_recycle_bin,
                            t,
                            cx.listener(|this, _, _, cx| {
                                this.settings.backup_to_recycle_bin =
                                    !this.settings.backup_to_recycle_bin;
                                save_settings(&this.settings);
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_secondary)
                                .child(loc.get("output.overwrite_skip_notice").to_string()),
                        ),
                )
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn render_labeled_slider(
        &self,
        id: &'static str,
        slider_id: SliderId,
        label: &str,
        value_label: String,
        value: f64,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme;
        let bounds_slot = self.slider_bounds_for(id);
        let label_s = label.to_string();
        let view_entity = cx.entity();

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.0))
                            .text_color(if disabled {
                                t.text_muted
                            } else {
                                t.text_secondary
                            })
                            .truncate()
                            .child(label_s),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(if disabled {
                                t.text_muted
                            } else {
                                t.text_primary
                            })
                            .child(value_label),
                    ),
            )
            .child(render_slider_track(
                id,
                slider_id,
                value,
                disabled,
                t,
                bounds_slot,
                move |next_val, _window, cx| {
                    view_entity.update(cx, |this, cx| {
                        this.active_slider = Some(slider_id);
                        this.apply_slider_value(slider_id, next_val, cx);
                    });
                },
            ))
    }
}

fn section_card(t: Theme) -> gpui::Div {
    div()
        .w_full()
        .p(px(7.0))
        .rounded(px(8.0))
        .bg(t.card_bg)
        .border_1()
        .border_color(t.border)
        .flex()
        .flex_col()
        .gap(px(4.5))
}

fn section_title(text: &str, t: Theme) -> impl IntoElement {
    div()
        .text_size(px(12.5))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(t.text_primary)
        .child(text.to_string())
}

fn seg_btn(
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
        .min_w_0()
        .px(px(6.0))
        .py(px(5.0))
        .rounded(px(6.0))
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
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| {
            if active {
                s
            } else {
                s.bg(t.card_hover)
            }
        })
        .on_click(on_click)
        .child(
            div()
                .text_size(px(11.5))
                .font_weight(if active {
                    gpui::FontWeight::SEMIBOLD
                } else {
                    gpui::FontWeight::NORMAL
                })
                .text_color(t.text_primary)
                .truncate()
                .child(text),
        )
}

pub(crate) fn checkbox_row(
    id: &'static str,
    label: &str,
    checked: bool,
    t: Theme,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let text = label.to_string();
    div()
        .id(id)
        .w_full()
        .flex()
        .items_center()
        .gap(px(7.0))
        .cursor(CursorStyle::PointingHand)
        .on_click(on_click)
        .child(
            div()
                .flex_shrink_0()
                .w(px(16.0))
                .h(px(16.0))
                .rounded(px(4.0))
                .bg(if checked { t.accent } else { t.input_bg })
                .border_1()
                .border_color(if checked { t.accent } else { t.border_subtle })
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(10.5))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(t.accent_text)
                .child(if checked { "✓" } else { "" }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(11.5))
                .line_height(px(15.5))
                .text_color(t.text_primary)
                .child(text),
        )
}
