use iced::border::{self, Radius};
use iced::theme::Palette;
use iced::widget::{button, checkbox, container, overlay::menu, pick_list, scrollable, text_input};
use iced::{Background, Border, Color, Font, Shadow, Theme, Vector};

use crate::models::ThemePreference;

pub const UI_FONT: Font = Font::with_name("Segoe UI");
pub const MONO_FONT: Font = Font::with_name("Consolas");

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
        canvas: hex(0xf3f3f3),
        surface: hex(0xffffff),
        surface_subtle: hex(0xfafafa),
        surface_hover: hex(0xededf0),
        surface_pressed: hex(0xe4e4e8),
        border: hex(0xe2e2e5),
        border_strong: hex(0xcbcbcf),
        text: hex(0x18181b),
        text_muted: hex(0x52525b),
        accent: hex(0x245c99),
        accent_hover: hex(0x2b6cb0),
        accent_pressed: hex(0x1d4b7d),
        accent_fg: hex(0xffffff),
        accent_soft: hex(0xe8f0f8),
        status_ok: hex(0x15803d),
        status_ok_bg: hex(0xecfdf5),
        status_warn: hex(0xb45309),
        status_warn_bg: hex(0xfffbeb),
        status_deep_warn: hex(0xc2410c),
        status_deep_warn_bg: hex(0xfff7ed),
        status_purple: hex(0x6d28d9),
        status_purple_bg: hex(0xf5f3ff),
        status_err: hex(0xb91c1c),
        status_err_bg: hex(0xfef2f2),
        chart_vram: hex(0x6366f1),
        scroll_track: hex(0xececee),
        scroll_thumb: hex(0xa1a1aa),
        backdrop: Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.45,
        },
    };

    pub const DARK: Self = Self {
        is_dark: true,
        canvas: hex(0x18181b),
        surface: hex(0x202024),
        surface_subtle: hex(0x27272b),
        surface_hover: hex(0x2e2e34),
        surface_pressed: hex(0x36363d),
        border: hex(0x323238),
        border_strong: hex(0x46464f),
        text: hex(0xf4f4f5),
        text_muted: hex(0xa1a1aa),
        accent: hex(0x5a9ad6),
        accent_hover: hex(0x6da9e0),
        accent_pressed: hex(0x4a86bf),
        accent_fg: hex(0x0f172a),
        accent_soft: hex(0x1e2d3d),
        status_ok: hex(0x4ade80),
        status_ok_bg: hex(0x142a1e),
        status_warn: hex(0xfbbf24),
        status_warn_bg: hex(0x2b2112),
        status_deep_warn: hex(0xfb923c),
        status_deep_warn_bg: hex(0x2c1c12),
        status_purple: hex(0xa78bfa),
        status_purple_bg: hex(0x221b33),
        status_err: hex(0xf87171),
        status_err_bg: hex(0x2d1719),
        chart_vram: hex(0x818cf8),
        scroll_track: hex(0x1e1e22),
        scroll_thumb: hex(0x52525b),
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
            Tone::Accent => (self.accent_soft, self.accent, self.accent),
            Tone::Ok => (self.status_ok_bg, self.border, self.status_ok),
            Tone::Warn => (self.status_warn_bg, self.status_warn, self.status_warn),
            Tone::DeepWarn => (
                self.status_deep_warn_bg,
                self.status_deep_warn,
                self.status_deep_warn,
            ),
            Tone::Purple => (
                self.status_purple_bg,
                self.status_purple,
                self.status_purple,
            ),
            Tone::Err => (self.status_err_bg, self.status_err, self.status_err),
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
        border: Border {
            color: tokens.border,
            width: 1.0,
            radius: Radius::from(0.0),
        },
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
            radius: Radius::from(6.0),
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
            radius: Radius::from(5.0),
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
            radius: Radius::from(6.0),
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
                radius: Radius::from(6.0),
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
                radius: Radius::from(4.0),
            },
            text_color: Some(fg),
            ..Default::default()
        }
    }
}

pub fn table_header_style(tokens: PaletteTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(tokens.surface_subtle.into()),
        border: Border {
            color: tokens.border,
            width: 1.0,
            radius: Radius::from(0.0),
        },
        text_color: Some(tokens.text_muted),
        ..Default::default()
    }
}

pub fn table_row_style(
    tokens: PaletteTokens,
    selected: bool,
    zebra: bool,
) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let bg = if selected {
            tokens.accent_soft
        } else if zebra {
            tokens.surface_subtle
        } else {
            tokens.surface
        };
        container::Style {
            background: Some(bg.into()),
            border: Border {
                color: tokens.border,
                width: 0.5,
                radius: Radius::from(0.0),
            },
            text_color: Some(tokens.text),
            ..Default::default()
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
            radius: Radius::from(6.0),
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
            radius: Radius::from(8.0),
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
                radius: Radius::from(4.0),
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
                radius: Radius::from(4.0),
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
                radius: Radius::from(4.0),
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
                radius: Radius::from(4.0),
            },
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
            (tokens.accent_soft, tokens.accent)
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
                radius: Radius::from(5.0),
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
                radius: Radius::from(4.0),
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
                radius: Radius::from(4.0),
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
                radius: Radius::from(4.0),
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
            radius: Radius::from(5.0),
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
                radius: Radius::from(3.5),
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
