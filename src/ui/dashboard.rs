use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, Space, button, column, container, row, text};
use iced::{Alignment, Color, Element, Length};

use crate::media::format_cq;
use crate::models::{
    ActiveWorkerSnapshot, AppLanguage, DashboardSummary, HistoryStatus, JobHistoryEntry,
    QueueStatus, SchedulerSnapshot, SchedulerState, StagingLocation,
};
use crate::ui::charts::{
    OutcomeCounts, SavingsChartMode, TelemetryChartMode, TelemetryHistory, mini_gauge,
    outcome_donut, savings_chart, telemetry_chart,
};
use crate::ui::i18n::{
    format_decimal, format_eta, format_gb_u64, format_scheduler_state, format_size_short,
    format_step_label, format_timestamp, pick,
};
use crate::ui::icons::{Icon, render_icon};
use crate::ui::theme::{
    PaletteTokens, STRONG_FONT, TEXT_BODY, TEXT_FIGURE, TEXT_SMALL, TEXT_TITLE, Tone,
    banner_style, card_style, danger_button_style, highlight_card_style, icon_button_style,
    on_highlight_button_style, primary_button_style, secondary_button_style, subtle_card_style,
};
use crate::ui::widgets::{
    action_button, color_dot, divider, equal_row, heading, page_header, pill, progress_bar,
    segments, tooltip_wrap,
};
use crate::updater::AvailableUpdate;

#[derive(Debug, Clone)]
pub enum DashboardMsg {
    Start,
    Pause,
    StopAfterCurrent,
    RequestAbort,
    InstallUpdate,
    OpenChangelog,
    DismissUpdateBanner,
    OpenQueue,
    OpenHistory,
    SetTelemetryMode(TelemetryChartMode),
    SetSavingsMode(SavingsChartMode),
}

const WORKER_STAGES: &[(QueueStatus, &str, &str)] = &[
    (QueueStatus::Staging, "Holen", "Fetch"),
    (QueueStatus::Analyzing, "Analyse", "Analyze"),
    (QueueStatus::Encoding, "Kodieren", "Encode"),
    (QueueStatus::Verifying, "Prüfen", "Verify"),
    (QueueStatus::CopyingBack, "Speichern", "Save"),
];

/// Ab dieser Inhaltsbreite stehen Arbeit, Diagramm und Ergebnis nebeneinander.
const WIDE_LAYOUT: f32 = 1120.0;
/// Mindesthöhe der Kartenreihe mit dem Diagramm.
const CHART_ROW_HEIGHT: f32 = 380.0;

fn worker_stage_index(step: QueueStatus) -> usize {
    WORKER_STAGES
        .iter()
        .position(|(k, _, _)| *k == step)
        .unwrap_or(0)
}

pub struct DashboardData<'a> {
    pub summary: Option<&'a DashboardSummary>,
    pub scheduler: &'a SchedulerSnapshot,
    pub history: &'a [JobHistoryEntry],
    pub telemetry: &'a TelemetryHistory,
    pub telemetry_mode: TelemetryChartMode,
    pub savings_mode: SavingsChartMode,
    pub pending_update: Option<&'a AvailableUpdate>,
    pub installing_update: bool,
    pub update_progress_pct: Option<f32>,
    pub update_install_error: Option<&'a str>,
    pub update_banner_dismissed: bool,
    pub anim_phase: f32,
    /// Breite des Inhaltsbereichs ohne Seitenleiste und Ränder.
    pub width: f32,
}

pub fn view<'a>(
    data: DashboardData<'a>,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, DashboardMsg> {
    let mut root = Column::new()
        .spacing(14)
        .push(header(&data, lang, tokens));
    if let Some(banner) = pause_banner(data.scheduler, lang, tokens) {
        root = root.push(banner);
    }
    if let Some(banner) = update_banner(&data, lang, tokens) {
        root = root.push(banner);
    }
    root = root.push(figures(&data, lang, tokens));

    let workers = data.scheduler.active_workers.len();
    let chart = savings_card(&data, lang, tokens);
    let outcome = outcome_card(&data, lang, tokens);
    // Neben der hohen Ergebnis-Karte ist im schmalen Fenster Platz für mehr Zeilen.
    let recent_rows = if workers > 2 || data.width >= WIDE_LAYOUT { 4 } else { 8 };
    let recent = recent_card(data.history, recent_rows, lang, tokens);
    let callout = queue_callout(&data, lang, tokens);
    let hardware = hardware_card(&data, lang, tokens);

    if workers > 2 {
        // Viele parallele Videos bekommen eine eigene Reihe, sonst würde die Spalte endlos lang.
        root = root
            .push(work_card(&data, 2, lang, tokens))
            .push(equal_row(CHART_ROW_HEIGHT, vec![(chart, 2), (outcome, 1)]))
            .push(equal_row(0.0, vec![(callout, 1), (recent, 2)]))
            .push(hardware);
    } else if data.width >= WIDE_LAYOUT {
        root = root
            .push(equal_row(
                CHART_ROW_HEIGHT,
                vec![
                    (work_card(&data, 1, lang, tokens), 27),
                    (chart, 47),
                    (outcome, 24),
                ],
            ))
            .push(equal_row(0.0, vec![(callout, 27), (recent, 71)]))
            .push(hardware);
    } else {
        root = root
            .push(equal_row(
                CHART_ROW_HEIGHT,
                vec![(work_card(&data, 1, lang, tokens), 2), (chart, 3)],
            ))
            .push(equal_row(0.0, vec![(outcome, 2), (recent, 3)]))
            .push(callout)
            .push(hardware);
    }
    root.into()
}

