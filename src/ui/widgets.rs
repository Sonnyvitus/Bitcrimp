use std::time::Duration;

use iced::border::Radius;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path};
use iced::widget::{
    Column, Row, Space, button, column, container, mouse_area, pick_list, row,
    scrollable, stack, text, tooltip,
};
use iced::{Alignment, Border, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::models::AppLanguage;
use crate::ui::changelog::{APP_CHANGELOG, ChangelogSectionType};
use crate::ui::i18n::{format_decimal, pick};
use crate::ui::icons::{Icon, render_icon};
use crate::ui::theme::{
    MONO_FONT, PaletteTokens, Tone, badge_style, card_style, danger_button_style, divider_style,
    icon_button_style, menu_style, modal_backdrop_style, modal_surface_style, pick_list_style,
    primary_button_style, scrollable_style, secondary_button_style, subtle_card_style,
    tooltip_style,
};
use crate::updater::AvailableUpdate;

/// Kleines `?`-Hilfesymbol mit Tooltip (150 ms Delay, max 280 px Breite).
pub fn help_tip<'a, M: 'a>(tip: impl Into<String>, tokens: PaletteTokens) -> Element<'a, M> {
    let icon = container(render_icon(Icon::HelpCircle, 13.0, tokens.text_muted))
        .padding([2, 3]);
    tooltip_wrap(icon, tip, tokens)
}

/// Wickelt ein beliebiges Element in einen einheitlich gestylten Tooltip.
pub fn tooltip_wrap<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    tip: impl Into<String>,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    let tip_text = tip.into();
    if tip_text.is_empty() {
        return content.into();
    }
    tooltip(
        content,
        container(text(tip_text).size(12).color(tokens.text))
            .max_width(280)
            .padding([8, 10])
            .style(tooltip_style(tokens)),
        tooltip::Position::Top,
    )
    .gap(6.0)
    .delay(Duration::from_millis(150))
    .into()
}

/// Status-Badge im ruhigen Workstation-Stil.
pub fn badge<'a, M: 'a>(
    label: impl Into<String>,
    tone: Tone,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    container(text(label.into()).size(11))
        .padding([3, 7])
        .style(badge_style(tokens, tone))
        .into()
}

/// Kompakte Kennzahlen-Karte mit optionalem Fortschrittsbalken und Unterzeile.
pub fn metric_card<'a, M: 'a>(
    label: impl Into<String>,
    value: impl Into<String>,
    sub: impl Into<String>,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    container(
        column![
            text(label.into()).size(12).color(tokens.text_muted),
            text(value.into()).size(20).font(MONO_FONT).color(tokens.text),
            text(sub.into()).size(11).color(tokens.text_muted),
        ]
        .spacing(4),
    )
    .width(Length::Fill)
    .padding([11, 14])
    .style(card_style(tokens))
    .into()
}

/// Einheitliche Fortschrittsleiste: exakt bei `Some(pct)` oder animiert bei `None`.
pub fn progress_bar<'a, M: 'a>(
    pct: Option<f32>,
    anim_phase: f32,
    height: f32,
    bar_color: Color,
    track_color: Color,
) -> Element<'a, M> {
    Canvas::new(ProgressBarProgram {
        pct: pct.map(|v| v.clamp(0.0, 100.0)),
        anim_phase,
        bar_color,
        track_color,
    })
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .into()
}

struct ProgressBarProgram {
    pct: Option<f32>,
    anim_phase: f32,
    bar_color: Color,
    track_color: Color,
}

