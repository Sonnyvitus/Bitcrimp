use iced::widget::{Column, Row, Space, button, column, container, row, text};
use iced::{Alignment, Color, Element, Length};

use crate::models::{
    AppLanguage, DashboardSummary, JobHistoryEntry, QueueStatus, SchedulerSnapshot,
    SchedulerState, StagingLocation,
};
use crate::ui::charts::{
    SavingsChartMode, TelemetryChartMode, TelemetryHistory, mini_gauge, savings_chart,
    telemetry_chart,
};
use crate::ui::i18n::{
    format_decimal, format_duration_hms, format_eta, format_gb_precise, format_gb_u64,
    format_resolution, format_scheduler_state, format_step_label, pick,
};
use crate::ui::icons::{Icon, render_icon};
use crate::ui::theme::{
    MONO_FONT, PaletteTokens, Tone, banner_style, card_style, chip_button_style,
    danger_button_style, divider_style, icon_button_style, primary_button_style,
    secondary_button_style,
};
use crate::ui::widgets::{badge, metric_card, progress_bar, tooltip_wrap};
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
    SetTelemetryMode(TelemetryChartMode),
    SetSavingsMode(SavingsChartMode),
}

const WORKER_STAGES: &[(QueueStatus, &str, &str, Icon)] = &[
    (QueueStatus::Staging, "1. Holen", "1. Fetch", Icon::Download),
    (QueueStatus::Analyzing, "2. Analyse", "2. Analyze", Icon::Search),
    (QueueStatus::Encoding, "3. Kodieren", "3. Encode", Icon::Cpu),
    (QueueStatus::Verifying, "4. Prüfen", "4. Verify", Icon::ShieldCheck),
    (QueueStatus::CopyingBack, "5. Speichern", "5. Save", Icon::Upload),
];

fn worker_stage_index(step: QueueStatus) -> usize {
    WORKER_STAGES
        .iter()
        .position(|(k, _, _, _)| *k == step)
        .unwrap_or(0)
}