fn header<'a>(
    data: &DashboardData<'a>,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, DashboardMsg> {
    let scheduler = data.scheduler;
    let state = scheduler.state;
    let dry_run = data.summary.map(|s| s.dry_run).unwrap_or(true);
    let can_start = matches!(
        state,
        SchedulerState::Idle | SchedulerState::Paused | SchedulerState::StoppingAfterCurrent
    );
    let can_pause = state == SchedulerState::Running;
    let can_stop = matches!(state, SchedulerState::Running | SchedulerState::Paused);
    let can_abort = state != SchedulerState::Idle
        && state != SchedulerState::ShuttingDown
        && (!scheduler.active_workers.is_empty()
            || matches!(state, SchedulerState::Running | SchedulerState::Paused));

    let (mode_text, mode_color) = if dry_run {
        (
            pick(lang, "Testmodus, Originale bleiben erhalten", "Dry run, originals are kept"),
            tokens.status_ok,
        )
    } else {
        (
            pick(lang, "Ersetzen aktiv", "Replace mode active"),
            tokens.status_warn,
        )
    };
    let mut buttons = Row::new().spacing(8).align_y(Alignment::Center);
    if can_abort {
        buttons = buttons.push(tooltip_wrap(
            button(render_icon(Icon::OctagonX, 16.0, tokens.status_err))
                .padding([9, 11])
                .style(danger_button_style(tokens))
                .on_press(DashboardMsg::RequestAbort),
            pick(lang, "Laufende Videos sofort abbrechen", "Abort running videos immediately"),
            tokens,
        ));
    }
    if can_stop {
        buttons = buttons.push(
            action_button(
                Icon::Square,
                pick(lang, "Nach diesem Video stoppen", "Stop after this video"),
                tokens.text,
            )
            .style(secondary_button_style(tokens))
            .on_press(DashboardMsg::StopAfterCurrent),
        );
    }
    // Ein Hauptknopf, der zeigt, was gerade sinnvoll ist.
    let main = if can_pause {
        action_button(Icon::Pause, "Pause", tokens.accent_fg).on_press(DashboardMsg::Pause)
    } else {
        let label = if state == SchedulerState::Idle {
            "Start"
        } else {
            pick(lang, "Fortsetzen", "Resume")
        };
        action_button(Icon::Play, label, tokens.accent_fg)
            .on_press_maybe(can_start.then_some(DashboardMsg::Start))
    };
    buttons = buttons.push(main.style(primary_button_style(tokens)));

    page_header(
        pick(lang, "Übersicht", "Overview"),
        row![
                text(format_scheduler_state(state, lang))
                    .size(TEXT_BODY)
                    .color(tokens.text_muted),
                text("·").size(TEXT_BODY).color(tokens.text_muted),
                text(mode_text).size(TEXT_BODY).color(mode_color),
        ]
        .spacing(6),
        buttons,
        tokens,
    )
}

