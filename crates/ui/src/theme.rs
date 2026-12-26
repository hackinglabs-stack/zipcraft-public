// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Centralised design tokens: colours, spacing and type for both themes.

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Theme, ThemePreference};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeChoice {
    #[default]
    Light,
    Dark,
}

/// Spacing and typography, shared by both themes.
pub mod tokens {
    pub const SPACE_XS: f32 = 4.0;
    pub const SPACE_S: f32 = 8.0;
    pub const SPACE_M: f32 = 12.0;
    pub const SPACE_L: f32 = 16.0;
    pub const RADIUS: u8 = 9;
    pub const ROW_HEIGHT: f32 = 36.0;
    pub const PROGRESS_WIDTH: f32 = 160.0;
    pub const BODY: f32 = 15.0;
    pub const SMALL: f32 = 12.5;
    pub const HEADING: f32 = 21.0;
    pub const FOCUS_WIDTH: f32 = 2.0;
}

/// Colours of one theme. Text/background pairs meet WCAG 2.2 AA (tested).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub background: Color32,
    pub panel: Color32,
    pub surface: Color32,
    pub text: Color32,
    pub text_weak: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub selection: Color32,
    pub focus: Color32,
    pub danger: Color32,
    pub success: Color32,
    pub border: Color32,
}

pub const LIGHT: Palette = Palette {
    background: Color32::from_rgb(0xf3, 0xf6, 0xfc),
    panel: Color32::from_rgb(0xf8, 0xfa, 0xff),
    surface: Color32::from_rgb(0xff, 0xff, 0xff),
    text: Color32::from_rgb(0x15, 0x24, 0x43),
    text_weak: Color32::from_rgb(0x53, 0x63, 0x85),
    accent: Color32::from_rgb(0x46, 0x42, 0xcb),
    on_accent: Color32::from_rgb(0xff, 0xff, 0xff),
    selection: Color32::from_rgb(0xe3, 0xe8, 0xff),
    focus: Color32::from_rgb(0x65, 0x43, 0xc9),
    danger: Color32::from_rgb(0xb5, 0x32, 0x4e),
    success: Color32::from_rgb(0x08, 0x7c, 0x68),
    border: Color32::from_rgb(0xd7, 0xde, 0xee),
};

pub const DARK: Palette = Palette {
    background: Color32::from_rgb(0x10, 0x17, 0x27),
    panel: Color32::from_rgb(0x15, 0x1f, 0x33),
    surface: Color32::from_rgb(0x1c, 0x28, 0x40),
    text: Color32::from_rgb(0xf0, 0xf4, 0xff),
    text_weak: Color32::from_rgb(0xaf, 0xbf, 0xdd),
    accent: Color32::from_rgb(0xa6, 0xb0, 0xff),
    on_accent: Color32::from_rgb(0x11, 0x19, 0x32),
    selection: Color32::from_rgb(0x30, 0x3e, 0x68),
    focus: Color32::from_rgb(0x51, 0xe4, 0xc2),
    danger: Color32::from_rgb(0xff, 0x97, 0xab),
    success: Color32::from_rgb(0x5f, 0xe1, 0xc4),
    border: Color32::from_rgb(0x33, 0x43, 0x60),
};

impl ThemeChoice {
    pub fn palette(self) -> Palette {
        match self {
            Self::Light => LIGHT,
            Self::Dark => DARK,
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }
}

fn relative_luminance(c: Color32) -> f64 {
    let channel = |v: u8| {
        let s = f64::from(v) / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
}

/// WCAG contrast ratio between two opaque colours.
pub fn contrast(a: Color32, b: Color32) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Applies the theme to every style of `ctx`.
pub fn apply(ctx: &egui::Context, choice: ThemeChoice) {
    let p = choice.palette();
    let (theme, mut visuals) = match choice {
        ThemeChoice::Light => (Theme::Light, egui::Visuals::light()),
        ThemeChoice::Dark => (Theme::Dark, egui::Visuals::dark()),
    };
    visuals.widgets.inactive.weak_bg_fill = p.surface;
    visuals.widgets.hovered.weak_bg_fill = p.selection;
    visuals.widgets.active.weak_bg_fill = p.selection;
    visuals.widgets.open.weak_bg_fill = p.selection;
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.panel_fill = p.panel;
    visuals.window_fill = p.surface;
    visuals.extreme_bg_color = p.surface;
    visuals.faint_bg_color = p.background;
    visuals.hyperlink_color = p.accent;
    visuals.override_text_color = Some(p.text);
    visuals.selection.bg_fill = p.selection;
    visuals.selection.stroke = Stroke::new(tokens::FOCUS_WIDTH, p.focus);
    visuals.window_corner_radius = CornerRadius::same(tokens::RADIUS);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    // Keyboard focus uses the "active" style: make it unmistakable.
    visuals.widgets.active.bg_stroke = Stroke::new(tokens::FOCUS_WIDTH, p.focus);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, p.text);
    for w in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(tokens::RADIUS);
    }
    ctx.set_visuals_of(theme, visuals);
    ctx.set_theme(match choice {
        ThemeChoice::Light => ThemePreference::Light,
        ThemeChoice::Dark => ThemePreference::Dark,
    });
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(tokens::SPACE_S, tokens::SPACE_XS + 2.0);
        style.spacing.button_padding = egui::vec2(tokens::SPACE_M, tokens::SPACE_XS + 1.0);
        style.spacing.interact_size.y = 30.0;
        style.spacing.window_margin = egui::Margin::same(tokens::SPACE_L as i8);
        style.text_styles = [
            (TextStyle::Heading, FontId::new(tokens::HEADING, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(tokens::BODY, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(tokens::BODY, FontFamily::Proportional)),
            (TextStyle::Small, FontId::new(tokens::SMALL, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(tokens::BODY - 1.0, FontFamily::Monospace)),
        ]
        .into();
    });
}
