use iced::border::{self, Radius};
use iced::theme::Palette;
use iced::widget::{button, checkbox, container, overlay::menu, pick_list, scrollable, text_input, toggler};
use iced::{Background, Border, Color, Font, Shadow, Theme, Vector};

use crate::models::ThemePreference;

pub const UI_FONT: Font = Font::with_name("Segoe UI");
pub const MONO_FONT: Font = Font::with_name("Consolas");
/// Halbfette Schrift für Überschriften und wichtige Zahlen.
pub const STRONG_FONT: Font = Font {
    weight: iced::font::Weight::Semibold,
    ..UI_FONT
};

// Fünf Schriftgrößen für die ganze Oberfläche.
pub const TEXT_SMALL: f32 = 12.0;
pub const TEXT_BODY: f32 = 13.0;
pub const TEXT_HEAD: f32 = 15.0;
pub const TEXT_TITLE: f32 = 22.0;
pub const TEXT_FIGURE: f32 = 26.0;

/// Abstand zwischen Karten.
pub const CARD_GAP: f32 = 14.0;
/// Radius großer Flächen (Karten, Dialoge).
pub const RADIUS_CARD: f32 = 12.0;
/// Radius von Knöpfen, Eingabefeldern und Flächen innerhalb einer Karte.
pub const RADIUS_CONTROL: f32 = 8.0;

const fn hex(rgb: u32) -> Color {
    let r = ((rgb >> 16) & 0xff) as f32 / 255.0;
    let g = ((rgb >> 8) & 0xff) as f32 / 255.0;
    let b = (rgb & 0xff) as f32 / 255.0;
    Color { r, g, b, a: 1.0 }
}

/// Semantische Status-Farbtöne für Banner und Badges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Accent,
    Ok,
    Warn,
    DeepWarn,
    Purple,
    Err,
}

/// Sachliche Windows-11-Workstation-Palette (analog zu den bisherigen CSS-Tokens).
#[derive(Debug, Clone, Copy)]
pub struct PaletteTokens {
    pub is_dark: bool,
    pub canvas: Color,
    pub surface: Color,
    pub surface_subtle: Color,
    pub surface_hover: Color,
    pub surface_pressed: Color,
    pub border: Color,
    pub border_strong: Color,
    pub text: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_pressed: Color,
    pub accent_fg: Color,
    pub accent_soft: Color,
    pub status_ok: Color,
    pub status_ok_bg: Color,
    pub status_warn: Color,
    pub status_warn_bg: Color,
    pub status_deep_warn: Color,
    pub status_deep_warn_bg: Color,
    pub status_purple: Color,
    pub status_purple_bg: Color,
    pub status_err: Color,
    pub status_err_bg: Color,
    pub chart_vram: Color,
    pub scroll_track: Color,
    pub scroll_thumb: Color,
    pub backdrop: Color,
}