pub fn view<'a>(
    summary: Option<&'a DashboardSummary>,
    scheduler: &'a SchedulerSnapshot,
    history: &'a [JobHistoryEntry],
    telemetry: &'a TelemetryHistory,
    telemetry_mode: TelemetryChartMode,
    savings_mode: SavingsChartMode,
    pending_update: Option<&'a AvailableUpdate>,
    installing_update: bool,
    update_progress_pct: Option<f32>,
    update_install_error: Option<&'a str>,
    update_banner_dismissed: bool,
    anim_phase: f32,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, DashboardMsg> {
    let dry_run = summary.map(|s| s.dry_run).unwrap_or(true);
    let state = scheduler.state;
    let pending = summary.map(|s| s.pending_count).unwrap_or(0);
    let active = summary
        .map(|s| s.active_count)
        .unwrap_or(0)
        .max(scheduler.active_workers.len() as i64);
    let completed = summary.map(|s| s.completed_count).unwrap_or(0);
    let skipped = summary.map(|s| s.skipped_count).unwrap_or(0);
    let failed = summary.map(|s| s.failed_count).unwrap_or(0);
    let total_jobs = pending + active + completed + skipped + failed;
    let done_jobs = completed + skipped + failed;
    let overall_pct = if total_jobs > 0 {
        ((done_jobs as f64 / total_jobs as f64) * 100.0).min(100.0) as f32
    } else {
        0.0
    };

    let (old_bytes_sum, saved_bytes_sum) = history.iter().fold((0_i64, 0_i64), |acc, item| {
        if matches!(
            item.status,
            crate::models::HistoryStatus::Replaced | crate::models::HistoryStatus::DryRunSaved
        ) {
            (acc.0 + item.old_size_bytes, acc.1 + item.savings_bytes.max(0))
        } else {
            acc
        }
    });
    let overall_savings_pct = if let Some(sum) = summary
        && sum.total_old_bytes > 0
    {
        (sum.total_saved_bytes.max(0) as f64 / sum.total_old_bytes as f64) * 100.0
    } else if old_bytes_sum > 0 {
        (saved_bytes_sum as f64 / old_bytes_sum as f64) * 100.0
    } else {
        0.0
    };

    let can_start = matches!(
        state,
        SchedulerState::Idle | SchedulerState::Paused | SchedulerState::StoppingAfterCurrent
    );
    let can_pause = state == SchedulerState::Running;
    let can_stop_after_current = matches!(state, SchedulerState::Running | SchedulerState::Paused);
    let can_abort = state != SchedulerState::Idle
        && state != SchedulerState::ShuttingDown
        && (!scheduler.active_workers.is_empty()
            || matches!(state, SchedulerState::Running | SchedulerState::Paused));

    let start_label = if state == SchedulerState::Paused {
        pick(lang, "Fortsetzen", "Resume")
    } else {
        "Start"
    };

    let mut start_btn = button(
        row![
            render_icon(Icon::Play, 13.0, tokens.accent_fg),
            text(start_label).size(12),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([6, 12])
    .style(primary_button_style(tokens));
    if can_start {
        start_btn = start_btn.on_press(DashboardMsg::Start);
    }

    let mut pause_btn = button(
        row![
            render_icon(Icon::Pause, 13.0, tokens.text),
            text("Pause").size(12),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([6, 11])
    .style(secondary_button_style(tokens));
    if can_pause {
        pause_btn = pause_btn.on_press(DashboardMsg::Pause);
    }

    let mut stop_btn = button(
        row![
            render_icon(Icon::Square, 13.0, tokens.text),
            text(pick(lang, "Nach aktuellem Job stoppen", "Stop after current job")).size(12),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([6, 11])
    .style(secondary_button_style(tokens));
    if can_stop_after_current {
        stop_btn = stop_btn.on_press(DashboardMsg::StopAfterCurrent);
    }

    let mut abort_btn = button(
        row![
            render_icon(Icon::OctagonX, 13.0, tokens.status_err),
            text(pick(lang, "Abbrechen", "Abort")).size(12),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([6, 11])
    .style(danger_button_style(tokens));
    if can_abort {
        abort_btn = abort_btn.on_press(DashboardMsg::RequestAbort);
    }

    let header = container(
        row![
            row![
                text("Dashboard").size(16).color(tokens.text),
                badge(
                    if dry_run {
                        pick(lang, "Testmodus (Dry-Run)", "Dry-Run Mode")
                    } else {
                        pick(lang, "Ersetzen-Modus", "Replace Mode")
                    },
                    if dry_run { Tone::Warn } else { Tone::Ok },
                    tokens
                ),
                badge(format_scheduler_state(state, lang), Tone::Neutral, tokens),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            Space::new().width(Length::Fill),
            row![start_btn, pause_btn, stop_btn, abort_btn]
                .spacing(8)
                .align_y(Alignment::Center),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([12, 16])
    .style(card_style(tokens));

    let mut root = Column::new().spacing(14).push(header);

    // Automatische Pause bei getrenntem Netzlaufwerk
    if let Some(reason) = &scheduler.pause_reason {
        let mut resume_btn = button(
            row![
                render_icon(Icon::Play, 13.0, tokens.accent_fg),
                text(pick(lang, "Fortsetzen", "Resume")).size(12),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([6, 12])
        .style(primary_button_style(tokens));
        if can_start {
            resume_btn = resume_btn.on_press(DashboardMsg::Start);
        }

        root = root.push(
            container(
                row![
                    render_icon(Icon::AlertTriangle, 16.0, tokens.status_warn),
                    column![
                        text(pick(
                            lang,
                            "Verarbeitung automatisch pausiert",
                            "Processing automatically paused"
                        ))
                        .size(12)
                        .color(tokens.status_warn),
                        text(reason.as_str()).size(12).color(tokens.text),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    resume_btn,
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([10, 14])
            .style(banner_style(tokens, Tone::Warn)),
        );
    }

    // Update-Banner
    if let Some(upd) = pending_update
        && !update_banner_dismissed
    {
        let install_text = if installing_update {
            if let Some(pct) = update_progress_pct {
                match lang {
                    AppLanguage::De => format!("Installiere ({pct:.0} %)..."),
                    AppLanguage::En => format!("Installing ({pct:.0}%)..."),
                }
            } else {
                pick(lang, "Installiere...", "Installing...").to_string()
            }
        } else if update_install_error.is_some() {
            pick(lang, "Erneut versuchen", "Retry Update").to_string()
        } else {
            pick(lang, "Jetzt aktualisieren", "Update Now").to_string()
        };

        let mut install_btn = button(
            row![
                render_icon(Icon::Download, 13.0, tokens.accent_fg),
                text(install_text).size(12),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([6, 12])
        .style(primary_button_style(tokens));
        if !installing_update {
            install_btn = install_btn.on_press(DashboardMsg::InstallUpdate);
        }

        let mut text_col = column![
            text(format!(
                "{} v{}",
                pick(lang, "Update verfügbar:", "Update available:"),
                upd.version
            ))
            .size(12)
            .color(tokens.accent),
            text(pick(
                lang,
                "Eine neue Version von Bitcrimp steht auf GitHub bereit.",
                "A new version of Bitcrimp is ready on GitHub."
            ))
            .size(12)
            .color(tokens.text_muted),
        ]
        .spacing(2)
        .width(Length::Fill);

        if let Some(err) = update_install_error {
            text_col = text_col.push(text(err).size(11).color(tokens.status_err));
        }

        root = root.push(
            container(
                row![
                    render_icon(Icon::Download, 16.0, tokens.accent),
                    text_col,
                    install_btn,
                    button(
                        row![
                            render_icon(Icon::ScrollText, 13.0, tokens.text),
                            text(pick(lang, "Was ist neu?", "What's New")).size(12),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding([6, 11])
                    .style(secondary_button_style(tokens))
                    .on_press(DashboardMsg::OpenChangelog),
                    tooltip_wrap(
                        button(render_icon(Icon::X, 14.0, tokens.text_muted))
                            .padding(5)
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
            .padding([10, 14])
            .style(banner_style(tokens, Tone::Accent)),
        );
    }

    // 4 Kennzahlen-Karten
    let progress_card = container(
        column![
            text(pick(
                lang,
                "Gesamtfortschritt & Restzeit",
                "Overall Progress & ETA"
            ))
            .size(12)
            .color(tokens.text_muted),
            row![
                text(format!("{done_jobs} / {total_jobs}"))
                    .size(20)
                    .font(MONO_FONT)
                    .color(tokens.text),
                Space::new().width(Length::Fill),
                text(match lang {
                    AppLanguage::De => format!("{overall_pct:.0} %"),
                    AppLanguage::En => format!("{overall_pct:.0}%"),
                })
                .size(12)
                .font(MONO_FONT)
                .color(tokens.text_muted),
            ]
            .align_y(Alignment::Center),
            progress_bar(
                Some(overall_pct),
                anim_phase,
                5.0,
                tokens.accent,
                tokens.surface_subtle,
            ),
            text(format!(
                "{} {}",
                pick(lang, "Restzeit:", "ETA:"),
                format_eta(scheduler.estimated_remaining_secs.map(|v| v as i64), lang)
            ))
            .size(11)
            .font(MONO_FONT)
            .color(tokens.text_muted),
        ]
        .spacing(5),
    )
    .width(Length::Fill)
    .padding([11, 14])
    .style(card_style(tokens));

    let elapsed_card = metric_card(
        pick(lang, "Laufzeit des Auftrags", "Session Elapsed"),
        format_duration_hms(scheduler.session_elapsed_secs),
        match lang {
            AppLanguage::De => format!(
                "Offen: {pending} · Aktiv: {active} · Sitzung: {}",
                scheduler.session_completed_count
            ),
            AppLanguage::En => format!(
                "Queued: {pending} · Active: {active} · Session: {}",
                scheduler.session_completed_count
            ),
        },
        tokens,
    );

    let saved_pct_str = format_decimal(overall_savings_pct, 1, lang);
    let lifetime_skipped = summary.map(|s| s.lifetime_skipped_count).unwrap_or(skipped);
    let lifetime_failed = summary.map(|s| s.lifetime_failed_count).unwrap_or(failed);
    let saved_card = metric_card(
        pick(lang, "Eingesparter Platz (gesamt)", "Total Space Saved"),
        format_gb_precise(summary.map(|s| s.total_saved_bytes).unwrap_or(0), lang),
        match lang {
            AppLanguage::De => {
                format!(
                    "Ersparnis: {saved_pct_str} % · Übersprungen: {lifetime_skipped} · Fehler: {lifetime_failed}"
                )
            }
            AppLanguage::En => {
                format!(
                    "Saved: {saved_pct_str}% · Skipped: {lifetime_skipped} · Failed: {lifetime_failed}"
                )
            }
        },
        tokens,
    );

    let throughput_card = metric_card(
        pick(lang, "Aktueller Durchsatz", "Current Throughput"),
        format!("{} FPS", format_decimal(scheduler.total_fps, 1, lang)),
        match lang {
            AppLanguage::De => format!(
                "{} Dateien/Std.",
                format_decimal(scheduler.files_per_hour, 1, lang)
            ),
            AppLanguage::En => format!(
                "{} files/hr",
                format_decimal(scheduler.files_per_hour, 1, lang)
            ),
        },
        tokens,
    );

    root = root.push(
        row![progress_card, elapsed_card, saved_card, throughput_card]
            .spacing(12)
            .width(Length::Fill),
    );

    // 2-Spalten Live-Graphen (GPU-Canvas)
    let left_chart_card = container(
        column![
            row![
                text(pick(
                    lang,
                    "Live-Leistung (letzte 2 Min.)",
                    "Live Performance (Last 2 min)"
                ))
                .size(12)
                .color(tokens.text_muted),
                Space::new().width(Length::Fill),
                row![
                    button(text("FPS").size(11))
                        .padding([3, 8])
                        .style(chip_button_style(
                            tokens,
                            telemetry_mode == TelemetryChartMode::ThroughputFps
                        ))
                        .on_press(DashboardMsg::SetTelemetryMode(
                            TelemetryChartMode::ThroughputFps
                        )),
                    button(text("GPU & CPU %").size(11))
                        .padding([3, 8])
                        .style(chip_button_style(
                            tokens,
                            telemetry_mode == TelemetryChartMode::HardwarePct
                        ))
                        .on_press(DashboardMsg::SetTelemetryMode(
                            TelemetryChartMode::HardwarePct
                        )),
                ]
                .spacing(4),
            ]
            .align_y(Alignment::Center),
            if telemetry_mode == TelemetryChartMode::HardwarePct {
                Element::from(
                    row![
                        legend_dot(tokens.status_ok, "GPU", tokens),
                        legend_dot(tokens.status_warn, "CPU", tokens),
                        legend_dot(tokens.chart_vram, "VRAM", tokens),
                    ]
                    .spacing(12),
                )
            } else {
                Element::from(legend_dot(
                    tokens.accent,
                    pick(lang, "Durchsatz (FPS)", "Throughput (FPS)"),
                    tokens,
                ))
            },
            telemetry_chart(telemetry, telemetry_mode, lang, tokens),
        ]
        .spacing(8),
    )
    .width(Length::FillPortion(1))
    .padding([12, 14])
    .style(card_style(tokens));

    let right_chart_card = container(
        column![
            row![
                text(pick(
                    lang,
                    "Ersparnis & Ergebnisse",
                    "Savings & Outcomes"
                ))
                .size(12)
                .color(tokens.text_muted),
                Space::new().width(Length::Fill),
                row![
                    button(text(pick(lang, "Je Video", "Per Video")).size(11))
                        .padding([3, 8])
                        .style(chip_button_style(
                            tokens,
                            savings_mode == SavingsChartMode::PerVideo
                        ))
                        .on_press(DashboardMsg::SetSavingsMode(SavingsChartMode::PerVideo)),
                    button(text(pick(lang, "Verteilung", "Breakdown")).size(11))
                        .padding([3, 8])
                        .style(chip_button_style(
                            tokens,
                            savings_mode == SavingsChartMode::OutcomeSplit
                        ))
                        .on_press(DashboardMsg::SetSavingsMode(SavingsChartMode::OutcomeSplit)),
                ]
                .spacing(4),
            ]
            .align_y(Alignment::Center),
            if savings_mode == SavingsChartMode::PerVideo {
                Element::from(
                    row![
                        legend_dot(
                            tokens.status_ok,
                            pick(lang, "Ersetzt", "Replaced"),
                            tokens
                        ),
                        legend_dot(tokens.accent, pick(lang, "Testmodus", "Dry-Run"), tokens),
                    ]
                    .spacing(12),
                )
            } else {
                Element::from(
                    text(pick(
                        lang,
                        "Verhältnis aller verarbeiteten Dateien",
                        "Ratio across all processed files",
                    ))
                    .size(11)
                    .color(tokens.text_muted),
                )
            },
            savings_chart(history, summary, savings_mode, lang, tokens),
        ]
        .spacing(8),
    )
    .width(Length::FillPortion(1))
    .padding([12, 14])
    .style(card_style(tokens));

    root = root.push(
        row![left_chart_card, right_chart_card]
            .spacing(12)
            .width(Length::Fill),
    );

    // Hardware-Leiste mit Mini-Gauges
    let hw = &scheduler.hardware;
    let hw_title = match &hw.gpu_name {
        Some(name) => format!("{} · {name}", pick(lang, "Hardware-Auslastung", "Hardware Utilization")),
        None => pick(lang, "Hardware-Auslastung", "Hardware Utilization").to_string(),
    };
    let io_badge = tooltip_wrap(
        badge(
            if scheduler.nas_io_busy {
                pick(lang, "Speicher-I/O aktiv", "Storage I/O busy")
            } else {
                pick(lang, "Speicher-I/O frei", "Storage I/O idle")
            },
            if scheduler.nas_io_busy {
                Tone::Accent
            } else {
                Tone::Neutral
            },
            tokens,
        ),
        pick(
            lang,
            "Schützt Festplatten & Netzlaufwerke durch sequenzielles Lesen/Schreiben",
            "Protects drives & network shares via sequential read/write",
        ),
        tokens,
    );

    let vram_pct = match (hw.vram_used_bytes, hw.vram_total_bytes) {
        (Some(u), Some(t)) if t > 0 => Some(((u as f64 / t as f64) * 100.0) as f32),
        _ => None,
    };
    let vram_text = match (hw.vram_used_bytes, hw.vram_total_bytes) {
        (Some(u), Some(t)) => format!(
            "{} / {}",
            format_gb_u64(u, lang).replace(" GB", ""),
            format_gb_u64(t, lang)
        ),
        _ => "— / — GB".to_string(),
    };

    let ram_pct = if hw.ram_total_bytes > 0 {
        Some(((hw.ram_used_bytes as f64 / hw.ram_total_bytes as f64) * 100.0) as f32)
    } else {
        None
    };
    let ram_text = if hw.ram_total_bytes > 0 {
        format!(
            "{} / {}",
            format_gb_u64(hw.ram_used_bytes, lang).replace(" GB", ""),
            format_gb_u64(hw.ram_total_bytes, lang)
        )
    } else {
        "— / — GB".to_string()
    };

    let ramdisk_pct = match (hw.ramdisk_used_bytes, hw.ramdisk_total_bytes) {
        (Some(u), Some(t)) if t > 0 => Some(((u as f64 / t as f64) * 100.0) as f32),
        _ => None,
    };
    let ramdisk_text = match (hw.ramdisk_used_bytes, hw.ramdisk_total_bytes) {
        (Some(u), Some(t)) => format!(
            "{} / {}",
            format_gb_u64(u, lang).replace(" GB", ""),
            format_gb_u64(t, lang)
        ),
        _ => "— / — GB".to_string(),
    };

    let temp_pct = hw.gpu_temp_c.map(|t| t as f32);

    let hw_bar = container(
        column![
            row![
                text(hw_title).size(12).color(tokens.text_muted),
                Space::new().width(Length::Fill),
                io_badge,
            ]
            .align_y(Alignment::Center),
            row![
                hw_stat(
                    pick(lang, "GPU-Encode", "GPU Encode"),
                    hw.gpu_encode_pct
                        .map(|v| format!("{} %", v.round() as i32))
                        .unwrap_or_else(|| "— %".to_string()),
                    hw.gpu_encode_pct.map(|v| v as f32),
                    tokens
                ),
                hw_stat("VRAM", vram_text, vram_pct, tokens),
                hw_stat(
                    pick(lang, "GPU-Temp", "GPU Temp"),
                    hw.gpu_temp_c
                        .map(|t| format!("{t} °C"))
                        .unwrap_or_else(|| "— °C".to_string()),
                    temp_pct,
                    tokens
                ),
                hw_stat(
                    "CPU",
                    format!("{} %", hw.cpu_usage_pct.round() as i32),
                    Some(hw.cpu_usage_pct as f32),
                    tokens
                ),
                hw_stat("RAM", ram_text, ram_pct, tokens),
                hw_stat(
                    pick(lang, "RAM-Disk", "RAM Disk"),
                    ramdisk_text,
                    ramdisk_pct,
                    tokens
                ),
            ]
            .spacing(16)
            .width(Length::Fill),
        ]
        .spacing(8),
    )
    .width(Length::Fill)
    .padding([10, 14])
    .style(card_style(tokens));

    root = root.push(hw_bar);

    // Aktive Worker-Liste
    let workers_header = container(
        row![
            text(pick(lang, "AKTIVE WORKER", "ACTIVE WORKERS"))
                .size(11)
                .color(tokens.text_muted),
            Space::new().width(Length::Fill),
            text(format!(
                "{} {}",
                scheduler.active_workers.len(),
                pick(lang, "aktiv", "active")
            ))
            .size(12)
            .font(MONO_FONT)
            .color(tokens.text_muted),
        ]
        .align_y(Alignment::Center),
    )
    .padding([10, 14]);

    let mut workers_section = Column::new()
        .push(workers_header)
        .push(container(Space::new().width(Length::Fill).height(1)).style(divider_style(tokens)));

    if scheduler.active_workers.is_empty() {
        workers_section = workers_section.push(
            container(
                text(pick(
                    lang,
                    "Keine aktiven Worker. Füge in der Warteschlange Ordner hinzu und klicke oben auf „Start“.",
                    "No active workers. Add folders in the Queue tab and click \"Start\" above.",
                ))
                .size(12)
                .color(tokens.text_muted),
            )
            .width(Length::Fill)
            .padding([28, 16])
            .center_x(Length::Fill),
        );
    } else {
        for (idx, w) in scheduler.active_workers.iter().enumerate() {
            if idx > 0 {
                workers_section = workers_section.push(
                    container(Space::new().width(Length::Fill).height(1))
                        .style(divider_style(tokens)),
                );
            }
            workers_section = workers_section.push(worker_row(w, anim_phase, lang, tokens));
        }
    }

    root = root.push(
        container(workers_section)
            .width(Length::Fill)
            .style(card_style(tokens)),
    );

    root.into()
}

fn legend_dot<'a, M: 'a>(color: Color, label: &str, tokens: PaletteTokens) -> Element<'a, M> {
    row![
        container(Space::new().width(8).height(8)).style(move |_| container::Style {
            background: Some(color.into()),
            border: iced::Border {
                color,
                width: 0.0,
                radius: iced::border::Radius::from(4.0),
            },
            ..Default::default()
        }),
        text(label.to_string()).size(11).color(tokens.text_muted),
    ]
    .spacing(5)
    .align_y(Alignment::Center)
    .into()
}

fn hw_stat<'a, M: 'a>(
    label: &str,
    value: String,
    pct: Option<f32>,
    tokens: PaletteTokens,
) -> Element<'a, M> {
    column![
        row![
            text(label.to_string()).size(11).color(tokens.text_muted),
            Space::new().width(Length::Fill),
            text(value).size(12).font(MONO_FONT).color(tokens.text),
        ]
        .align_y(Alignment::Center),
        mini_gauge(pct, tokens),
    ]
    .spacing(4)
    .width(Length::Fill)
    .into()
}

fn worker_row<'a>(
    w: &'a crate::models::ActiveWorkerSnapshot,
    anim_phase: f32,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, DashboardMsg> {
    let active_idx = worker_stage_index(w.step);
    let total_pct = w.progress_pct.clamp(0.0, 100.0) as f32;
    let stage_pct = w.stage_progress_pct.map(|p| p.clamp(0.0, 100.0) as f32);

    let mut left_info = row![
        badge(format!("#{}", w.slot_id), Tone::Neutral, tokens),
        text(&w.file_name).size(12).color(tokens.text),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    if let Some(loc) = w.staging_location {
        let (lbl, tone, tip) = match loc {
            StagingLocation::Ram => (
                "RAM",
                Tone::Accent,
                pick(
                    lang,
                    "Temporäre Arbeitskopie auf der RAM-Disk (schnell)",
                    "Temporary working copy on RAM disk (fast)",
                ),
            ),
            StagingLocation::Ssd => (
                "SSD",
                Tone::Warn,
                pick(
                    lang,
                    "Temporäre Arbeitskopie auf der SSD",
                    "Temporary working copy on SSD",
                ),
            ),
        };
        left_info = left_info.push(tooltip_wrap(badge(lbl, tone, tokens), tip, tokens));
    }

    let res_str = format!("Video: {}", format_resolution(w.width, w.height));
    let cq_str = w
        .determined_cq
        .map(|c| format!("{}: CQ {c}", pick(lang, "Stufe", "Level")))
        .unwrap_or_else(|| format!("{}: —", pick(lang, "Stufe", "Level")));
    let metric_str = format!(
        "{}: {} {}",
        pick(lang, "Ziel", "Target"),
        w.quality_metric,
        format_decimal(w.quality_target, 1, lang)
    );
    let total_str = format!(
        "Job: {:.0}{}",
        total_pct,
        pick(lang, " %", "%")
    );

    let right_info = row![
        tooltip_wrap(
            text(res_str)
                .size(11)
                .font(MONO_FONT)
                .color(tokens.text_muted),
            pick(lang, "Auflösung des Videos", "Video resolution"),
            tokens,
        ),
        tooltip_wrap(
            text(cq_str).size(11).font(MONO_FONT).color(tokens.text_muted),
            pick(
                lang,
                "Qualitätsstufe (CQ) – kleiner = schärfer, größer = kleinere Datei",
                "Quality level (CQ) – lower = sharper, higher = smaller file",
            ),
            tokens,
        ),
        tooltip_wrap(
            text(metric_str)
                .size(11)
                .font(MONO_FONT)
                .color(tokens.text_muted),
            pick(
                lang,
                "Ziel-Bildqualität aus den Einstellungen",
                "Target visual quality from Settings",
            ),
            tokens,
        ),
        tooltip_wrap(
            badge(total_str, Tone::Neutral, tokens),
            pick(
                lang,
                "Gesamtfortschritt dieses Videos über alle 5 Schritte",
                "Overall progress of this video across all 5 steps",
            ),
            tokens,
        ),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let top_row = row![left_info, right_info]
        .spacing(12)
        .align_y(Alignment::Center);

    // 5-Schritte-Prozessleiste
    let mut stages_row = Row::new().spacing(8).width(Length::Fill);
    for (idx, &(_, de_lbl, en_lbl, icon)) in WORKER_STAGES.iter().enumerate() {
        let is_done = idx < active_idx;
        let is_active = idx == active_idx;
        let stage_label = pick(lang, de_lbl, en_lbl);

        let (tone, fg, track_bg, bar_col) = if is_done {
            (
                Tone::Ok,
                tokens.status_ok,
                tokens.border,
                tokens.status_ok,
            )
        } else if is_active {
            (
                Tone::Accent,
                tokens.accent,
                tokens.surface,
                tokens.accent,
            )
        } else {
            (
                Tone::Neutral,
                tokens.text_muted,
                tokens.border,
                tokens.border,
            )
        };

        let pct_label = if is_done {
            pick(lang, "100 %", "100%").to_string()
        } else if is_active {
            match stage_pct {
                Some(p) => match lang {
                    AppLanguage::De => format!("{} %", p.round() as i32),
                    AppLanguage::En => format!("{}%", p.round() as i32),
                },
                None => "…".to_string(),
            }
        } else {
            "—".to_string()
        };

        let bar: Element<'a, DashboardMsg> = if is_done {
            progress_bar(Some(100.0), anim_phase, 4.0, bar_col, track_bg)
        } else if is_active {
            progress_bar(stage_pct, anim_phase, 4.0, bar_col, track_bg)
        } else {
            progress_bar(Some(0.0), anim_phase, 4.0, bar_col, track_bg)
        };

        let stage_card = container(
            column![
                row![
                    render_icon(if is_done { Icon::Check } else { icon }, 12.0, fg),
                    text(stage_label).size(11).color(fg),
                    Space::new().width(Length::Fill),
                    text(pct_label).size(10).font(MONO_FONT).color(fg),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
                bar,
            ]
            .spacing(6),
        )
        .width(Length::Fill)
        .padding([6, 8])
        .style(move |_| {
            if is_active {
                let (bg, border_c, _) = tokens.tone_colors(Tone::Accent);
                container::Style {
                    background: Some(bg.into()),
                    border: iced::Border {
                        color: border_c,
                        width: 1.0,
                        radius: iced::border::Radius::from(6.0),
                    },
                    text_color: Some(tokens.text),
                    ..Default::default()
                }
            } else if is_done {
                let (bg, border_c, _) = tokens.tone_colors(Tone::Ok);
                container::Style {
                    background: Some(bg.into()),
                    border: iced::Border {
                        color: border_c,
                        width: 1.0,
                        radius: iced::border::Radius::from(6.0),
                    },
                    text_color: Some(tokens.text),
                    ..Default::default()
                }
            } else {
                container::Style {
                    background: Some(tokens.surface_subtle.into()),
                    border: iced::Border {
                        color: tokens.border,
                        width: 1.0,
                        radius: iced::border::Radius::from(5.0),
                    },
                    text_color: Some(tokens.text),
                    ..Default::default()
                }
            }
        });

        let _ = tone;
        stages_row = stages_row.push(stage_card);
    }

    let detail_str = w
        .stage_detail
        .as_deref()
        .unwrap_or_else(|| format_step_label(w.step, lang));
    let fps_str = w
        .fps
        .map(|f| format!("{} FPS", format_decimal(f, 1, lang)))
        .unwrap_or_else(|| "— FPS".to_string());
    let eta_str = format!(
        "{} {}",
        pick(lang, "Rest:", "ETA:"),
        format_eta(w.eta_secs, lang)
    );

    let bottom_row = row![
        text(detail_str)
            .size(11)
            .color(tokens.text)
            .width(Length::Fill),
        container(progress_bar(
            Some(total_pct),
            anim_phase,
            5.0,
            tokens.accent,
            tokens.surface_subtle,
        ))
        .width(Length::Fixed(100.0)),
        text(fps_str).size(11).font(MONO_FONT).color(tokens.text_muted),
        text(eta_str).size(11).font(MONO_FONT).color(tokens.text_muted),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    container(column![top_row, stages_row, bottom_row].spacing(10))
        .width(Length::Fill)
        .padding([12, 14])
        .into()
}
