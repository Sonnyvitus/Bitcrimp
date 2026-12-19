use iced::widget::{
    Column, Row, Space, button, column, container, pick_list, row, text, text_input,
};
use iced::widget::text::Wrapping;
use iced::{Alignment, Element, Length};

use crate::models::{
    AppLanguage, DashboardSummary, HistoryStatus, JobHistoryEntry, SkipListEntry, SkipReason,
};
use crate::ui::i18n::{
    format_decimal, format_duration_f64_hms, format_gb_precise, format_history_short_reason,
    format_history_status, format_mb, format_predicted_savings, format_skip_reason,
    format_status_note, format_timestamp, pick,
};
use crate::ui::icons::{Icon, render_icon};
use crate::ui::queue::SortDir;
use crate::ui::theme::{
    MONO_FONT, PaletteTokens, Tone, banner_style, card_style, chip_button_style,
    danger_button_style, icon_button_style, link_button_style, menu_style, pick_list_style,
    secondary_button_style, table_header_style, table_row_style, text_input_style,
};
use crate::ui::widgets::{badge, help_tip, pagination_bar, tooltip_wrap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryTab {
    History,
    SkipList,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryStatusFilter {
    All,
    Replaced,
    DryRunSaved,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistorySortField {
    FinishedAt,
    FileName,
    SavingsPct,
    DurationSecs,
}

#[derive(Debug, Clone)]
pub struct HistoryViewState {
    pub active_tab: HistoryTab,
    pub query: String,
    pub status_filter: HistoryStatusFilter,
    pub sort_field: HistorySortField,
    pub sort_dir: SortDir,
    pub page: usize,
    pub page_size: usize,
}

impl Default for HistoryViewState {
    fn default() -> Self {
        Self {
            active_tab: HistoryTab::History,
            query: String::new(),
            status_filter: HistoryStatusFilter::All,
            sort_field: HistorySortField::FinishedAt,
            sort_dir: SortDir::Desc,
            page: 1,
            page_size: 100,
        }
    }
}

#[derive(Debug, Clone)]
pub enum HistoryMsg {
    SetTab(HistoryTab),
    QueryChanged(String),
    StatusFilterChanged(HistoryStatusFilter),
    ToggleSort(HistorySortField),
    PageChanged(usize),
    PageSizeChanged(usize),
    RetryFailedHistory,
    RequestClearHistory,
    RequestResetStats,
    RequestClearSkipList,
    RevealPath(String),
    RetryHistoryEntry(String),
    OpenLogModal(String),
    RemoveSkipEntry(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HistFilterOption(HistoryStatusFilter, String);

impl std::fmt::Display for HistFilterOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

fn classify_low_savings_tone(details: Option<&str>, savings_pct: Option<f64>) -> Tone {
    let normalized = details.unwrap_or("").trim().to_lowercase();
    if normalized.contains("höchster getesteter qualität")
        || normalized.contains("highest tested quality")
    {
        return Tone::Purple;
    }
    if savings_pct.is_some_and(|v| v.is_finite() && v < 0.0)
        || normalized.contains("größer")
        || normalized.contains("larger")
    {
        return Tone::DeepWarn;
    }
    if normalized.contains("codec ist bereits")
        || normalized.contains("codec is already")
        || normalized.contains("kleiner als 1 mb")
        || normalized.contains("smaller than 1 mb")
        || normalized.contains("manuell")
        || normalized.contains("manual")
    {
        return Tone::Neutral;
    }
    Tone::Warn
}

fn history_entry_tone(entry: &JobHistoryEntry) -> Tone {
    match entry.status {
        HistoryStatus::Replaced => Tone::Ok,
        HistoryStatus::DryRunSaved => Tone::Accent,
        HistoryStatus::Failed => Tone::Err,
        HistoryStatus::Skipped => {
            classify_low_savings_tone(entry.error_log.as_deref(), entry.savings_pct)
        }
    }
}

fn skip_entry_tone(entry: &SkipListEntry) -> Tone {
    match entry.reason {
        SkipReason::VerificationFailed => Tone::Err,
        SkipReason::NameCollision => Tone::Accent,
        SkipReason::AlreadyTargetCodec | SkipReason::DiscStructure | SkipReason::ManualSkip => {
            Tone::Neutral
        }
        SkipReason::LowSavings => {
            classify_low_savings_tone(entry.details.as_deref(), entry.predicted_savings_pct)
        }
    }
}

fn build_status_tooltip(entry: &JobHistoryEntry, lang: AppLanguage) -> String {
    let profile = entry.encoder_profile.as_deref().unwrap_or("uhq").to_uppercase();
    let cq = entry
        .determined_cq
        .map(|c| format!("CQ {c}"))
        .unwrap_or_else(|| "CQ —".to_string());
    let metric = match (entry.quality_metric.as_deref(), entry.quality_score) {
        (Some(m), Some(s)) => format!("{m} {}", format_decimal(s, 1, lang)),
        (Some(m), None) => m.to_string(),
        _ => "—".to_string(),
    };
    let savings = format_predicted_savings(entry.savings_pct, lang);
    let base = format!(
        "{} · {profile} · {cq} · {metric} · {savings}",
        format_history_status(entry.status, lang)
    );

    if matches!(entry.status, HistoryStatus::Skipped | HistoryStatus::Failed)
        && let Some(note) = format_status_note(entry.error_log.as_deref(), entry.savings_pct, lang)
    {
        return format!("{base}\n{note}");
    }
    base
}

pub fn view<'a>(
    state: &'a HistoryViewState,
    history: &'a [JobHistoryEntry],
    skip_list: &'a [SkipListEntry],
    summary: Option<&'a DashboardSummary>,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, HistoryMsg> {
    let mut replaced_cnt = 0_usize;
    let mut dry_run_cnt = 0_usize;
    let mut skipped_cnt = 0_usize;
    let mut failed_cnt = 0_usize;
    let mut saved_bytes_total = 0_i64;
    for h in history {
        match h.status {
            HistoryStatus::Replaced => {
                replaced_cnt += 1;
                saved_bytes_total += h.savings_bytes.max(0);
            }
            HistoryStatus::DryRunSaved => {
                dry_run_cnt += 1;
                saved_bytes_total += h.savings_bytes.max(0);
            }
            HistoryStatus::Skipped => skipped_cnt += 1,
            HistoryStatus::Failed => failed_cnt += 1,
        }
    }

    let mut header_actions = Row::new().spacing(8).align_y(Alignment::Center);
    header_actions = header_actions
        .push(
            button(
                text(match lang {
                    AppLanguage::De => format!("Verlauf ({})", history.len()),
                    AppLanguage::En => format!("History ({})", history.len()),
                })
                .size(12),
            )
            .padding([5, 10])
            .style(chip_button_style(
                tokens,
                state.active_tab == HistoryTab::History,
            ))
            .on_press(HistoryMsg::SetTab(HistoryTab::History)),
        )
        .push(
            button(
                text(match lang {
                    AppLanguage::De => format!("Merkliste ({})", skip_list.len()),
                    AppLanguage::En => format!("Skip List ({})", skip_list.len()),
                })
                .size(12),
            )
            .padding([5, 10])
            .style(chip_button_style(
                tokens,
                state.active_tab == HistoryTab::SkipList,
            ))
            .on_press(HistoryMsg::SetTab(HistoryTab::SkipList)),
        );

    if state.active_tab == HistoryTab::History && failed_cnt > 0 {
        header_actions = header_actions.push(tooltip_wrap(
            button(
                row![
                    render_icon(Icon::RotateCcw, 13.0, tokens.text),
                    text(match lang {
                        AppLanguage::De => format!("Fehler neu starten ({failed_cnt})"),
                        AppLanguage::En => format!("Retry Failed ({failed_cnt})"),
                    })
                    .size(12),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .style(secondary_button_style(tokens))
            .on_press(HistoryMsg::RetryFailedHistory),
            pick(
                lang,
                "Alle fehlgeschlagenen Videos erneut in die Warteschlange einreihen",
                "Requeue all failed videos",
            ),
            tokens,
        ));
    }

    let has_lifetime_stats = summary.is_some_and(|s| {
        s.total_saved_bytes > 0
            || s.total_old_bytes > 0
            || s.total_encode_secs > 0.0
            || s.lifetime_replaced_count > 0
            || s.lifetime_dry_run_count > 0
            || s.lifetime_skipped_count > 0
            || s.lifetime_failed_count > 0
    });

    if state.active_tab == HistoryTab::History && !history.is_empty() {
        header_actions = header_actions.push(tooltip_wrap(
            button(
                row![
                    render_icon(Icon::Trash, 13.0, tokens.status_err),
                    text(pick(lang, "Verlauf leeren", "Clear History")).size(12),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .style(danger_button_style(tokens))
            .on_press(HistoryMsg::RequestClearHistory),
            pick(
                lang,
                "Nur die Verlaufsliste leeren – gesamte Platzersparnis & Langzeitstatistik bleiben erhalten",
                "Clear history list only – total space saved & lifetime stats remain intact",
            ),
            tokens,
        ));
    }

    if state.active_tab == HistoryTab::History && has_lifetime_stats {
        header_actions = header_actions.push(tooltip_wrap(
            button(
                row![
                    render_icon(Icon::RotateCcw, 13.0, tokens.status_err),
                    text(pick(lang, "Statistik zurücksetzen", "Reset Stats")).size(12),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .style(danger_button_style(tokens))
            .on_press(HistoryMsg::RequestResetStats),
            pick(
                lang,
                "Nur die Langzeitstatistik seit Installation auf 0 zurücksetzen – Verlaufsliste bleibt erhalten",
                "Reset cumulative lifetime stats since installation to 0 – history list remains intact",
            ),
            tokens,
        ));
    }

    if state.active_tab == HistoryTab::SkipList && !skip_list.is_empty() {
        header_actions = header_actions.push(
            button(
                row![
                    render_icon(Icon::Trash, 13.0, tokens.status_err),
                    text(pick(lang, "Alle zurücksetzen", "Reset All")).size(12),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .style(danger_button_style(tokens))
            .on_press(HistoryMsg::RequestClearSkipList),
        );
    }

    let header = container(
        row![
            column![
                text(pick(lang, "Verlauf & Statistik", "History & Stats"))
                    .size(16)
                    .color(tokens.text),
                text(pick(
                    lang,
                    "Abgeschlossene Jobs, Platzersparnis, Fehler-Logs und Merkliste.",
                    "Completed jobs, space savings, error logs, and skip list.",
                ))
                .size(12)
                .color(tokens.text_muted),
            ]
            .spacing(2)
            .width(Length::Fill),
            header_actions,
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([12, 16])
    .style(card_style(tokens));

    let mut root = Column::new().spacing(14).push(header);

    if state.active_tab == HistoryTab::History {
        let lifetime_saved_bytes = summary.map(|s| s.total_saved_bytes).unwrap_or(saved_bytes_total);
        let savings_summary_text = if !history.is_empty() && lifetime_saved_bytes != saved_bytes_total {
            format!(
                "{}: {} · {}: {}",
                pick(lang, "Verlauf", "History"),
                format_gb_precise(saved_bytes_total, lang),
                pick(lang, "Seit Installation", "Since Install"),
                format_gb_precise(lifetime_saved_bytes, lang)
            )
        } else {
            format!(
                "{}: {}",
                pick(lang, "Gesamt seit Installation", "Total Since Install"),
                format_gb_precise(lifetime_saved_bytes, lang)
            )
        };

        root = root.push(
            container(
                row![
                    text(format!(
                        "{}: {replaced_cnt}",
                        pick(lang, "Ersetzt", "Replaced")
                    ))
                    .size(12)
                    .color(tokens.status_ok),
                    text("·").size(12).color(tokens.text_muted),
                    text(format!(
                        "{}: {dry_run_cnt}",
                        pick(lang, "Testmodus", "Dry-Run")
                    ))
                    .size(12)
                    .color(tokens.accent),
                    text("·").size(12).color(tokens.text_muted),
                    text(format!(
                        "{}: {skipped_cnt}",
                        pick(lang, "Übersprungen", "Skipped")
                    ))
                    .size(12)
                    .color(tokens.status_warn),
                    text("·").size(12).color(tokens.text_muted),
                    text(format!("{}: {failed_cnt}", pick(lang, "Fehler", "Failed")))
                        .size(12)
                        .color(tokens.status_err),
                    Space::new().width(Length::Fill),
                    text(savings_summary_text)
                        .size(12)
                        .font(MONO_FONT)
                        .color(tokens.text),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([9, 14])
            .style(card_style(tokens)),
        );
    }

    // Such- & Filterleiste
    let mut filter_bar = row![
        text_input(
            pick(lang, "Dateiname oder Pfad suchen...", "Search filename or path..."),
            &state.query,
        )
        .on_input(HistoryMsg::QueryChanged)
        .size(12)
        .padding([6, 9])
        .width(Length::Fixed(260.0))
        .style(text_input_style(tokens)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if state.active_tab == HistoryTab::History {
        let opts = vec![
            HistFilterOption(
                HistoryStatusFilter::All,
                pick(lang, "Alle", "All").to_string(),
            ),
            HistFilterOption(
                HistoryStatusFilter::Replaced,
                pick(lang, "Ersetzt", "Replaced").to_string(),
            ),
            HistFilterOption(
                HistoryStatusFilter::DryRunSaved,
                pick(lang, "Testmodus", "Dry-Run").to_string(),
            ),
            HistFilterOption(
                HistoryStatusFilter::Skipped,
                pick(lang, "Übersprungen", "Skipped").to_string(),
            ),
            HistFilterOption(
                HistoryStatusFilter::Failed,
                pick(lang, "Fehler", "Failed").to_string(),
            ),
        ];
        let cur = opts.iter().find(|o| o.0 == state.status_filter).cloned();
        filter_bar = filter_bar.push(
            pick_list(opts, cur, |opt| HistoryMsg::StatusFilterChanged(opt.0))
                .text_size(12)
                .padding([6, 10])
                .style(pick_list_style(tokens))
                .menu_style(menu_style(tokens)),
        );
    }
    root = root.push(filter_bar);

    let q_lower = state.query.trim().to_lowercase();

    match state.active_tab {
        HistoryTab::History => {
            let mut filtered: Vec<&JobHistoryEntry> = history
                .iter()
                .filter(|h| {
                    let status_ok = match state.status_filter {
                        HistoryStatusFilter::All => true,
                        HistoryStatusFilter::Replaced => h.status == HistoryStatus::Replaced,
                        HistoryStatusFilter::DryRunSaved => h.status == HistoryStatus::DryRunSaved,
                        HistoryStatusFilter::Skipped => h.status == HistoryStatus::Skipped,
                        HistoryStatusFilter::Failed => h.status == HistoryStatus::Failed,
                    };
                    if !status_ok {
                        return false;
                    }
                    if q_lower.is_empty() {
                        return true;
                    }
                    h.file_name.to_lowercase().contains(&q_lower)
                        || h.source_path.to_lowercase().contains(&q_lower)
                })
                .collect();

            filtered.sort_by(|a, b| {
                let ord = match state.sort_field {
                    HistorySortField::FinishedAt => a.finished_at.cmp(&b.finished_at),
                    HistorySortField::FileName => {
                        a.file_name.to_lowercase().cmp(&b.file_name.to_lowercase())
                    }
                    HistorySortField::SavingsPct => a
                        .savings_pct
                        .unwrap_or(f64::NEG_INFINITY)
                        .partial_cmp(&b.savings_pct.unwrap_or(f64::NEG_INFINITY))
                        .unwrap_or(std::cmp::Ordering::Equal),
                    HistorySortField::DurationSecs => a
                        .duration_secs
                        .partial_cmp(&b.duration_secs)
                        .unwrap_or(std::cmp::Ordering::Equal),
                };
                if state.sort_dir == SortDir::Asc {
                    ord
                } else {
                    ord.reverse()
                }
            });

            let total_items = filtered.len();
            let total_pages = total_items.div_ceil(state.page_size).max(1);
            let safe_page = state.page.clamp(1, total_pages);
            let visible: Vec<&JobHistoryEntry> = filtered
                .into_iter()
                .skip((safe_page - 1) * state.page_size)
                .take(state.page_size)
                .collect();

            let sort_btn = |label: &'static str, field: HistorySortField| {
                let suffix = if state.sort_field == field {
                    match state.sort_dir {
                        SortDir::Asc => " ▲",
                        SortDir::Desc => " ▼",
                    }
                } else {
                    ""
                };
                button(text(format!("{label}{suffix}")).size(12))
                    .padding([2, 4])
                    .style(link_button_style(tokens))
                    .on_press(HistoryMsg::ToggleSort(field))
            };

            let header_row = container(
                row![
                    container(sort_btn(
                        pick(lang, "Zeitstempel", "Timestamp"),
                        HistorySortField::FinishedAt
                    ))
                    .width(Length::Fixed(116.0)),
                    container(sort_btn(
                        pick(lang, "Datei", "File"),
                        HistorySortField::FileName
                    ))
                    .width(Length::FillPortion(4)),
                    container(text(pick(lang, "Alt → Neu", "Old → New")).size(12).color(tokens.text_muted))
                        .width(Length::Fixed(122.0)),
                    container(
                        row![
                            sort_btn(
                                pick(lang, "Ersparnis", "Savings"),
                                HistorySortField::SavingsPct
                            ),
                            help_tip(
                                pick(
                                    lang,
                                    "Zeigt bei erfolgreichen Encodes die gesparte Größe. '+X % größer' bedeutet, dass die neue Datei größer wäre – deshalb wurde übersprungen.",
                                    "Shows space saved on successful encodes. '+X% larger' means the output would be bigger, so the original was kept.",
                                ),
                                tokens
                            ),
                        ]
                        .spacing(3)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fixed(116.0)),
                    container(
                        row![
                            text(pick(lang, "CQ / Qual.", "CQ / Qual.")).size(12).color(tokens.text_muted),
                            help_tip(
                                pick(
                                    lang,
                                    "Ermittelter CQ-Wert und Qualitätsscore (VMAF/XPSNR) aus der Stichproben-Analyse.",
                                    "Determined CQ value and quality score (VMAF/XPSNR) from sample search.",
                                ),
                                tokens
                            ),
                        ]
                        .spacing(3)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fixed(96.0)),
                    container(sort_btn(
                        pick(lang, "Dauer", "Duration"),
                        HistorySortField::DurationSecs
                    ))
                    .width(Length::Fixed(74.0)),
                    container(text("Status").size(12).color(tokens.text_muted))
                        .width(Length::Fixed(170.0)),
                    container(text(pick(lang, "Aktionen", "Actions")).size(12).color(tokens.text_muted))
                        .width(Length::Fixed(96.0)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 12])
            .style(table_header_style(tokens));

            let mut table_col = Column::new().push(header_row);

            if visible.is_empty() {
                table_col = table_col.push(
                    container(
                        text(pick(
                            lang,
                            "Noch keine Verlaufseinträge vorhanden.",
                            "No history entries yet.",
                        ))
                        .size(12)
                        .color(tokens.text_muted),
                    )
                    .width(Length::Fill)
                    .padding([32, 16])
                    .center_x(Length::Fill),
                );
            } else {
                for (idx, item) in visible.iter().enumerate() {
                    let target_path = item
                        .output_path
                        .clone()
                        .unwrap_or_else(|| item.source_path.clone());

                    let file_col = column![
                        tooltip_wrap(
                            text(&item.file_name)
                                .size(12)
                                .color(tokens.text)
                                .wrapping(Wrapping::WordOrGlyph),
                            item.source_path.clone(),
                            tokens,
                        ),
                        tooltip_wrap(
                            button(
                                text(crate::ui::widgets::parent_folder(&target_path))
                                    .size(11)
                                    .wrapping(Wrapping::None),
                            )
                                .padding(0)
                                .width(Length::Fill)
                                .clip(true)
                                .style(link_button_style(tokens))
                                .on_press(HistoryMsg::RevealPath(target_path.clone())),
                            pick(
                                lang,
                                "Im Windows Explorer öffnen",
                                "Open in Windows Explorer"
                            ),
                            tokens,
                        ),
                    ]
                    .spacing(2);

                    let old_new_str = match item.new_size_bytes {
                        Some(new_b) => format!(
                            "{} → {}",
                            format_mb(item.old_size_bytes, lang),
                            format_mb(new_b, lang)
                        ),
                        None => format!("{} → —", format_mb(item.old_size_bytes, lang)),
                    };
                    let old_new_cell = if item.savings_bytes > 0 {
                        tooltip_wrap(
                            text(old_new_str).size(11).font(MONO_FONT).color(tokens.text),
                            format!(
                                "{}: {} ({})",
                                pick(lang, "Eingespart", "Saved"),
                                format_mb(item.savings_bytes, lang),
                                format_gb_precise(item.savings_bytes, lang)
                            ),
                            tokens,
                        )
                    } else {
                        text(old_new_str)
                            .size(11)
                            .font(MONO_FONT)
                            .color(tokens.text)
                            .into()
                    };

                    let entry_tone = history_entry_tone(item);
                    let (_, _, tone_fg) = tokens.tone_colors(entry_tone);

                    let savings_cell: Element<'a, HistoryMsg> =
                        if item.status == HistoryStatus::Skipped
                            || item.savings_pct.is_some_and(|v| v < 0.0)
                        {
                            let cell_color = if item.savings_pct.is_some_and(|v| v.is_finite()) {
                                tone_fg
                            } else {
                                tokens.text_muted
                            };
                            text(format_predicted_savings(item.savings_pct, lang))
                                .size(11)
                                .font(MONO_FONT)
                                .color(cell_color)
                                .into()
                        } else if let Some(pct) = item.savings_pct {
                            let s = format_decimal(pct, 1, lang);
                            text(match lang {
                                AppLanguage::De => format!("{s} %"),
                                AppLanguage::En => format!("{s}%"),
                            })
                            .size(12)
                            .font(MONO_FONT)
                            .color(tokens.status_ok)
                            .into()
                        } else {
                            text("—").size(12).color(tokens.text_muted).into()
                        };

                    let cq_qual_str = format!(
                        "{} / {}",
                        item.determined_cq
                            .map(|c| c.to_string())
                            .unwrap_or_else(|| "—".to_string()),
                        item.quality_score
                            .map(|s| format_decimal(s, 1, lang))
                            .unwrap_or_else(|| "—".to_string())
                    );
                    let cq_cell = tooltip_wrap(
                        text(cq_qual_str).size(11).font(MONO_FONT).color(tokens.text),
                        build_status_tooltip(item, lang),
                        tokens,
                    );

                    let mut status_col = Column::new().spacing(3).push(
                        row![
                            badge(
                                format_history_status(item.status, lang),
                                entry_tone,
                                tokens
                            ),
                            help_tip(build_status_tooltip(item, lang), tokens),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    );
                    if let Some(short_reason) = format_history_short_reason(
                        item.status,
                        item.error_log.as_deref(),
                        item.savings_pct,
                        lang,
                    ) {
                        status_col = status_col.push(text(short_reason).size(11).color(tone_fg));
                    }

                    let mut actions = Row::new()
                        .spacing(3)
                        .align_y(Alignment::Center)
                        .push(tooltip_wrap(
                            button(render_icon(Icon::FolderOpen, 13.0, tokens.text_muted))
                                .padding(4)
                                .style(icon_button_style(tokens))
                                .on_press(HistoryMsg::RevealPath(target_path)),
                            pick(lang, "Im Explorer anzeigen", "Reveal in Explorer"),
                            tokens,
                        ));

                    if item.status == HistoryStatus::Failed {
                        actions = actions.push(tooltip_wrap(
                            button(render_icon(Icon::RotateCcw, 13.0, tokens.accent))
                                .padding(4)
                                .style(icon_button_style(tokens))
                                .on_press(HistoryMsg::RetryHistoryEntry(item.id.clone())),
                            pick(lang, "Erneut einreihen & starten", "Requeue & start"),
                            tokens,
                        ));
                    }

                    if item.error_log.is_some() {
                        let (ic, ic_color, tip) = if item.status == HistoryStatus::Skipped {
                            (
                                Icon::Info,
                                tone_fg,
                                pick(
                                    lang,
                                    "Grund für das Überspringen anzeigen",
                                    "Show skip reason",
                                ),
                            )
                        } else {
                            (
                                Icon::FileWarning,
                                tone_fg,
                                pick(
                                    lang,
                                    "Fehler-/Status-Log anzeigen",
                                    "Show error/status log",
                                ),
                            )
                        };
                        actions = actions.push(tooltip_wrap(
                            button(render_icon(ic, 13.0, ic_color))
                                .padding(4)
                                .style(icon_button_style(tokens))
                                .on_press(HistoryMsg::OpenLogModal(item.id.clone())),
                            tip,
                            tokens,
                        ));
                    }

                    table_col = table_col.push(
                        container(
                            row![
                                container(
                                    text(format_timestamp(&item.finished_at, lang))
                                        .size(11)
                                        .font(MONO_FONT)
                                        .color(tokens.text_muted),
                                )
                                .width(Length::Fixed(116.0)),
                                container(file_col).width(Length::FillPortion(4)).clip(true),
                                container(old_new_cell).width(Length::Fixed(122.0)),
                                container(savings_cell).width(Length::Fixed(116.0)),
                                container(cq_cell).width(Length::Fixed(96.0)),
                                container(
                                    text(format_duration_f64_hms(item.duration_secs))
                                        .size(11)
                                        .font(MONO_FONT)
                                        .color(tokens.text_muted),
                                )
                                .width(Length::Fixed(74.0)),
                                container(status_col).width(Length::Fixed(170.0)),
                                container(actions).width(Length::Fixed(96.0)),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([8, 12])
                        .style(table_row_style(tokens, false, idx % 2 == 1)),
                    );
                }
            }

            root = root.push(
                container(table_col)
                    .width(Length::Fill)
                    .style(card_style(tokens)),
            );

            if total_items > 0 {
                root = root.push(pagination_bar(
                    safe_page,
                    state.page_size,
                    total_items,
                    lang,
                    tokens,
                    HistoryMsg::PageChanged,
                    HistoryMsg::PageSizeChanged,
                ));
            }
        }
        HistoryTab::SkipList => {
            root = root.push(
                container(
                    row![
                        render_icon(Icon::Info, 15.0, tokens.accent),
                        column![
                            text(pick(
                                lang,
                                "Warum stehen Videos auf der Merkliste? Das ist kein Fehler.",
                                "Why are videos on the Skip List? This is not an error."
                            ))
                            .size(12)
                            .color(tokens.accent),
                            text(pick(
                                lang,
                                "Dateien auf der Merkliste wurden bewusst übersprungen (z. B. alte SD-.avi-Clips oder bereits stark komprimierte Videos), um das Original vor unnötigem Rechenaufwand oder einer größeren Ausgabedatei zu schützen.",
                                "Files on the Skip List were intentionally skipped (such as heavily compressed SD .avi files) to protect the original from wasted encode time or a larger output file."
                            ))
                            .size(12)
                            .color(tokens.text),
                        ]
                        .spacing(2),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([10, 14])
                .style(banner_style(tokens, Tone::Accent)),
            );

            let filtered: Vec<&SkipListEntry> = skip_list
                .iter()
                .filter(|s| {
                    if q_lower.is_empty() {
                        return true;
                    }
                    s.file_name.to_lowercase().contains(&q_lower)
                        || s.source_path.to_lowercase().contains(&q_lower)
                })
                .collect();

            let total_items = filtered.len();
            let total_pages = total_items.div_ceil(state.page_size).max(1);
            let safe_page = state.page.clamp(1, total_pages);
            let visible: Vec<&SkipListEntry> = filtered
                .into_iter()
                .skip((safe_page - 1) * state.page_size)
                .take(state.page_size)
                .collect();

            let header_row = container(
                row![
                    container(text(pick(lang, "Datei", "File")).size(12).color(tokens.text_muted))
                        .width(Length::FillPortion(4)),
                    container(text(pick(lang, "Grund", "Reason")).size(12).color(tokens.text_muted))
                        .width(Length::Fixed(160.0)),
                    container(
                        text(pick(lang, "Geschätzte Ersparnis", "Predicted Savings"))
                            .size(12)
                            .color(tokens.text_muted),
                    )
                    .width(Length::Fixed(140.0)),
                    container(
                        text(pick(lang, "Erfasst am", "Recorded At"))
                            .size(12)
                            .color(tokens.text_muted),
                    )
                    .width(Length::Fixed(120.0)),
                    container(
                        text(pick(lang, "Aktion", "Action"))
                            .size(12)
                            .color(tokens.text_muted),
                    )
                    .width(Length::Fixed(130.0)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 12])
            .style(table_header_style(tokens));

            let mut table_col = Column::new().push(header_row);

            if visible.is_empty() {
                table_col = table_col.push(
                    container(
                        text(pick(
                            lang,
                            "Keine Einträge auf der Merkliste.",
                            "No entries on the Skip List.",
                        ))
                        .size(12)
                        .color(tokens.text_muted),
                    )
                    .width(Length::Fill)
                    .padding([32, 16])
                    .center_x(Length::Fill),
                );
            } else {
                for (idx, item) in visible.iter().enumerate() {
                    let detail = format_status_note(
                        item.details.as_deref(),
                        item.predicted_savings_pct,
                        lang,
                    )
                    .unwrap_or_else(|| item.source_path.clone());

                    let file_col = column![
                        tooltip_wrap(
                            text(&item.file_name)
                                .size(12)
                                .color(tokens.text)
                                .wrapping(Wrapping::WordOrGlyph),
                            item.source_path.clone(),
                            tokens,
                        ),
                        text(detail)
                            .size(11)
                            .color(tokens.text_muted)
                            .wrapping(Wrapping::WordOrGlyph),
                    ]
                    .spacing(2);

                    let actions = row![
                        tooltip_wrap(
                            button(render_icon(Icon::FolderOpen, 13.0, tokens.text_muted))
                                .padding(4)
                                .style(icon_button_style(tokens))
                                .on_press(HistoryMsg::RevealPath(item.source_path.clone())),
                            pick(lang, "Im Explorer anzeigen", "Reveal in Explorer"),
                            tokens,
                        ),
                        button(
                            row![
                                render_icon(Icon::RotateCcw, 12.0, tokens.text),
                                text(pick(lang, "Zurücksetzen", "Reset")).size(11),
                            ]
                            .spacing(4)
                            .align_y(Alignment::Center),
                        )
                        .padding([4, 8])
                        .style(secondary_button_style(tokens))
                        .on_press(HistoryMsg::RemoveSkipEntry(item.source_path.clone())),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center);

                    let skip_tone = skip_entry_tone(item);
                    let (_, _, skip_fg) = tokens.tone_colors(skip_tone);
                    let skip_savings_color = if item.predicted_savings_pct.is_some_and(|v| v.is_finite()) {
                        skip_fg
                    } else {
                        tokens.text_muted
                    };

                    table_col = table_col.push(
                        container(
                            row![
                                container(file_col).width(Length::FillPortion(4)).clip(true),
                                container(badge(
                                    format_skip_reason(item.reason, lang),
                                    skip_tone,
                                    tokens
                                ))
                                .width(Length::Fixed(160.0)),
                                container(
                                    text(format_predicted_savings(item.predicted_savings_pct, lang))
                                        .size(11)
                                        .font(MONO_FONT)
                                        .color(skip_savings_color),
                                )
                                .width(Length::Fixed(140.0)),
                                container(
                                    text(format_timestamp(&item.created_at, lang))
                                        .size(11)
                                        .font(MONO_FONT)
                                        .color(tokens.text_muted),
                                )
                                .width(Length::Fixed(120.0)),
                                container(actions).width(Length::Fixed(130.0)),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([8, 12])
                        .style(table_row_style(tokens, false, idx % 2 == 1)),
                    );
                }
            }

            root = root.push(
                container(table_col)
                    .width(Length::Fill)
                    .style(card_style(tokens)),
            );

            if total_items > 0 {
                root = root.push(pagination_bar(
                    safe_page,
                    state.page_size,
                    total_items,
                    lang,
                    tokens,
                    HistoryMsg::PageChanged,
                    HistoryMsg::PageSizeChanged,
                ));
            }
        }
    }

    root.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_history_entry(
        status: HistoryStatus,
        savings_pct: Option<f64>,
        error_log: Option<&str>,
    ) -> JobHistoryEntry {
        JobHistoryEntry {
            id: "test".to_string(),
            source_path: "C:\\video.mp4".to_string(),
            output_path: None,
            file_name: "video.mp4".to_string(),
            old_size_bytes: 1_000_000,
            new_size_bytes: None,
            savings_bytes: 0,
            savings_pct,
            determined_cq: None,
            quality_metric: None,
            quality_score: None,
            encoder_profile: None,
            duration_secs: 0.0,
            status,
            error_log: error_log.map(str::to_string),
            finished_at: "2026-12-12T12:00:00Z".to_string(),
        }
    }

    #[test]
    fn maps_history_entries_to_distinct_semantic_tones() {
        assert_eq!(
            history_entry_tone(&dummy_history_entry(HistoryStatus::Replaced, Some(45.0), None)),
            Tone::Ok
        );
        assert_eq!(
            history_entry_tone(&dummy_history_entry(HistoryStatus::DryRunSaved, Some(45.0), None)),
            Tone::Accent
        );
        assert_eq!(
            history_entry_tone(&dummy_history_entry(HistoryStatus::Failed, None, Some("boom"))),
            Tone::Err
        );
        assert_eq!(
            history_entry_tone(&dummy_history_entry(
                HistoryStatus::Skipped,
                Some(-12.5),
                Some("wäre ca. 12,5 % größer")
            )),
            Tone::DeepWarn
        );
        assert_eq!(
            history_entry_tone(&dummy_history_entry(
                HistoryStatus::Skipped,
                Some(2.1),
                Some("nur ca. 2,1 % Platzersparnis möglich (Minimum: 5 %)")
            )),
            Tone::Warn
        );
        assert_eq!(
            history_entry_tone(&dummy_history_entry(
                HistoryStatus::Skipped,
                None,
                Some("Dein Qualitätsziel (VMAF 95,5) wurde selbst bei höchster getesteter Qualität (CQ 18: VMAF 94,3) nicht erreicht.")
            )),
            Tone::Purple
        );
        assert_eq!(
            history_entry_tone(&dummy_history_entry(
                HistoryStatus::Skipped,
                None,
                Some("Übersprungen: Codec ist bereits 'av1'")
            )),
            Tone::Neutral
        );
    }
}