impl PaletteTokens {
    pub const LIGHT: Self = Self {
        is_dark: false,
        canvas: hex(0xf4f5f1),
        surface: hex(0xffffff),
        surface_subtle: hex(0xf6f7f3),
        surface_hover: hex(0xeceee7),
        surface_pressed: hex(0xdfe2d8),
        border: hex(0xe0e3d9),
        border_strong: hex(0xc4c9ba),
        text: hex(0x181a15),
        text_muted: hex(0x565c4e),
        accent: hex(0x47740c),
        accent_hover: hex(0x558a10),
        accent_pressed: hex(0x3a5f0a),
        accent_fg: hex(0xffffff),
        accent_soft: hex(0xecf5da),
        status_ok: hex(0x47740c),
        status_ok_bg: hex(0xecf5da),
        status_warn: hex(0xb45309),
        status_warn_bg: hex(0xfffbeb),
        status_deep_warn: hex(0xc2410c),
        status_deep_warn_bg: hex(0xfff7ed),
        status_purple: hex(0x6d28d9),
        status_purple_bg: hex(0xf5f3ff),
        status_err: hex(0xb91c1c),
        status_err_bg: hex(0xfef2f2),
        chart_vram: hex(0x1d6fa5),
        scroll_track: hex(0xeceee7),
        scroll_thumb: hex(0xa3a99a),
        backdrop: Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.45,
        },
    };

    pub const DARK: Self = Self {
        is_dark: true,
        canvas: hex(0x0b0c0b),
        surface: hex(0x151715),
        surface_subtle: hex(0x1f221e),
        surface_hover: hex(0x282c26),
        surface_pressed: hex(0x363b32),
        border: hex(0x2a2e28),
        border_strong: hex(0x454b41),
        text: hex(0xf3f5ef),
        text_muted: hex(0xa9afa3),
        accent: hex(0xa3e635),
        accent_hover: hex(0xb4ee55),
        accent_pressed: hex(0x8ecb2a),
        accent_fg: hex(0x141a07),
        accent_soft: hex(0x222c12),
        status_ok: hex(0xa3e635),
        status_ok_bg: hex(0x222c12),
        status_warn: hex(0xf7bd6d),
        status_warn_bg: hex(0x2a2113),
        status_deep_warn: hex(0xfb923c),
        status_deep_warn_bg: hex(0x2c1c12),
        status_purple: hex(0xa78bfa),
        status_purple_bg: hex(0x221b33),
        status_err: hex(0xf87171),
        status_err_bg: hex(0x2d1719),
        chart_vram: hex(0x72c0f8),
        scroll_track: hex(0x121411),
        scroll_thumb: hex(0x454b41),
        backdrop: Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.58,
        },
    };

    pub fn from_dark(is_dark: bool) -> Self {
        if is_dark { Self::DARK } else { Self::LIGHT }
    }

    pub fn tone_colors(&self, tone: Tone) -> (Color, Color, Color) {
        match tone {
            Tone::Neutral => (self.surface_subtle, self.border, self.text_muted),
            Tone::Accent => (self.accent_soft, self.accent.scale_alpha(0.35), self.accent),
            Tone::Ok => (self.status_ok_bg, self.status_ok.scale_alpha(0.35), self.status_ok),
            Tone::Warn => (self.status_warn_bg, self.status_warn.scale_alpha(0.35), self.status_warn),
            Tone::DeepWarn => (
                self.status_deep_warn_bg,
                self.status_deep_warn.scale_alpha(0.35),
                self.status_deep_warn,
            ),
            Tone::Purple => (
                self.status_purple_bg,
                self.status_purple.scale_alpha(0.35),
                self.status_purple,
            ),
            Tone::Err => (self.status_err_bg, self.status_err.scale_alpha(0.35), self.status_err),
        }
    }
}

/// Ermittelt aus der Nutzereinstellung (inkl. Windows-Systemtheme) ob Dark Mode aktiv ist.
pub fn resolve_is_dark(pref: ThemePreference) -> bool {
    match pref {
        ThemePreference::Light => false,
        ThemePreference::Dark => true,
        ThemePreference::System => {
            matches!(dark_light::detect(), Ok(dark_light::Mode::Dark))
        }
    }
}

pub fn iced_theme(tokens: PaletteTokens) -> Theme {
    let name = if tokens.is_dark {
        "Bitcrimp Dark"
    } else {
        "Bitcrimp Light"
    };
    Theme::custom(
        name.to_string(),
        Palette {
            background: tokens.canvas,
            text: tokens.text,
            primary: tokens.accent,
            success: tokens.status_ok,
            warning: tokens.status_warn,
            danger: tokens.status_err,
        },
    )
}

pub fn canvas_style(tokens: PaletteTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(tokens.canvas.into()),
        text_color: Some(tokens.text),
        ..Default::default()
    }
}

pub fn sidebar_style(tokens: PaletteTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(tokens.surface.into()),
        text_color: Some(tokens.text),
        ..Default::default()
    }
}

pub fn card_style(tokens: PaletteTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(tokens.surface.into()),
        border: Border {
            color: tokens.border,
            width: 1.0,
            radius: Radius::from(RADIUS_CARD),
        },
        text_color: Some(tokens.text),
        ..Default::default()
    }
}

pub fn subtle_card_style(tokens: PaletteTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(tokens.surface_subtle.into()),
        border: Border {
            color: tokens.border,
            width: 1.0,
            radius: Radius::from(RADIUS_CONTROL),
        },
        text_color: Some(tokens.text),
        ..Default::default()
    }
}

pub fn dropzone_card_style(
    tokens: PaletteTokens,
    highlighted: bool,
) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(if highlighted {
            tokens.accent_soft.into()
        } else {
            tokens.surface.into()
        }),
        border: Border {
            color: if highlighted {
                tokens.accent
            } else {
                tokens.border
            },
            width: if highlighted { 1.5 } else { 1.0 },
            radius: Radius::from(RADIUS_CARD),
        },
        text_color: Some(tokens.text),
        ..Default::default()
    }
}

pub fn banner_style(tokens: PaletteTokens, tone: Tone) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let (bg, border_color, _) = tokens.tone_colors(tone);
        container::Style {
            background: Some(bg.into()),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: Radius::from(RADIUS_CARD),
            },
            text_color: Some(tokens.text),
            ..Default::default()
        }
    }
}