/// Automatische Pause, z. B. bei getrenntem Netzlaufwerk.
fn pause_banner<'a>(
    scheduler: &'a SchedulerSnapshot,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Option<Element<'a, DashboardMsg>> {
    let reason = scheduler.pause_reason.as_ref()?;
    Some(
        container(
            row![
                render_icon(Icon::AlertTriangle, 18.0, tokens.status_warn),
                column![
                    text(pick(
                        lang,
                        "Verarbeitung automatisch pausiert",
                        "Processing automatically paused"
                    ))
                    .size(TEXT_BODY)
                    .color(tokens.status_warn),
                    text(reason.as_str()).size(TEXT_BODY).color(tokens.text),
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([12, 16])
        .style(banner_style(tokens, Tone::Warn))
        .into(),
    )
}

fn update_banner<'a>(
    data: &DashboardData<'a>,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Option<Element<'a, DashboardMsg>> {
    let upd = data.pending_update.filter(|_| !data.update_banner_dismissed)?;
    let install_text = if data.installing_update {
        match (data.update_progress_pct, lang) {
            (Some(pct), AppLanguage::De) => format!("Installiere ({pct:.0} %)..."),
            (Some(pct), AppLanguage::En) => format!("Installing ({pct:.0}%)..."),
            (None, _) => pick(lang, "Installiere...", "Installing...").to_string(),
        }
    } else if data.update_install_error.is_some() {
        pick(lang, "Erneut versuchen", "Retry Update").to_string()
    } else {
        pick(lang, "Jetzt aktualisieren", "Update Now").to_string()
    };

    let mut text_col = column![
        text(format!(
            "{} v{}",
            pick(lang, "Update verfügbar:", "Update available:"),
            upd.version
        ))
        .size(TEXT_BODY)
        .color(tokens.accent),
        text(pick(
            lang,
            "Eine neue Version von Bitcrimp steht auf GitHub bereit.",
            "A new version of Bitcrimp is ready on GitHub."
        ))
        .size(TEXT_BODY)
        .color(tokens.text_muted),
    ]
    .spacing(2)
    .width(Length::Fill);
    if let Some(err) = data.update_install_error {
        text_col = text_col.push(text(err).size(TEXT_SMALL).color(tokens.status_err));
    }

    Some(
        container(
            row![
                render_icon(Icon::Download, 18.0, tokens.accent),
                text_col,
                action_button(
                    Icon::ScrollText,
                    pick(lang, "Was ist neu?", "What's New"),
                    tokens.text
                )
                .style(secondary_button_style(tokens))
                .on_press(DashboardMsg::OpenChangelog),
                action_button(Icon::Download, install_text, tokens.accent_fg)
                    .style(primary_button_style(tokens))
                    .on_press_maybe(
                        (!data.installing_update).then_some(DashboardMsg::InstallUpdate)
                    ),
                tooltip_wrap(
                    button(render_icon(Icon::X, 14.0, tokens.text_muted))
                        .padding(6)
                        .style(icon_button_style(tokens))
                        .on_press(DashboardMsg::DismissUpdateBanner),
                    pick(lang, "Hinweis ausblenden", "Dismiss notification"),
                    tokens,
                ),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([12, 16])
        .style(banner_style(tokens, Tone::Accent))
        .into(),
    )
}

fn savings_ratio(data: &DashboardData<'_>) -> Option<f64> {
    data.summary
        .filter(|s| s.total_old_bytes > 0)
        .map(|s| s.total_saved_bytes.max(0) as f64 / s.total_old_bytes as f64)
}

/// Vier Kennzahlen, jede mit einer Zusatzangabe daneben.
fn figures<'a>(
    data: &DashboardData<'a>,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, DashboardMsg> {
    let scheduler = data.scheduler;
    let pct = |v: f64, d: usize| match lang {
        AppLanguage::De => format!("{} %", format_decimal(v, d, lang)),
        AppLanguage::En => format!("{}%", format_decimal(v, d, lang)),
    };

    let saved_label = match data.summary.and_then(|s| s.stats_reset_at.as_deref()) {
        Some(ts) => format!(
            "{} {}",
            pick(lang, "Eingespart seit", "Saved since"),
            format_timestamp(ts, lang).chars().take(10).collect::<String>()
        ),
        None => pick(lang, "Eingespart gesamt", "Total saved").to_string(),
    };
    let saved = figure(
        Icon::HardDrive,
        saved_label,
        format_size_short(data.summary.map(|s| s.total_saved_bytes).unwrap_or(0), lang),
        savings_ratio(data).map(|r| (format!("−{}", pct(r * 100.0, 0)), Tone::Accent)),
        tokens,
    );

    let open = data.summary.map(|s| s.pending_count + s.active_count).unwrap_or(0);
    let remaining = scheduler
        .estimated_remaining_secs
        .filter(|_| open > 0)
        .map(|secs| {
            (
                format!(
                    "{} {}",
                    pick(lang, "noch", "ETA"),
                    format_eta(Some(secs as i64), lang)
                ),
                Tone::Accent,
            )
        });
    let queue = figure(
        Icon::ListOrdered,
        pick(lang, "Noch offen", "Still open").to_string(),
        match (open, lang) {
            (1, AppLanguage::De) => "1 Video".to_string(),
            (1, AppLanguage::En) => "1 video".to_string(),
            (n, _) => format!(
                "{} {}",
                format_decimal(n as f64, 0, lang),
                pick(lang, "Videos", "videos")
            ),
        },
        remaining,
        tokens,
    );

    let speed = figure(
        Icon::Activity,
        pick(lang, "Tempo", "Speed").to_string(),
        match lang {
            AppLanguage::De => format!("{} Bilder/s", format_decimal(scheduler.total_fps, 0, lang)),
            AppLanguage::En => format!("{} fps", format_decimal(scheduler.total_fps, 0, lang)),
        },
        (scheduler.files_per_hour > 0.0).then(|| {
            let n = format_decimal(scheduler.files_per_hour, 1, lang);
            (
                match lang {
                    AppLanguage::De => format!("{n} Videos/Std."),
                    AppLanguage::En => format!("{n} videos/hr"),
                },
                Tone::Accent,
            )
        }),
        tokens,
    );

    let hw = &scheduler.hardware;
    let gpu = figure(
        Icon::Cpu,
        pick(lang, "Grafikkarte", "Graphics card").to_string(),
        hw.gpu_encode_pct.map(|v| pct(v, 0)).unwrap_or_else(|| "—".to_string()),
        hw.gpu_temp_c.map(|t| {
            (
                format!("{t} °C"),
                if t >= 80 { Tone::Warn } else { Tone::Accent },
            )
        }),
        tokens,
    );

    equal_row(0.0, vec![(saved, 1), (queue, 1), (speed, 1), (gpu, 1)])
}

fn figure<'a>(
    icon: Icon,
    label: String,
    value: String,
    note: Option<(String, Tone)>,
    tokens: PaletteTokens,
) -> Element<'a, DashboardMsg> {
    let mut values = row![text(value).size(TEXT_FIGURE).font(STRONG_FONT).color(tokens.text)]
        .spacing(10)
        .align_y(Alignment::Center);
    if let Some((note, tone)) = note {
        values = values.push(pill(note, tone, tokens));
    }
    container(
        column![
            row![
                render_icon(icon, 15.0, tokens.text_muted),
                text(label).size(TEXT_BODY).color(tokens.text_muted),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            values.wrap(),
        ]
        .spacing(8),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding([14, 16])
    .style(card_style(tokens))
    .into()
}

/// Dateiname in einer Zeile. Was nicht passt, wird abgeschnitten statt über die Nachbarn zu laufen.
fn one_line<'a>(name: &'a str, tokens: PaletteTokens) -> Element<'a, DashboardMsg> {
    container(
        text(name)
            .size(TEXT_BODY)
            .color(tokens.text)
            .wrapping(Wrapping::None),
    )
    .width(Length::Fill)
    .clip(true)
    .into()
}

/// Kartentitel, so hoch wie eine Karte mit Umschalter daneben. So stehen alle Titel auf einer Linie.
fn card_head<'a>(title: &'a str, tokens: PaletteTokens) -> Element<'a, DashboardMsg> {
    container(heading(title, tokens)).center_y(39).into()
}