impl<M> canvas::Program<M> for ProgressBarProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width.max(1.0);
        let h = bounds.height.max(1.0);
        let r = h / 2.0;

        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), Radius::from(r)),
            self.track_color,
        );

        match self.pct {
            Some(pct) => {
                let fill_w = (w * (pct / 100.0)).clamp(0.0, w);
                if fill_w > 0.5 {
                    frame.fill(
                        &Path::rounded_rectangle(
                            Point::ORIGIN,
                            Size::new(fill_w, h),
                            Radius::from(r),
                        ),
                        self.bar_color,
                    );
                }
            }
            None => {
                // Sanft gleitender Balken (35% Breite)
                let seg_w = (w * 0.35).max(16.0);
                let travel = w + seg_w;
                let x_start = (self.anim_phase.fract() * travel) - seg_w;
                let clipped_start = x_start.max(0.0);
                let clipped_end = (x_start + seg_w).min(w);
                if clipped_end > clipped_start + 0.5 {
                    frame.fill(
                        &Path::rounded_rectangle(
                            Point::new(clipped_start, 0.0),
                            Size::new(clipped_end - clipped_start, h),
                            Radius::from(r),
                        ),
                        self.bar_color,
                    );
                }
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Paginierungsleiste für Warteschlange, Verlauf und Merkliste.
pub fn pagination_bar<'a, M: Clone + 'a>(
    page: usize,
    page_size: usize,
    total_items: usize,
    lang: AppLanguage,
    tokens: PaletteTokens,
    on_page: impl Fn(usize) -> M + 'a,
    on_page_size: impl Fn(usize) -> M + 'a,
) -> Element<'a, M> {
    if total_items == 0 {
        return Space::new().height(0).into();
    }

    let total_pages = total_items.div_ceil(page_size).max(1);
    let safe_page = page.clamp(1, total_pages);
    let start = (safe_page - 1) * page_size + 1;
    let end = (safe_page * page_size).min(total_items);

    let info = match lang {
        AppLanguage::De => format!("Zeige {start}–{end} von {total_items}"),
        AppLanguage::En => format!("Showing {start}–{end} of {total_items}"),
    };
    let page_label = match lang {
        AppLanguage::De => format!("Seite {safe_page} / {total_pages}"),
        AppLanguage::En => format!("Page {safe_page} / {total_pages}"),
    };

    let sizes: Vec<usize> = vec![50, 100, 250];
    let size_picker = pick_list(sizes, Some(page_size), on_page_size)
        .text_size(12)
        .padding([4, 8])
        .style(pick_list_style(tokens))
        .menu_style(menu_style(tokens));

    let nav_btn = |label: &'static str, target: usize, enabled: bool| {
        let mut b = button(text(label).size(12))
            .padding([4, 8])
            .style(secondary_button_style(tokens));
        if enabled {
            b = b.on_press(on_page(target));
        }
        b
    };

    container(
        row![
            text(info).size(12).color(tokens.text_muted),
            Space::new().width(Length::Fill),
            row![
                text(pick(lang, "Pro Seite:", "Per page:")).size(12).color(tokens.text_muted),
                size_picker,
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            row![
                nav_btn("<<", 1, safe_page > 1),
                nav_btn("<", safe_page.saturating_sub(1), safe_page > 1),
                text(page_label).size(12).font(MONO_FONT).color(tokens.text),
                nav_btn(">", (safe_page + 1).min(total_pages), safe_page < total_pages),
                nav_btn(">>", total_pages, safe_page < total_pages),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(14)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([8, 12])
    .style(card_style(tokens))
    .into()
}

/// Modal-Grundgerüst mit zentriertem Dialog über halbtransparentem Backdrop.
pub fn modal_overlay<'a, M: Clone + 'a>(
    base: Element<'a, M>,
    dialog: Element<'a, M>,
    max_width: f32,
    on_close: M,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    let backdrop = mouse_area(
        container(Space::new().width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(modal_backdrop_style(tokens)),
    )
    .on_press(on_close);

    let panel = mouse_area(
        container(dialog)
            .max_width(max_width)
            .width(Length::Fill)
            .style(modal_surface_style(tokens)),
    );

    let centered = container(panel)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(24)
        .center_x(Length::Fill)
        .center_y(Length::Fill);

    stack![base, backdrop, centered].into()
}

/// Bestätigungsdialog für destruktive oder kritische Aktionen.
pub fn confirm_dialog_overlay<'a, M: Clone + 'a>(
    base: Element<'a, M>,
    title: impl Into<String>,
    description: impl Into<String>,
    confirm_label: impl Into<String>,
    cancel_label: impl Into<String>,
    destructive: bool,
    on_confirm: M,
    on_cancel: M,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    let confirm_btn = if destructive {
        button(text(confirm_label.into()).size(12))
            .padding([6, 12])
            .style(danger_button_style(tokens))
            .on_press(on_confirm)
    } else {
        button(text(confirm_label.into()).size(12))
            .padding([6, 12])
            .style(primary_button_style(tokens))
            .on_press(on_confirm)
    };

    let cancel_btn = button(text(cancel_label.into()).size(12))
        .padding([6, 12])
        .style(secondary_button_style(tokens))
        .on_press(on_cancel.clone());

    let dialog = column![
        container(
            row![
                render_icon(
                    if destructive {
                        Icon::AlertTriangle
                    } else {
                        Icon::Info
                    },
                    16.0,
                    if destructive {
                        tokens.status_err
                    } else {
                        tokens.accent
                    },
                ),
                text(title.into()).size(14).color(tokens.text),
                Space::new().width(Length::Fill),
                button(render_icon(Icon::X, 14.0, tokens.text_muted))
                    .padding(4)
                    .style(icon_button_style(tokens))
                    .on_press(on_cancel.clone()),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([12, 16]),
        container(Space::new().width(Length::Fill).height(1)).style(divider_style(tokens)),
        container(text(description.into()).size(12).color(tokens.text_muted)).padding([14, 16]),
        container(Space::new().width(Length::Fill).height(1)).style(divider_style(tokens)),
        container(
            row![Space::new().width(Length::Fill), cancel_btn, confirm_btn]
                .spacing(8)
                .align_y(Alignment::Center),
        )
        .padding([10, 16]),
    ];

    modal_overlay(base, dialog.into(), 520.0, on_cancel, tokens)
}

/// Log- & Hinweis-Modal mit Kopieren-Button und scrollbarem Logtext.
pub fn log_modal_overlay<'a, M: Clone + 'a>(
    base: Element<'a, M>,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    log_text: impl Into<String>,
    copied: bool,
    lang: AppLanguage,
    on_copy: M,
    on_close: M,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    let copy_label = if copied {
        pick(lang, "Kopiert", "Copied")
    } else {
        pick(lang, "Kopieren", "Copy")
    };

    let dialog = column![
        container(
            row![
                column![
                    text(title.into()).size(14).color(tokens.text),
                    text(subtitle.into()).size(11).color(tokens.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                button(
                    row![
                        render_icon(
                            if copied { Icon::Check } else { Icon::Copy },
                            13.0,
                            tokens.text,
                        ),
                        text(copy_label).size(12),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([5, 10])
                .style(secondary_button_style(tokens))
                .on_press(on_copy),
                button(render_icon(Icon::X, 14.0, tokens.text_muted))
                    .padding(4)
                    .style(icon_button_style(tokens))
                    .on_press(on_close.clone()),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([12, 16]),
        container(Space::new().width(Length::Fill).height(1)).style(divider_style(tokens)),
        container(
            scrollable(
                container(
                    text(log_text.into())
                        .size(12)
                        .font(MONO_FONT)
                        .color(tokens.text),
                )
                .padding(12)
                .width(Length::Fill)
                .style(subtle_card_style(tokens)),
            )
            .height(Length::Fixed(340.0))
            .style(scrollable_style(tokens)),
        )
        .padding(16),
        container(Space::new().width(Length::Fill).height(1)).style(divider_style(tokens)),
        container(
            row![
                Space::new().width(Length::Fill),
                button(text(pick(lang, "Schließen", "Close")).size(12))
                    .padding([6, 12])
                    .style(primary_button_style(tokens))
                    .on_press(on_close.clone()),
            ]
            .align_y(Alignment::Center),
        )
        .padding([10, 16]),
    ];

    modal_overlay(base, dialog.into(), 680.0, on_close, tokens)
}

/// Changelog-Modal mit allen Releases + optionalen Release-Notes zu verfügbarem GitHub-Update.
pub fn changelog_modal_overlay<'a, M: Clone + 'a>(
    base: Element<'a, M>,
    current_version: &str,
    pending_update: Option<&'a AvailableUpdate>,
    lang: AppLanguage,
    on_close: M,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    let mut entries = Column::new().spacing(12).width(Length::Fill);

    if let Some(upd) = pending_update {
        let mut box_col = column![
            row![
                badge(
                    format!("{} v{}", pick(lang, "Verfügbar:", "Available:"), upd.version),
                    Tone::Accent,
                    tokens
                ),
                text(upd.pub_date.as_deref().unwrap_or(""))
                    .size(11)
                    .color(tokens.text_muted),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(6);

        let notes = upd.notes.trim();
        if !notes.is_empty() {
            box_col = box_col.push(text(notes.to_string()).size(12).color(tokens.text));
        }

        entries = entries.push(
            container(box_col)
                .width(Length::Fill)
                .padding(12)
                .style(banner_style_proxy(tokens, Tone::Accent)),
        );
    }

    for rel in APP_CHANGELOG {
        let mut header_row = Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(text(format!("v{}", rel.version)).size(14).font(MONO_FONT).color(tokens.text))
            .push(text(rel.date).size(11).color(tokens.text_muted));

        if rel.version == current_version {
            header_row = header_row.push(badge(
                pick(lang, "Installiert", "Installed"),
                Tone::Ok,
                tokens,
            ));
        } else if rel.is_preview {
            header_row = header_row.push(badge(
                pick(lang, "Vorschau (Lokal)", "Preview (Local)"),
                Tone::Warn,
                tokens,
            ));
        }

        let mut rel_col = Column::new()
            .spacing(8)
            .push(header_row)
            .push(text(rel.summary.get(lang)).size(12).color(tokens.text_muted));

        for sec in rel.sections {
            let (sec_label, sec_tone) = match sec.section_type {
                ChangelogSectionType::Added => (pick(lang, "Neu", "Added"), Tone::Ok),
                ChangelogSectionType::Fixed => (pick(lang, "Behoben", "Fixed"), Tone::Accent),
                ChangelogSectionType::Changed => (pick(lang, "Geändert", "Changed"), Tone::Neutral),
            };
            rel_col = rel_col.push(badge(sec_label, sec_tone, tokens));
            for item in sec.items {
                rel_col = rel_col.push(
                    row![
                        text("•").size(12).color(tokens.text_muted),
                        text(item.get(lang)).size(12).color(tokens.text),
                    ]
                    .spacing(6),
                );
            }
        }

        entries = entries.push(
            container(rel_col)
                .width(Length::Fill)
                .padding(12)
                .style(subtle_card_style(tokens)),
        );
    }

    let dialog = column![
        container(
            row![
                row![
                    render_icon(Icon::ScrollText, 16.0, tokens.accent),
                    text(pick(lang, "Was ist neu – Changelog", "What's New – Changelog"))
                        .size(14)
                        .color(tokens.text),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                Space::new().width(Length::Fill),
                button(render_icon(Icon::X, 14.0, tokens.text_muted))
                    .padding(4)
                    .style(icon_button_style(tokens))
                    .on_press(on_close.clone()),
            ]
            .align_y(Alignment::Center),
        )
        .padding([12, 16]),
        container(Space::new().width(Length::Fill).height(1)).style(divider_style(tokens)),
        container(
            scrollable(entries)
                .height(Length::Fixed(460.0))
                .style(scrollable_style(tokens)),
        )
        .padding(16),
        container(Space::new().width(Length::Fill).height(1)).style(divider_style(tokens)),
        container(
            row![
                text(format!(
                    "{}: v{current_version}",
                    pick(lang, "Aktuelle Version", "Current Version")
                ))
                .size(11)
                .color(tokens.text_muted),
                Space::new().width(Length::Fill),
                button(text(pick(lang, "Schließen", "Close")).size(12))
                    .padding([6, 12])
                    .style(primary_button_style(tokens))
                    .on_press(on_close.clone()),
            ]
            .align_y(Alignment::Center),
        )
        .padding([10, 16]),
    ];

    modal_overlay(base, dialog.into(), 700.0, on_close, tokens)
}

fn banner_style_proxy(
    tokens: PaletteTokens,
    tone: Tone,
) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let (bg, border_c, _) = tokens.tone_colors(tone);
        container::Style {
            background: Some(bg.into()),
            border: Border {
                color: border_c,
                width: 1.0,
                radius: Radius::from(6.0),
            },
            text_color: Some(tokens.text),
            ..Default::default()
        }
    }
}

/// Hilfsfunktion für Prozentanzeigen in Badges/Tooltips.
pub fn format_pct_label(value: f64, decimals: usize, lang: AppLanguage) -> String {
    let num = format_decimal(value, decimals, lang);
    match lang {
        AppLanguage::De => format!("{num} %"),
        AppLanguage::En => format!("{num}%"),
    }
}

/// Ordner einer Datei für die zweite Zeile in Tabellen (der Dateiname steht schon darüber).
pub fn parent_folder(path: &str) -> String {
    std::path::Path::new(path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| path.to_string())
}

#[cfg(test)]
mod parent_folder_tests {
    use super::parent_folder;

    #[test]
    fn shows_folder_without_file_name() {
        assert_eq!(parent_folder(r"\\NAS\data\media\Film.mkv"), r"\\NAS\data\media");
        assert_eq!(parent_folder(r"C:\Videos\a.mp4"), r"C:\Videos");
        assert_eq!(parent_folder("a.mp4"), "a.mp4");
    }
}