pub fn badge_style(tokens: PaletteTokens, tone: Tone) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let (bg, border_color, fg) = tokens.tone_colors(tone);
        let border = if tone == Tone::Neutral {
            tokens.border
        } else {
            Color {
                a: 0.35,
                ..border_color
            }
        };
        container::Style {
            background: Some(bg.into()),
            border: Border {
                color: border,
                width: 1.0,
                radius: Radius::from(10.0),
            },
            text_color: Some(fg),
            ..Default::default()
        }
    }
}

/// Tabellenzeile: ruhig, nur ausgewählte Zeilen sind hinterlegt.
pub fn table_row_style(
    tokens: PaletteTokens,
    selected: bool,
) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: selected.then(|| tokens.accent_soft.into()),
        text_color: Some(tokens.text),
        ..Default::default()
    }
}

/// Schalter (an/aus).
pub fn toggler_style(
    tokens: PaletteTokens,
) -> impl Fn(&Theme, toggler::Status) -> toggler::Style {
    move |_, status| {
        let (on, hovered, disabled) = match status {
            toggler::Status::Active { is_toggled } => (is_toggled, false, false),
            toggler::Status::Hovered { is_toggled } => (is_toggled, true, false),
            toggler::Status::Disabled { is_toggled } => (is_toggled, false, true),
        };
        let alpha = if disabled { 0.4 } else { 1.0 };
        let (track, border, knob) = match (on, hovered) {
            (true, false) => (tokens.accent, tokens.accent, tokens.accent_fg),
            (true, true) => (tokens.accent_hover, tokens.accent_hover, tokens.accent_fg),
            (false, false) => (tokens.surface_subtle, tokens.border_strong, tokens.text_muted),
            (false, true) => (tokens.surface_hover, tokens.text_muted, tokens.text),
        };
        toggler::Style {
            background: track.scale_alpha(alpha).into(),
            background_border_width: 1.0,
            background_border_color: border.scale_alpha(alpha),
            foreground: knob.scale_alpha(alpha).into(),
            foreground_border_width: 0.0,
            foreground_border_color: Color::TRANSPARENT,
            text_color: Some(tokens.text),
            border_radius: None,
            padding_ratio: 0.2,
        }
    }
}

pub fn divider_style(tokens: PaletteTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(tokens.border.into()),
        ..Default::default()
    }
}

pub fn tooltip_style(tokens: PaletteTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(tokens.surface.into()),
        border: Border {
            color: tokens.border_strong,
            width: 1.0,
            radius: Radius::from(RADIUS_CONTROL),
        },
        shadow: Shadow {
            color: Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.24,
            },
            offset: Vector::new(0.0, 4.0),
            blur_radius: 16.0,
        },
        text_color: Some(tokens.text),
        ..Default::default()
    }
}

pub fn modal_backdrop_style(tokens: PaletteTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(tokens.backdrop.into()),
        ..Default::default()
    }
}

pub fn modal_surface_style(tokens: PaletteTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(tokens.surface.into()),
        border: Border {
            color: tokens.border_strong,
            width: 1.0,
            radius: Radius::from(RADIUS_CARD),
        },
        shadow: Shadow {
            color: Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.35,
            },
            offset: Vector::new(0.0, 10.0),
            blur_radius: 28.0,
        },
        text_color: Some(tokens.text),
        ..Default::default()
    }
}