fn work_card<'a>(
    data: &DashboardData<'a>,
    columns: usize,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, DashboardMsg> {
    let mut body = Column::new()
        .spacing(10)
        .push(card_head(pick(lang, "In Arbeit", "In progress"), tokens));

    if data.scheduler.active_workers.is_empty() {
        let hint = if data.summary.is_some_and(|s| s.pending_count > 0) {
            pick(
                lang,
                "Gerade läuft nichts. Mit „Start“ geht es los.",
                "Nothing is running. Press \"Start\" to begin.",
            )
        } else {
            pick(
                lang,
                "Gerade läuft nichts. Füge unter „Liste“ Videos hinzu.",
                "Nothing is running. Add videos in \"Queue\".",
            )
        };
        body = body.push(
            container(text(hint).size(TEXT_BODY).color(tokens.text_muted))
                .width(Length::Fill)
                .padding(14)
                .style(subtle_card_style(tokens)),
        );
    }
    for pair in data.scheduler.active_workers.chunks(columns.max(1)) {
        let mut line: Vec<_> = pair
            .iter()
            .map(|worker| (worker_card(worker, data.anim_phase, lang, tokens), 1))
            .collect();
        while line.len() < columns {
            line.push((Space::new().into(), 1));
        }
        body = body.push(equal_row(0.0, line));
    }

    let next = data.summary.map(|s| s.next_files.as_slice()).unwrap_or_default();
    if !next.is_empty() {
        let mut list = Column::new().spacing(0);
        for (name, bytes) in next.iter().take(3) {
            list = list
                .push(divider(tokens))
                .push(
                    row![
                        one_line(name, tokens),
                        text(format_gb_u64((*bytes).max(0) as u64, lang))
                            .size(TEXT_BODY)
                            .color(tokens.text_muted)
                            .wrapping(Wrapping::None),
                    ]
                    .spacing(10)
                    .padding([8, 2]),
                );
        }
        body = body.push(
            column![
                container(
                    text(pick(lang, "Als Nächstes", "Up next"))
                        .size(TEXT_BODY)
                        .color(tokens.text_muted)
                )
                .padding(iced::Padding::ZERO.top(4).bottom(6)),
                list,
            ]
            .spacing(0),
        );
    }

    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(16)
        .style(card_style(tokens))
        .into()
}

