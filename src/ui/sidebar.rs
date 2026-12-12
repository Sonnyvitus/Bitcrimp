use iced::border::Radius;
use iced::widget::{Column, Space, button, column, container, row, text};
use iced::{Alignment, Border, Element, Length};

use crate::models::{AppLanguage, SchedulerState};
use crate::ui::i18n::{format_scheduler_state, pick};
use crate::ui::icons::{Icon, render_icon};
use crate::ui::theme::{
    MONO_FONT, PaletteTokens, Tone, badge_style, chip_button_style, divider_style,
    icon_button_style, nav_button_style, sidebar_style,
};
use crate::ui::widgets::tooltip_wrap;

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
    scheduler_state: SchedulerState,
    update_available: bool,
    language: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, SidebarMsg> {
    let header = container(
        row![
            column![
                text("Bitcrimp").size(15).color(tokens.text),
                text(format!(
                    "v{version} · {}",
                    format_scheduler_state(scheduler_state, language)
                ))
                .size(11)
                .font(MONO_FONT)
                .color(tokens.text_muted),
            ]
            .spacing(2)
            .width(Length::Fill),
            tooltip_wrap(
                button(render_icon(Icon::ScrollText, 14.0, tokens.text_muted))
                    .padding(5)
                    .style(icon_button_style(tokens))
                    .on_press(SidebarMsg::OpenChangelog),
                pick(
                    language,
                    "Changelog / Was ist neu anzeigen",
                    "Show changelog / What's new"
                ),
                tokens,
            ),
        ]
        .align_y(Alignment::Center)
        .spacing(6),
    )
    .padding([12, 14]);

    let nav_items: &[(NavSection, &str, Icon)] = &[
        (NavSection::Dashboard, "Dashboard", Icon::Activity),
        (
            NavSection::Queue,
            pick(language, "Warteschlange", "Queue"),
            Icon::ListOrdered,
        ),
        (
            NavSection::History,
            pick(language, "Verlauf & Statistik", "History & Stats"),
            Icon::History,
        ),
        (
            NavSection::Pipeline,
            pick(language, "Ablauf & Logik", "Workflow & Logic"),
            Icon::Workflow,
        ),
        (
            NavSection::Settings,
            pick(language, "Einstellungen & Updates", "Settings & Updates"),
            Icon::Settings,
        ),
    ];

    let mut nav_col = Column::new().spacing(3).padding(8);
    for &(sec, label, icon) in nav_items {
        let is_active = sec == active_section;
        let icon_color = if is_active {
            tokens.accent
        } else {
            tokens.text_muted
        };

        let mut content = row![
            render_icon(icon, 15.0, icon_color),
            text(label).size(13),
            Space::new().width(Length::Fill),
        ]
        .spacing(9)
        .align_y(Alignment::Center);

        if sec == NavSection::Queue && queue_open_count > 0 {
            content = content.push(
                container(
                    text(queue_open_count.to_string())
                        .size(10)
                        .font(MONO_FONT)
                        .color(tokens.text_muted),
                )
                .padding([2, 6])
                .style(badge_style(tokens, Tone::Neutral)),
            );
        }

        if sec == NavSection::Settings && update_available {
            content = content.push(
                container(Space::new().width(7).height(7)).style(move |_| container::Style {
                    background: Some(tokens.accent.into()),
                    border: Border {
                        color: tokens.accent,
                        width: 0.0,
                        radius: Radius::from(4.0),
                    },
                    ..Default::default()
                }),
            );
        }

        let btn = button(content)
            .width(Length::Fill)
            .padding([8, 10])
            .style(nav_button_style(tokens, is_active))
            .on_press(SidebarMsg::Select(sec));

        nav_col = nav_col.push(btn);
    }

    let lang_switch = row![
        text(pick(language, "Sprache", "Language"))
            .size(11)
            .color(tokens.text_muted),
        Space::new().width(Length::Fill),
        row![
            button(text("DE").size(11))
                .padding([3, 8])
                .style(chip_button_style(tokens, language == AppLanguage::De))
                .on_press(SidebarMsg::ChangeLanguage(AppLanguage::De)),
            button(text("EN").size(11))
                .padding([3, 8])
                .style(chip_button_style(tokens, language == AppLanguage::En))
                .on_press(SidebarMsg::ChangeLanguage(AppLanguage::En)),
        ]
        .spacing(4),
    ]
    .align_y(Alignment::Center);

    let (sec_icon, sec_color, sec_title, sec_sub, sec_tone) = if dry_run {
        (
            Icon::ShieldCheck,
            tokens.status_warn,
            pick(language, "Testmodus aktiv", "Dry-Run active"),
            pick(language, "Originale bleiben unberührt", "Originals stay untouched"),
            Tone::Warn,
        )
    } else {
        (
            Icon::ShieldAlert,
            tokens.status_ok,
            pick(language, "Ersetzen aktiv", "Replace active"),
            pick(language, "Originale werden ersetzt", "Originals will be replaced"),
            Tone::Ok,
        )
    };

    let safety_card = container(
        row![
            render_icon(sec_icon, 16.0, sec_color),
            column![
                text(sec_title).size(12).color(sec_color),
                text(sec_sub).size(11).color(tokens.text_muted),
            ]
            .spacing(2),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([8, 10])
    .style(badge_style(tokens, sec_tone));

    let footer = container(column![lang_switch, safety_card].spacing(10)).padding(12);

    container(
        column![
            header,
            container(Space::new().width(Length::Fill).height(1)).style(divider_style(tokens)),
            nav_col,
            Space::new().height(Length::Fill),
            container(Space::new().width(Length::Fill).height(1)).style(divider_style(tokens)),
            footer,
        ]
        .height(Length::Fill),
    )
    .width(Length::Fixed(226.0))
    .height(Length::Fill)
    .style(sidebar_style(tokens))
    .into()
}