pub fn primary_button_style(
    tokens: PaletteTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, fg) = match status {
            button::Status::Active => (tokens.accent, tokens.accent_fg),
            button::Status::Hovered => (tokens.accent_hover, tokens.accent_fg),
            button::Status::Pressed => (tokens.accent_pressed, tokens.accent_fg),
            button::Status::Disabled => (
                tokens.accent.scale_alpha(0.45),
                tokens.accent_fg.scale_alpha(0.65),
            ),
        };
        button::Style {
            background: Some(bg.into()),
            text_color: fg,
            border: Border {
                color: Color::TRANSPARENT,
                width: 1.0,
                radius: Radius::from(RADIUS_CONTROL),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn secondary_button_style(
    tokens: PaletteTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, fg, border_c) = match status {
            button::Status::Active => (tokens.surface_subtle, tokens.text, tokens.border),
            button::Status::Hovered => (tokens.surface_hover, tokens.text, tokens.border_strong),
            button::Status::Pressed => (tokens.surface_pressed, tokens.text, tokens.border_strong),
            button::Status::Disabled => (
                tokens.surface_subtle.scale_alpha(0.55),
                tokens.text_muted.scale_alpha(0.5),
                tokens.border.scale_alpha(0.55),
            ),
        };
        button::Style {
            background: Some(bg.into()),
            text_color: fg,
            border: Border {
                color: border_c,
                width: 1.0,
                radius: Radius::from(RADIUS_CONTROL),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn danger_button_style(
    tokens: PaletteTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, fg, border_c) = match status {
            button::Status::Active => (tokens.status_err_bg, tokens.status_err, tokens.border),
            button::Status::Hovered => (
                tokens.status_err.scale_alpha(0.16),
                tokens.status_err,
                tokens.status_err,
            ),
            button::Status::Pressed => (
                tokens.status_err.scale_alpha(0.24),
                tokens.status_err,
                tokens.status_err,
            ),
            button::Status::Disabled => (
                tokens.status_err_bg.scale_alpha(0.48),
                tokens.status_err.scale_alpha(0.48),
                tokens.border.scale_alpha(0.48),
            ),
        };
        button::Style {
            background: Some(bg.into()),
            text_color: fg,
            border: Border {
                color: border_c,
                width: 1.0,
                radius: Radius::from(RADIUS_CONTROL),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn icon_button_style(
    tokens: PaletteTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, fg) = match status {
            button::Status::Active => (Color::TRANSPARENT, tokens.text_muted),
            button::Status::Hovered => (tokens.surface_hover, tokens.text),
            button::Status::Pressed => (tokens.surface_pressed, tokens.text),
            button::Status::Disabled => (Color::TRANSPARENT, tokens.text_muted.scale_alpha(0.35)),
        };
        button::Style {
            background: Some(bg.into()),
            text_color: fg,
            border: Border {
                color: Color::TRANSPARENT,
                width: 1.0,
                radius: Radius::from(RADIUS_CONTROL),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// Hervorgehobene Karte in der Akzentfarbe. Höchstens eine pro Seite.
pub fn highlight_card_style(tokens: PaletteTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(tokens.accent.into()),
        border: border::rounded(RADIUS_CARD),
        text_color: Some(tokens.accent_fg),
        ..Default::default()
    }
}

/// Knopf auf der hervorgehobenen Karte (umgekehrte Farben).
pub fn on_highlight_button_style(
    tokens: PaletteTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(
            tokens
                .accent_fg
                .scale_alpha(match status {
                    button::Status::Hovered => 0.88,
                    button::Status::Pressed => 0.76,
                    button::Status::Active | button::Status::Disabled => 1.0,
                })
                .into(),
        ),
        text_color: tokens.accent,
        border: border::rounded(RADIUS_CONTROL),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Rahmen um eine Gruppe von Umschaltern.
pub fn segment_group_style(tokens: PaletteTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(tokens.surface_subtle.into()),
        border: border::rounded(RADIUS_CONTROL + 2.0).width(1.0).color(tokens.border),
        ..Default::default()
    }
}

/// Einzelner Umschalter, der gewählte ist gefüllt.
pub fn segment_style(
    tokens: PaletteTokens,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (background, text_color) = match (active, status) {
            (true, _) => (tokens.accent, tokens.accent_fg),
            (false, button::Status::Hovered) => (tokens.surface_hover, tokens.text),
            (false, button::Status::Pressed) => (tokens.surface_pressed, tokens.text),
            (false, _) => (Color::TRANSPARENT, tokens.text_muted),
        };
        button::Style {
            background: Some(background.into()),
            text_color,
            border: border::rounded(RADIUS_CONTROL),
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn link_button_style(
    tokens: PaletteTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let fg = match status {
            button::Status::Active => tokens.accent,
            button::Status::Hovered | button::Status::Pressed => tokens.accent_hover,
            button::Status::Disabled => tokens.text_muted,
        };
        button::Style {
            background: None,
            text_color: fg,
            border: Border::default(),
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn nav_button_style(
    tokens: PaletteTokens,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, fg) = if active {
            (tokens.surface_subtle, tokens.accent)
        } else {
            match status {
                button::Status::Active => (Color::TRANSPARENT, tokens.text),
                button::Status::Hovered => (tokens.surface_hover, tokens.text),
                button::Status::Pressed => (tokens.surface_pressed, tokens.text),
                button::Status::Disabled => (Color::TRANSPARENT, tokens.text_muted),
            }
        };
        button::Style {
            background: Some(bg.into()),
            text_color: fg,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: Radius::from(RADIUS_CONTROL),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn chip_button_style(
    tokens: PaletteTokens,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, fg, border_c) = if active {
            (tokens.accent_soft, tokens.accent, tokens.accent)
        } else {
            match status {
                button::Status::Active => (tokens.surface_subtle, tokens.text_muted, tokens.border),
                button::Status::Hovered => (tokens.surface_hover, tokens.text, tokens.border_strong),
                button::Status::Pressed => {
                    (tokens.surface_pressed, tokens.text, tokens.border_strong)
                }
                button::Status::Disabled => (
                    tokens.surface_subtle.scale_alpha(0.5),
                    tokens.text_muted.scale_alpha(0.45),
                    tokens.border.scale_alpha(0.5),
                ),
            }
        };
        button::Style {
            background: Some(bg.into()),
            text_color: fg,
            border: Border {
                color: border_c,
                width: 1.0,
                radius: Radius::from(RADIUS_CONTROL),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn text_input_style(
    tokens: PaletteTokens,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let border_c = match status {
            text_input::Status::Focused { .. } => tokens.accent,
            text_input::Status::Hovered => tokens.border_strong,
            text_input::Status::Active | text_input::Status::Disabled => tokens.border,
        };
        let bg = if matches!(status, text_input::Status::Disabled) {
            tokens.surface_subtle.scale_alpha(0.6)
        } else {
            tokens.surface_subtle
        };
        text_input::Style {
            background: Background::Color(bg),
            border: Border {
                color: border_c,
                width: 1.0,
                radius: Radius::from(RADIUS_CONTROL),
            },
            icon: tokens.text_muted,
            placeholder: tokens.text_muted.scale_alpha(0.75),
            value: if matches!(status, text_input::Status::Disabled) {
                tokens.text_muted
            } else {
                tokens.text
            },
            selection: tokens.accent_soft,
        }
    }
}

pub fn pick_list_style(
    tokens: PaletteTokens,
) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style {
    move |_, status| {
        let border_c = match status {
            pick_list::Status::Opened { .. } => tokens.accent,
            pick_list::Status::Hovered => tokens.border_strong,
            pick_list::Status::Active => tokens.border,
        };
        pick_list::Style {
            text_color: tokens.text,
            placeholder_color: tokens.text_muted,
            handle_color: tokens.text_muted,
            background: Background::Color(tokens.surface_subtle),
            border: Border {
                color: border_c,
                width: 1.0,
                radius: Radius::from(RADIUS_CONTROL),
            },
        }
    }
}

pub fn menu_style(tokens: PaletteTokens) -> impl Fn(&Theme) -> menu::Style {
    move |_| menu::Style {
        background: Background::Color(tokens.surface),
        border: Border {
            color: tokens.border_strong,
            width: 1.0,
            radius: Radius::from(RADIUS_CONTROL),
        },
        text_color: tokens.text,
        selected_text_color: tokens.accent_fg,
        selected_background: Background::Color(tokens.accent),
        shadow: Shadow {
            color: Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.22,
            },
            offset: Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
    }
}

pub fn checkbox_style(
    tokens: PaletteTokens,
) -> impl Fn(&Theme, checkbox::Status) -> checkbox::Style {
    move |_, status| {
        let (is_checked, hovered, disabled) = match status {
            checkbox::Status::Active { is_checked } => (is_checked, false, false),
            checkbox::Status::Hovered { is_checked } => (is_checked, true, false),
            checkbox::Status::Disabled { is_checked } => (is_checked, false, true),
        };

        let bg = if is_checked {
            if disabled {
                tokens.accent.scale_alpha(0.5)
            } else if hovered {
                tokens.accent_hover
            } else {
                tokens.accent
            }
        } else if hovered {
            tokens.surface_hover
        } else {
            tokens.surface_subtle
        };

        checkbox::Style {
            background: Background::Color(bg),
            icon_color: tokens.accent_fg,
            border: Border {
                color: if is_checked {
                    tokens.accent
                } else {
                    tokens.border_strong
                },
                width: 1.0,
                radius: Radius::from(5.0),
            },
            text_color: Some(if disabled {
                tokens.text_muted
            } else {
                tokens.text
            }),
        }
    }
}

pub fn scrollable_style(
    tokens: PaletteTokens,
) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |_, _| {
        let rail = scrollable::Rail {
            background: Some(Background::Color(tokens.scroll_track)),
            border: border::rounded(3),
            scroller: scrollable::Scroller {
                background: Background::Color(tokens.scroll_thumb),
                border: border::rounded(3),
            },
        };
        let auto_scroll = scrollable::AutoScroll {
            background: tokens.surface.scale_alpha(0.92).into(),
            border: border::rounded(u32::MAX)
                .width(1)
                .color(tokens.border_strong),
            shadow: Shadow::default(),
            icon: tokens.text,
        };
        scrollable::Style {
            container: container::Style::default(),
            vertical_rail: rail,
            horizontal_rail: rail,
            gap: None,
            auto_scroll,
        }
    }
}