fn worker_card<'a>(
    w: &'a ActiveWorkerSnapshot,
    anim_phase: f32,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, DashboardMsg> {
    let active_idx = worker_stage_index(w.step);
    let total_pct = w.progress_pct.clamp(0.0, 100.0) as f32;
    let stage_pct = w.stage_progress_pct.map(|p| p.clamp(0.0, 100.0) as f32);

    let mut title = row![
        text(&w.file_name)
            .size(TEXT_BODY)
            .color(tokens.text)
            .width(Length::Fill)
            .wrapping(Wrapping::WordOrGlyph),
    ]
    .spacing(8);
    if let (Some(width), Some(height)) = (w.width, w.height)
        && let Some(name) = crate::media::resolution::label(width, height)
    {
        title = title.push(tooltip_wrap(
            text(name).size(TEXT_SMALL).color(tokens.text_muted),
            format!("{width}×{height}"),
            tokens,
        ));
    }
    if let Some(loc) = w.staging_location {
        let (label, tip) = match loc {
            StagingLocation::Ram => (
                "RAM",
                pick(
                    lang,
                    "Verarbeitung direkt im Arbeitsspeicher, die SSD wird geschont",
                    "Processing directly in memory, easy on the SSD",
                ),
            ),
            StagingLocation::Ssd => (
                "SSD",
                pick(
                    lang,
                    "Temporäre Arbeitskopie auf der SSD",
                    "Temporary working copy on SSD",
                ),
            ),
        };
        title = title.push(tooltip_wrap(
            text(label).size(TEXT_SMALL).color(tokens.text_muted),
            tip,
            tokens,
        ));
    }

    // Fünf Abschnitte: fertig, laufend (mit eigenem Fortschritt), offen.
    let mut stages = Row::new().spacing(4).width(Length::Fill);
    for (idx, &(_, de, en)) in WORKER_STAGES.iter().enumerate() {
        let pct = match idx.cmp(&active_idx) {
            std::cmp::Ordering::Less => Some(100.0),
            std::cmp::Ordering::Equal => stage_pct,
            std::cmp::Ordering::Greater => Some(0.0),
        };
        stages = stages.push(
            container(tooltip_wrap(
                container(progress_bar(
                    pct,
                    anim_phase,
                    6.0,
                    tokens.accent,
                    tokens.surface_pressed,
                ))
                .padding([3, 0]),
                format!("{}. {}", idx + 1, pick(lang, de, en)),
                tokens,
            ))
            .width(Length::Fill),
        );
    }

    let rest = match w.eta_secs {
        Some(_) => format!(
            "{} · {} {}",
            format_step_label(w.step, lang),
            pick(lang, "noch", "ETA"),
            format_eta(w.eta_secs, lang)
        ),
        None => format_step_label(w.step, lang).to_string(),
    };

    let mut facts: Vec<String> = Vec::new();
    if let Some(cq) = w.determined_cq {
        facts.push(format!("CQ {}", format_cq(cq, lang)));
    }
    if let Some(fps) = w.fps.filter(|f| *f > 0.0) {
        facts.push(match lang {
            AppLanguage::De => format!("{} Bilder/s", format_decimal(fps, 0, lang)),
            AppLanguage::En => format!("{} fps", format_decimal(fps, 0, lang)),
        });
    }
    match &w.stage_detail {
        Some(detail) => facts.push(detail.clone()),
        None => facts.push(format!(
            "{} {} {}",
            pick(lang, "Ziel", "Target"),
            w.quality_metric.to_uppercase(),
            format_decimal(w.quality_target, 1, lang)
        )),
    }

    let body = column![
        title,
        row![
            text(match lang {
                AppLanguage::De => format!("{total_pct:.0} %"),
                AppLanguage::En => format!("{total_pct:.0}%"),
            })
            .size(TEXT_TITLE)
            .font(STRONG_FONT)
            .color(tokens.text),
            Space::new().width(Length::Fill),
            text(rest).size(TEXT_SMALL).color(tokens.text_muted),
        ]
        .align_y(Alignment::Center),
        stages,
        text(facts.join(" · ")).size(TEXT_SMALL).color(tokens.text_muted),
    ]
    .spacing(6);

    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(14)
        .style(subtle_card_style(tokens))
        .into()
}

