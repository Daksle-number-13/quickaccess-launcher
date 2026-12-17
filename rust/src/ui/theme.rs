//! Shared visual tokens for the light and dark looks.
//!
//! The brand colour is the DAKSLE yellow (`BRAND`, #FFD60A) on the icon's
//! near-black (`INK`, #1A1C20). Yellow is used as a fill, bar or line. On
//! the light look it never colours text: text and glyphs that belong to the
//! accent use `accent_ink`, and text on a yellow fill uses `on_accent`.

use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

use crate::model::AppearanceMode;
use crate::platform::registry::system_prefers_dark;

pub type Color = D2D1_COLOR_F;

pub const fn rgb(value: u32) -> Color {
    Color {
        r: ((value >> 16) & 0xFF) as f32 / 255.0,
        g: ((value >> 8) & 0xFF) as f32 / 255.0,
        b: (value & 0xFF) as f32 / 255.0,
        a: 1.0,
    }
}

/// A colour with partial opacity, for strokes, shadows and selection tints
/// that sit over whatever layer is below them.
pub const fn rgba(value: u32, alpha: f32) -> Color {
    let mut color = rgb(value);
    color.a = alpha;
    color
}

/// `COLORREF` byte order for GDI-drawn native edit controls.
pub fn colorref(color: Color) -> u32 {
    let channel = |value: f32| (value * 255.0).round() as u32;
    channel(color.r) | channel(color.g) << 8 | channel(color.b) << 16
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color,
    pub surface: Color,
    pub surface_alt: Color,
    pub surface_hover: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_soft: Color,
    /// Text drawn on an `accent` fill.
    pub on_accent: Color,
    /// Accent-coloured text and glyphs (yellow on dark, deep gold on light).
    pub accent_ink: Color,
    /// Focus rings and accent outlines.
    pub focus: Color,
    pub danger: Color,
    pub danger_hover: Color,
    pub danger_soft: Color,
    pub danger_soft_hover: Color,
    pub success: Color,
    pub warning: Color,
    pub warning_soft: Color,
    pub warning_soft_hover: Color,
    pub white: Color,
    /// Fluent 2 layers: the card/tile fill above `bg` and its hover state.
    pub layer: Color,
    pub layer_hover: Color,
    /// Hairline card and control strokes (translucent).
    pub stroke: Color,
    /// Soft drop shadow drawn one DIP under cards.
    pub shadow: Color,
    /// Fill of the selected/keyboard-focused row or tile.
    pub select: Color,
    /// The short yellow bar that marks the selected row or page.
    pub select_bar: Color,
    /// Text field fill; solid so native edit controls can match it.
    pub input: Color,
    /// The bottom line of an idle text field.
    pub input_line: Color,
    /// Background behind the matched part of a search result.
    pub highlight: Color,
}

/// DAKSLE brand yellow.
pub const BRAND: u32 = 0xFFD60A;
/// The icon's background, used for text on yellow.
pub const INK: u32 = 0x1A1C20;

pub const LIGHT: Palette = Palette {
    dark: false,
    bg: rgb(0xF3F3F0),
    surface: rgb(0xFFFFFF),
    surface_alt: rgb(0xF2F2EE),
    surface_hover: rgb(0xEAEAE4),
    border: rgb(0xDCDCD4),
    text: rgb(INK),
    muted: rgb(0x6A6D74),
    accent: rgb(BRAND),
    accent_hover: rgb(0xF2C700),
    accent_soft: rgb(0xFFF3BF),
    on_accent: rgb(INK),
    accent_ink: rgb(0x735700),
    focus: rgb(0xB08600),
    danger: rgb(0xC4322B),
    danger_hover: rgb(0xA92520),
    danger_soft: rgb(0xFFF0EF),
    danger_soft_hover: rgb(0xFFE3E1),
    success: rgb(0x178347),
    warning: rgb(0xA15C00),
    warning_soft: rgb(0xFFF6E5),
    warning_soft_hover: rgb(0xFFEDCC),
    white: rgb(0xFFFFFF),
    layer: rgb(0xFFFFFF),
    layer_hover: rgb(0xFAFAF7),
    stroke: rgba(0x000000, 0.075),
    shadow: rgba(0x000000, 0.05),
    select: rgb(0xFFF4C2),
    select_bar: rgb(0xF2B200),
    input: rgb(0xFFFFFF),
    input_line: rgba(0x000000, 0.32),
    highlight: rgb(0xFFE47A),
};

