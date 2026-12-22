use iced::border::Radius;
use iced::widget::{Column, Space, button, column, container, row, stack, text};
use iced::{Alignment, Border, Element, Length};

use crate::models::AppLanguage;
use crate::ui::i18n::pick;
use crate::ui::icons::{Icon, render_icon};
use crate::ui::theme::{
    PaletteTokens, RADIUS_CONTROL, chip_button_style, icon_button_style, nav_button_style,
    sidebar_style,
};
use crate::ui::widgets::{logo_mark, tooltip_wrap};

/// Breite der Leiste, damit Seiten ihren verfügbaren Platz berechnen können.
pub const SIDEBAR_WIDTH: f32 = 96.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavSection {
    Dashboard,
    Queue,
    History,
    Pipeline,
    Settings,
}

#[derive(Debug, Clone)]
pub enum SidebarMsg {
    Select(NavSection),
    ChangeLanguage(AppLanguage),
    OpenChangelog,
}

pub fn view<'a>(
    active_section: NavSection,
    version: &'a str,
    dry_run: bool,
    queue_open_count: i64,
    update_available: bool,
    language: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, SidebarMsg> {
    let nav_items: &[(NavSection, &str, Icon)] = &[
        (
            NavSection::Dashboard,
            pick(language, "Übersicht", "Overview"),
            Icon::Dashboard,
        ),
        (NavSection::Queue, pick(language, "Liste", "Queue"), Icon::ListOrdered),
        (NavSection::History, pick(language, "Verlauf", "History"), Icon::History),
        (NavSection::Pipeline, pick(language, "Ablauf", "Workflow"), Icon::Workflow),
        (NavSection::Settings, pick(language, "Optionen", "Settings"), Icon::Settings),
    ];

    let mut nav_col = Column::new().spacing(4).width(Length::Fill);
    for &(sec, label, icon) in nav_items {
        let is_active = sec == active_section;
        let icon_color = if is_active { tokens.accent } else { tokens.text_muted };

        // Zähler bzw. Update-Punkt sitzen rechts oben am Symbol.
        let marker: Option<Element<'a, SidebarMsg>> = match sec {
            NavSection::Queue if queue_open_count > 0 => Some(
                container(
                    text(if queue_open_count > 999 {
                        "999+".to_string()
                    } else {
                        queue_open_count.to_string()
                    })
                    .size(11)
                    .color(tokens.text),
                )
                .padding([0, 5])
                .style(move |_| container::Style {
                    background: Some(tokens.surface_pressed.into()),
                    border: Border {
                        radius: Radius::from(8.0),
                        ..Border::default()
                    },
                    ..Default::default()
                })
                .into(),
            ),
            NavSection::Settings if update_available => Some(
                container(Space::new().width(8).height(8))
                    .style(move |_| container::Style {
                        background: Some(tokens.accent.into()),
                        border: Border {
                            radius: Radius::from(4.0),
                            ..Border::default()
                        },
                        ..Default::default()
                    })
                    .into(),
            ),
            _ => None,
        };

        let content = column![
            render_icon(icon, 20.0, icon_color),
            text(label).size(12).color(if is_active { tokens.accent } else { tokens.text_muted }),
        ]
        .spacing(6)
        .width(Length::Fill)
        .align_x(Alignment::Center);

        let btn = button(content)
            .width(Length::Fill)
            .padding([11, 4])
            .style(nav_button_style(tokens, is_active))
            .on_press(SidebarMsg::Select(sec));

        nav_col = nav_col.push(match marker {
            Some(marker) => Element::from(stack![
                btn,
                container(marker)
                    .width(Length::Fill)
                    .align_x(Alignment::End)
                    .padding([6, 8]),
            ]),
            None => btn.into(),
        });
    }

    let lang_btn = |label: &'static str, value: AppLanguage| {
        button(text(label).size(12))
            .padding([4, 7])
            .style(chip_button_style(tokens, language == value))
            .on_press(SidebarMsg::ChangeLanguage(value))
    };

    let (mode_icon, mode_color, mode_label, mode_tip) = if dry_run {
        (
            Icon::ShieldCheck,
            tokens.status_ok,
            pick(language, "Testmodus", "Dry run"),
            pick(
                language,
                "Testmodus: Originale bleiben unberührt.",
                "Dry-run mode: originals stay untouched.",
            ),
        )
    } else {
        (
            Icon::ShieldAlert,
            tokens.status_warn,
            pick(language, "Ersetzen", "Replace"),
            pick(
                language,
                "Ersetzen aktiv: Nach erfolgreicher Prüfung wird das Original gelöscht.",
                "Replace mode: the original is deleted after successful verification.",
            ),
        )
    };
    let mode = tooltip_wrap(
        column![
            render_icon(mode_icon, 18.0, mode_color),
            text(mode_label).size(12).color(mode_color),
        ]
        .spacing(4)
        .width(Length::Fill)
        .align_x(Alignment::Center),
        mode_tip,
        tokens,
    );

    let changelog = tooltip_wrap(
        button(text(format!("v{version}")).size(12))
            .padding([4, 8])
            .style(icon_button_style(tokens))
            .on_press(SidebarMsg::OpenChangelog),
        pick(language, "Was ist neu?", "What's new?"),
        tokens,
    );

    container(
        column![
            container(logo_mark(38.0, tokens))
                .width(Length::Fill)
                .align_x(Alignment::Center)
                .padding(iced::Padding::ZERO.top(4).bottom(12)),
            nav_col,
            Space::new().height(Length::Fill),
            mode,
            row![lang_btn("DE", AppLanguage::De), lang_btn("EN", AppLanguage::En)].spacing(4),
            changelog,
        ]
        .spacing(12)
        .align_x(Alignment::Center)
        .height(Length::Fill),
    )
    .width(Length::Fixed(SIDEBAR_WIDTH))
    .height(Length::Fill)
    .padding([14, 10])
    .style(sidebar_style(tokens))
    .into()
}

/// Radius der Navigationsknöpfe, passend zu den übrigen Bedienelementen.
pub const NAV_RADIUS: f32 = RADIUS_CONTROL;