fn savings_card<'a>(
    data: &DashboardData<'a>,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, DashboardMsg> {
    let mode = data.savings_mode;
    let title = match mode {
        SavingsChartMode::Days => pick(lang, "Eingespart je Tag", "Saved per day"),
        SavingsChartMode::Weeks => pick(lang, "Eingespart je Woche", "Saved per week"),
        SavingsChartMode::Months => pick(lang, "Eingespart je Monat", "Saved per month"),
        SavingsChartMode::PerVideo => pick(lang, "Ersparnis je Video", "Savings per video"),
    };
    container(
        column![
            row![
                container(heading(title, tokens)).width(Length::Fill),
                segments(
                    vec![
                        (SavingsChartMode::Days, pick(lang, "Tage", "Days").to_string()),
                        (SavingsChartMode::Weeks, pick(lang, "Wochen", "Weeks").to_string()),
                        (SavingsChartMode::Months, pick(lang, "Monate", "Months").to_string()),
                        (SavingsChartMode::PerVideo, pick(lang, "Videos", "Videos").to_string()),
                    ],
                    mode,
                    DashboardMsg::SetSavingsMode,
                    tokens,
                ),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            savings_chart(data.history, mode, lang, tokens),
        ]
        .spacing(12),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(16)
    .style(card_style(tokens))
    .into()
}

fn outcome_card<'a>(
    data: &DashboardData<'a>,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, DashboardMsg> {
    let counts = OutcomeCounts::from_summary(data.summary);
    let mut legend = Column::new().width(Length::Fill);
    for (label, count, color) in counts.parts(lang, tokens) {
        legend = legend.push(divider(tokens)).push(
            row![
                color_dot(color),
                text(label)
                    .size(TEXT_BODY)
                    .color(tokens.text)
                    .width(Length::Fill),
                text(format_decimal(count as f64, 0, lang))
                    .size(TEXT_BODY)
                    .color(tokens.text),
            ]
            .spacing(10)
            .padding([9, 2])
            .align_y(Alignment::Center),
        );
    }
    container(
        column![
            card_head(pick(lang, "Ergebnis", "Results"), tokens),
            container(outcome_donut(counts, lang, tokens))
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill),
            legend,
        ]
        .spacing(16),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(16)
    .style(card_style(tokens))
    .into()
}

/// Die eine hervorgehobene Karte: was als Nächstes zu tun ist.
fn queue_callout<'a>(
    data: &DashboardData<'a>,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, DashboardMsg> {
    let pending = data.summary.map(|s| s.pending_count).unwrap_or(0);
    let count = format_decimal(pending as f64, 0, lang);
    let saving = savings_ratio(data)
        .zip(data.summary)
        .map(|(ratio, s)| (s.pending_bytes as f64 * ratio) as i64)
        .filter(|bytes| *bytes > 1 << 30)
        .map(|bytes| format_size_short(bytes, lang));
    let message = match (pending, saving, lang) {
        (0, _, AppLanguage::De) => "Die Liste ist leer. Füge einen Ordner mit Videos hinzu.".into(),
        (0, _, AppLanguage::En) => "The queue is empty. Add a folder with videos.".into(),
        (1, _, AppLanguage::De) => "Ein Video wartet.".into(),
        (1, _, AppLanguage::En) => "One video is waiting.".into(),
        (_, Some(size), AppLanguage::De) => {
            let size = size.replace(' ', "\u{a0}");
            format!("{count} Videos warten. Fertig wären das etwa {size} weniger.")
        }
        (_, Some(size), AppLanguage::En) => {
            let size = size.replace(' ', "\u{a0}");
            format!("{count} videos are waiting. They could free up about {size}.")
        }
        (_, None, AppLanguage::De) => format!("{count} Videos warten."),
        (_, None, AppLanguage::En) => format!("{count} videos are waiting."),
    };
    let action = if pending == 0 {
        pick(lang, "Videos hinzufügen", "Add videos")
    } else {
        pick(lang, "Liste öffnen", "Open queue")
    };
    let message = text(message).size(18).font(STRONG_FONT).color(tokens.accent_fg);
    let open = button(text(action).size(TEXT_BODY))
        .padding([9, 14])
        .style(on_highlight_button_style(tokens))
        .on_press(DashboardMsg::OpenQueue);
    let beside_table = data.width >= WIDE_LAYOUT || data.scheduler.active_workers.len() > 2;
    let content: Element<'a, DashboardMsg> = if beside_table {
        column![message, Space::new().height(Length::Fill), open]
            .spacing(14)
            .into()
    } else {
        row![message.width(Length::Fill), open]
            .spacing(14)
            .align_y(Alignment::Center)
            .into()
    };
    container(content)
        .width(Length::Fill)
        .height(if beside_table { Length::Fill } else { Length::Shrink })
        .padding(18)
        .style(highlight_card_style(tokens))
        .into()
}