pub const DARK: Palette = Palette {
    dark: true,
    bg: rgb(0x1C1D21),
    surface: rgb(INK),
    surface_alt: rgb(0x222429),
    surface_hover: rgb(0x2C2F35),
    border: rgb(0x383B42),
    text: rgb(0xF4F4F1),
    muted: rgb(0xA0A3AA),
    accent: rgb(BRAND),
    accent_hover: rgb(0xFFE14D),
    accent_soft: rgb(0x37300F),
    on_accent: rgb(INK),
    accent_ink: rgb(BRAND),
    focus: rgb(BRAND),
    danger: rgb(0xFF7B72),
    danger_hover: rgb(0xFF958D),
    danger_soft: rgb(0x3B2022),
    danger_soft_hover: rgb(0x4A272A),
    success: rgb(0x4CCB7F),
    warning: rgb(0xF6B94A),
    warning_soft: rgb(0x392B16),
    warning_soft_hover: rgb(0x49371A),
    white: rgb(0xFFFFFF),
    layer: rgb(0x2A2B30),
    layer_hover: rgb(0x313238),
    stroke: rgba(0xFFFFFF, 0.07),
    shadow: rgba(0x000000, 0.30),
    select: rgb(0x3A3520),
    select_bar: rgb(BRAND),
    input: rgb(0x2A2B30),
    input_line: rgba(0xFFFFFF, 0.36),
    highlight: rgba(BRAND, 0.32),
};

pub fn palette_for(mode: AppearanceMode) -> &'static Palette {
    let dark = match mode {
        AppearanceMode::Light => false,
        AppearanceMode::Dark => true,
        AppearanceMode::System => system_prefers_dark(),
    };
    if dark {
        &DARK
    } else {
        &LIGHT
    }
}

pub const GLYPH_FOLDER: &str = "\u{E8B7}";
pub const GLYPH_FILE: &str = "\u{E8A5}";
pub const GLYPH_LINK: &str = "\u{E71B}";
pub const GLYPH_SETTINGS: &str = "\u{E713}";
pub const GLYPH_SEARCH: &str = "\u{E721}";
pub const GLYPH_DELETE: &str = "\u{E74D}";
pub const GLYPH_EDIT: &str = "\u{E70F}";
pub const GLYPH_UP: &str = "\u{E74A}";
pub const GLYPH_DOWN: &str = "\u{E74B}";
pub const GLYPH_ADD: &str = "\u{E710}";
pub const GLYPH_STAR: &str = "\u{E734}";
pub const GLYPH_KEYBOARD: &str = "\u{E765}";
pub const GLYPH_PALETTE: &str = "\u{E790}";
pub const GLYPH_INFO: &str = "\u{E946}";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_channels() {
        let color = rgb(0x2563EB);
        assert!((color.r - 0x25 as f32 / 255.0).abs() < 1e-6);
        assert!((color.b - 0xEB as f32 / 255.0).abs() < 1e-6);
        assert_eq!(colorref(color), 0xEB6325);
    }

    #[test]
    fn light_look_never_uses_yellow_text() {
        assert_ne!(colorref(LIGHT.accent_ink), colorref(LIGHT.accent));
        assert_eq!(colorref(LIGHT.on_accent), colorref(rgb(INK)));
        assert_eq!(colorref(DARK.on_accent), colorref(rgb(INK)));
    }

    #[test]
    fn explicit_modes_ignore_the_system() {
        assert!(!palette_for(AppearanceMode::Light).dark);
        assert!(palette_for(AppearanceMode::Dark).dark);
    }
}
