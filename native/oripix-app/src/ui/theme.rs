use gpui::{Hsla, rgb, rgba};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    #[serde(rename = "dark", alias = "Dark")]
    Dark,
    #[default]
    #[serde(rename = "light", alias = "Light")]
    Light,
}

impl ThemeMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub fn to_theme(self) -> Theme {
        match self {
            Self::Dark => Theme::dark(),
            Self::Light => Theme::light(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub is_dark: bool,
    pub bg: Hsla,
    pub bar_bg: Hsla,
    pub panel_bg: Hsla,
    pub card_bg: Hsla,
    pub card_hover: Hsla,
    pub card_selected_bg: Hsla,
    pub input_bg: Hsla,
    pub border: Hsla,
    pub border_subtle: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_soft: Hsla,
    pub accent_border: Hsla,
    pub accent_text: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub success: Hsla,
    pub success_bg: Hsla,
    pub success_border: Hsla,
    pub warning: Hsla,
    pub warning_bg: Hsla,
    pub warning_border: Hsla,
    pub danger: Hsla,
    pub danger_bg: Hsla,
    pub selection_bg: Hsla,
    pub overlay_bg: Hsla,
    pub badge_neutral_bg: Hsla,
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            bg: rgb(0x11141a).into(),
            bar_bg: rgb(0x171b23).into(),
            panel_bg: rgb(0x1a1f29).into(),
            card_bg: rgb(0x202633).into(),
            card_hover: rgb(0x283040).into(),
            card_selected_bg: rgba(0x38bdf826).into(),
            input_bg: rgb(0x141820).into(),
            border: rgb(0x2d3545).into(),
            border_subtle: rgb(0x3d475c).into(),
            accent: rgb(0x38bdf8).into(),
            accent_hover: rgb(0x56ccf2).into(),
            accent_soft: rgba(0x38bdf824).into(),
            accent_border: rgba(0x38bdf880).into(),
            accent_text: rgb(0x07121c).into(),
            text_primary: rgb(0xf1f5f9).into(),
            text_secondary: rgb(0xcbd5e1).into(),
            text_muted: rgb(0x8a97ad).into(),
            success: rgb(0x6ccb5f).into(),
            success_bg: rgba(0x6ccb5f24).into(),
            success_border: rgba(0x6ccb5f78).into(),
            warning: rgb(0xfbbf24).into(),
            warning_bg: rgba(0xf7630c24).into(),
            warning_border: rgba(0xf7630c88).into(),
            danger: rgb(0xff8e9b).into(),
            danger_bg: rgba(0xf8717126).into(),
            selection_bg: rgba(0x38bdf844).into(),
            overlay_bg: rgba(0x00000078).into(),
            badge_neutral_bg: rgba(0x94a3b826).into(),
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg: rgb(0xf3f5f8).into(),
            bar_bg: rgb(0xebeff5).into(),
            panel_bg: rgb(0xf8fafc).into(),
            card_bg: rgb(0xffffff).into(),
            card_hover: rgb(0xf1f5f9).into(),
            card_selected_bg: rgba(0x0284c71e).into(),
            input_bg: rgb(0xffffff).into(),
            border: rgb(0xd4dce6).into(),
            border_subtle: rgb(0xa8b5c8).into(),
            accent: rgb(0x0284c7).into(),
            accent_hover: rgb(0x0369a1).into(),
            accent_soft: rgba(0x0284c71a).into(),
            accent_border: rgba(0x0284c778).into(),
            accent_text: rgb(0xffffff).into(),
            text_primary: rgb(0x0f172a).into(),
            text_secondary: rgb(0x334155).into(),
            text_muted: rgb(0x64748b).into(),
            success: rgb(0x107c10).into(),
            success_bg: rgba(0x107c101d).into(),
            success_border: rgba(0x107c1068).into(),
            warning: rgb(0xb45309).into(),
            warning_bg: rgba(0xca50101e).into(),
            warning_border: rgba(0xca50107a).into(),
            danger: rgb(0xc42b1c).into(),
            danger_bg: rgba(0xc42b1c1a).into(),
            selection_bg: rgba(0x0284c736).into(),
            overlay_bg: rgba(0x0f172a4d).into(),
            badge_neutral_bg: rgba(0x64748b1c).into(),
        }
    }
}