fn recent_card<'a>(
    history: &'a [JobHistoryEntry],
    max_rows: usize,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, DashboardMsg> {
    let cell = |value: String, color: Color, width: f32| {
        text(value)
            .size(TEXT_BODY)
            .color(color)
            .width(Length::Fixed(width))
            .align_x(iced::alignment::Horizontal::Right)
            .wrapping(Wrapping::None)
    };
    let mut table = Column::new().push(
        row![
            container(heading(pick(lang, "Zuletzt fertig", "Recently finished"), tokens))
                .width(Length::Fill),
            button(text(pick(lang, "Zum Verlauf", "Open history")).size(TEXT_BODY))
                .padding([4, 0])
                .style(crate::ui::theme::link_button_style(tokens))
                .on_press(DashboardMsg::OpenHistory),
        ]
        .align_y(Alignment::Center)
        .padding(iced::Padding::from([12, 16]).bottom(10)),
    );

    let mut rows = 0;
    for entry in history
        .iter()
        .filter(|h| matches!(h.status, HistoryStatus::Replaced | HistoryStatus::DryRunSaved))
        .take(max_rows)
    {
        rows += 1;
        let sizes = match entry.new_size_bytes {
            Some(new) => format!(
                "{} → {}",
                format_gb_u64(entry.old_size_bytes.max(0) as u64, lang).replace(" GB", ""),
                format_gb_u64(new.max(0) as u64, lang)
            ),
            None => format_gb_u64(entry.old_size_bytes.max(0) as u64, lang),
        };
        let saved = entry
            .savings_pct
            .map(|p| match lang {
                AppLanguage::De => format!("−{} %", format_decimal(p, 0, lang)),
                AppLanguage::En => format!("−{}%", format_decimal(p, 0, lang)),
            })
            .unwrap_or_else(|| "—".to_string());
        let cq = entry
            .determined_cq
            .map(|c| format!("CQ {}", format_cq(c, lang)))
            .unwrap_or_else(|| "—".to_string());
        table = table.push(divider(tokens)).push(
            row![
                one_line(&entry.file_name, tokens),
                cell(sizes, tokens.text_muted, 120.0),
                cell(saved, tokens.accent, 56.0),
                cell(cq, tokens.text_muted, 70.0),
            ]
            .spacing(12)
            .padding([10, 16]),
        );
    }
    if rows == 0 {
        table = table.push(divider(tokens)).push(
            container(
                text(pick(
                    lang,
                    "Hier stehen bald Deine fertigen Videos.",
                    "Your finished videos will show up here.",
                ))
                .size(TEXT_BODY)
                .color(tokens.text_muted),
            )
            .padding(16),
        );
    }
    container(table)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(card_style(tokens))
        .clip(true)
        .into()
}

fn hardware_card<'a>(
    data: &DashboardData<'a>,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, DashboardMsg> {
    let scheduler = data.scheduler;
    let hw = &scheduler.hardware;
    let of_total = |used: u64, total: u64| {
        format!(
            "{} / {}",
            format_gb_u64(used, lang).replace(" GB", ""),
            format_gb_u64(total, lang)
        )
    };
    let share = |used: u64, total: u64| ((used as f64 / total as f64) * 100.0) as f32;
    let (vram_text, vram_pct) = match (hw.vram_used_bytes, hw.vram_total_bytes) {
        (Some(u), Some(t)) if t > 0 => (of_total(u, t), Some(share(u, t))),
        _ => ("—".to_string(), None),
    };
    let (ram_text, ram_pct) = if hw.ram_total_bytes > 0 {
        (
            of_total(hw.ram_used_bytes, hw.ram_total_bytes),
            Some(share(hw.ram_used_bytes, hw.ram_total_bytes)),
        )
    } else {
        ("—".to_string(), None)
    };
    const NEVER: f32 = 101.0;
    let percent = |v: f64| match lang {
        AppLanguage::De => format!("{} %", v.round() as i32),
        AppLanguage::En => format!("{}%", v.round() as i32),
    };

    let meters = column![
        meter(
            pick(lang, "Grafikkarte", "Graphics card"),
            hw.gpu_encode_pct.map(percent).unwrap_or_else(|| "—".to_string()),
            hw.gpu_encode_pct.map(|v| v as f32),
            NEVER,
            tokens,
        ),
        meter(pick(lang, "Grafikspeicher", "Video memory"), vram_text, vram_pct, 90.0, tokens),
        meter(
            pick(lang, "Prozessor", "Processor"),
            percent(hw.cpu_usage_pct),
            Some(hw.cpu_usage_pct as f32),
            NEVER,
            tokens,
        ),
        meter(pick(lang, "Arbeitsspeicher", "Memory"), ram_text, ram_pct, 90.0, tokens),
        tooltip_wrap(
            row![
                color_dot(if scheduler.nas_io_busy { tokens.accent } else { tokens.border_strong }),
                text(if scheduler.nas_io_busy {
                    pick(lang, "Laufwerk wird gerade genutzt", "Drive is in use")
                } else {
                    pick(lang, "Laufwerk ist frei", "Drive is idle")
                })
                .size(TEXT_BODY)
                .color(tokens.text_muted),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            pick(
                lang,
                "Bitcrimp liest und schreibt immer nur ein Video zur selben Zeit. Das schont Festplatten und Netzlaufwerke.",
                "Bitcrimp reads and writes only one video at a time. That is easy on hard drives and network shares.",
            ),
            tokens,
        ),
    ]
    .spacing(14)
    .width(Length::FillPortion(1));

    let mode = data.telemetry_mode;
    let live = column![
        row![
            text(pick(lang, "Letzte 2 Minuten", "Last 2 minutes"))
                .size(TEXT_BODY)
                .color(tokens.text_muted)
                .width(Length::Fill),
            segments(
                vec![
                    (TelemetryChartMode::ThroughputFps, pick(lang, "Tempo", "Speed").to_string()),
                    (TelemetryChartMode::HardwarePct, pick(lang, "Auslastung", "Load").to_string()),
                ],
                mode,
                DashboardMsg::SetTelemetryMode,
                tokens,
            ),
        ]
        .align_y(Alignment::Center),
        telemetry_chart(data.telemetry, mode, lang, tokens),
    ]
    .spacing(8)
    .width(Length::FillPortion(2));

    let mut title = row![heading(pick(lang, "Hardware", "Hardware"), tokens)]
        .spacing(10)
        .align_y(Alignment::Center);
    if let Some(name) = &hw.gpu_name {
        title = title.push(text(name.as_str()).size(TEXT_BODY).color(tokens.text_muted));
    }
    if mode == TelemetryChartMode::HardwarePct {
        title = title.push(Space::new().width(Length::Fill)).push(
            row![
                legend(tokens.accent, pick(lang, "Grafikkarte", "Graphics card"), tokens),
                legend(tokens.status_warn, pick(lang, "Prozessor", "Processor"), tokens),
                legend(tokens.chart_vram, pick(lang, "Grafikspeicher", "Video memory"), tokens),
            ]
            .spacing(14),
        );
    }

    container(column![title, row![meters, live].spacing(28)].spacing(14))
        .width(Length::Fill)
        .padding(16)
        .style(card_style(tokens))
        .into()
}

fn legend<'a>(color: Color, label: &'a str, tokens: PaletteTokens) -> Element<'a, DashboardMsg> {
    row![
        color_dot(color),
        text(label).size(TEXT_SMALL).color(tokens.text_muted),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

fn meter<'a>(
    label: &'a str,
    value: String,
    pct: Option<f32>,
    // Volle Rechenlast ist gewollt, voller Speicher nicht.
    warn_at: f32,
    tokens: PaletteTokens,
) -> Element<'a, DashboardMsg> {
    column![
        row![
            text(label)
                .size(TEXT_BODY)
                .color(tokens.text_muted)
                .width(Length::Fill),
            text(value).size(TEXT_BODY).color(tokens.text),
        ]
        .align_y(Alignment::Center),
        mini_gauge(pct, warn_at, tokens),
    ]
    .spacing(6)
    .width(Length::Fill)
    .into()
}
