use iced::widget::{Column, Row, Space, button, column, container, row, text, text_input};
use chrono::{DateTime, Local, Utc};
use iced::widget::text::Wrapping;
use iced::{Alignment, Background, Border, Color, Element, Length};

use crate::media::format_cq;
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
    danger_button_style, icon_button_style, link_button_style, secondary_button_style,
    table_header_style, table_row_style, text_input_style,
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

/// Welcher Zeitraum des Verlaufs angezeigt wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryScope {
    /// Nur Einträge, die seit dem Start von Bitcrimp fertig wurden.
    SinceStart,
    /// Der gesamte gespeicherte Verlauf.
    All,
}

#[derive(Debug, Clone)]
pub struct HistoryViewState {
    pub active_tab: HistoryTab,
    pub query: String,
    pub status_filter: HistoryStatusFilter,
    pub scope: HistoryScope,
    pub sort_field: HistorySortField,
    pub sort_dir: SortDir,
    pub page: usize,
    pub page_size: usize,
    /// Startzeit dieser Programmsitzung (Grundlage für „Seit Programmstart“).
    pub session_started_at: DateTime<Utc>,
    /// Eingesparter Platz seit Programmstart bzw. seit dem letzten Leeren dieses Zählers.
    pub session_saved_bytes: i64,
    /// Ab wann `session_saved_bytes` zählt (Programmstart oder letztes Leeren).
    pub session_saved_since: DateTime<Local>,
    /// `true`, sobald der Zähler seit Programmstart einmal von Hand geleert wurde.
    pub session_saved_was_reset: bool,
    /// Zuletzt gesehener Gesamtwert aus der Langzeitstatistik (für den Zuwachs).
    last_seen_lifetime_saved: Option<i64>,
}

impl Default for HistoryViewState {
    fn default() -> Self {
        Self {
            active_tab: HistoryTab::History,
            query: String::new(),
            status_filter: HistoryStatusFilter::All,
            scope: HistoryScope::All,
            sort_field: HistorySortField::FinishedAt,
            sort_dir: SortDir::Desc,
            page: 1,
            page_size: 100,
            session_started_at: Utc::now(),
            session_saved_bytes: 0,
            session_saved_since: Local::now(),
            session_saved_was_reset: false,
            last_seen_lifetime_saved: None,
        }
    }
}

impl HistoryViewState {
    /// Nimmt den aktuellen Gesamtwert „eingespart“ aus der Datenbank entgegen und zählt
    /// nur den Zuwachs zum Zähler seit Programmstart. Wird die Langzeitstatistik geleert
    /// (Wert fällt), bleibt der Sitzungszähler unverändert.
    pub fn observe_lifetime_saved(&mut self, total_saved_bytes: i64) {
        if let Some(prev) = self.last_seen_lifetime_saved {
            let delta = total_saved_bytes - prev;
            if delta > 0 {
                self.session_saved_bytes += delta;
            }
        }
        self.last_seen_lifetime_saved = Some(total_saved_bytes);
    }

    /// Leert nur den Zähler seit Programmstart.
    pub fn reset_session_saved(&mut self) {
        self.session_saved_bytes = 0;
        self.session_saved_since = Local::now();
        self.session_saved_was_reset = true;
    }
}

/// Anzahl der Einträge am Anfang des (neueste zuerst sortierten) Verlaufs,
/// die seit `since` fertig wurden.
fn entries_since(history: &[JobHistoryEntry], since: DateTime<Utc>) -> usize {
    history
        .iter()
        .take_while(|h| {
            DateTime::parse_from_rfc3339(&h.finished_at)
                .is_ok_and(|t| t.with_timezone(&Utc) >= since)
        })
        .count()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct StatusCounts {
    replaced: usize,
    dry_run: usize,
    skipped: usize,
    failed: usize,
}

impl StatusCounts {
    fn of(entries: &[JobHistoryEntry]) -> Self {
        let mut c = Self::default();
        for h in entries {
            match h.status {
                HistoryStatus::Replaced => c.replaced += 1,
                HistoryStatus::DryRunSaved => c.dry_run += 1,
                HistoryStatus::Skipped => c.skipped += 1,
                HistoryStatus::Failed => c.failed += 1,
            }
        }
        c
    }

    fn total(&self) -> usize {
        self.replaced + self.dry_run + self.skipped + self.failed
    }
}

fn matches_status(filter: HistoryStatusFilter, status: HistoryStatus) -> bool {
    match filter {
        HistoryStatusFilter::All => true,
        HistoryStatusFilter::Replaced => status == HistoryStatus::Replaced,
        HistoryStatusFilter::DryRunSaved => status == HistoryStatus::DryRunSaved,
        HistoryStatusFilter::Skipped => status == HistoryStatus::Skipped,
        HistoryStatusFilter::Failed => status == HistoryStatus::Failed,
    }
}

/// Kurze Zeitangabe: nur Uhrzeit, wenn heute; sonst Datum und Uhrzeit.
fn format_since(t: DateTime<Local>, lang: AppLanguage) -> String {
    if t.date_naive() == Local::now().date_naive() {
        t.format("%H:%M").to_string()
    } else {
        match lang {
            AppLanguage::De => t.format("%d.%m., %H:%M").to_string(),
            AppLanguage::En => t.format("%m/%d, %H:%M").to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum HistoryMsg {
    SetTab(HistoryTab),
    QueryChanged(String),
    StatusFilterChanged(HistoryStatusFilter),
    ScopeChanged(HistoryScope),
    ToggleSort(HistorySortField),
    PageChanged(usize),
    PageSizeChanged(usize),
    RetryFailedHistory,
    RequestClearHistory,
    RequestResetStats,
    ResetSessionSaved,
    RequestClearSkipList,
    RevealPath(String),
    RetryHistoryEntry(String),
    OpenLogModal(String),
    RemoveSkipEntry(String),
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
        SkipReason::NameCollision | SkipReason::DolbyVision => Tone::Accent,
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
        .map(|c| format!("CQ {}", format_cq(c, lang)))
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

/// Farbiger Punkt für die Filter-Knöpfe (gleiche Farbe wie das Status-Badge in der Tabelle).
fn status_dot<'a>(color: Color) -> Element<'a, HistoryMsg> {
    container(Space::new().width(Length::Fixed(8.0)).height(Length::Fixed(8.0)))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                radius: 4.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// Anklickbarer Zähler: zeigt die Anzahl und filtert die Liste darauf.
/// Ein zweiter Klick auf den aktiven Zähler zeigt wieder alle Einträge.
fn status_chip<'a>(
    state: &HistoryViewState,
    filter: HistoryStatusFilter,
    label: &'a str,
    count: usize,
    dot: Option<Color>,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, HistoryMsg> {
    let active = state.status_filter == filter;
    let mut content = Row::new().spacing(6).align_y(Alignment::Center);
    if let Some(c) = dot {
        content = content.push(status_dot(c));
    }
    content = content
        .push(text(label).size(12))
        .push(text(format_decimal(count as f64, 0, lang)).size(12).font(MONO_FONT));

    let mut b = button(content)
        .padding([5, 10])
        .style(chip_button_style(tokens, active));
    if active && filter != HistoryStatusFilter::All {
        b = b.on_press(HistoryMsg::StatusFilterChanged(HistoryStatusFilter::All));
    } else if count > 0 || filter == HistoryStatusFilter::All {
        b = b.on_press(HistoryMsg::StatusFilterChanged(filter));
    }
    b.into()
}

/// Kachel für einen Platz-Zähler mit eigenem „Leeren“-Knopf.
fn savings_tile<'a>(
    label: String,
    label_tip: String,
    bytes: i64,
    on_reset: HistoryMsg,
    reset_tip: &'a str,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, HistoryMsg> {
    let mut reset_btn = button(render_icon(Icon::RotateCcw, 13.0, tokens.text_muted))
        .padding(4)
        .style(icon_button_style(tokens));
    if bytes != 0 {
        reset_btn = reset_btn.on_press(on_reset);
    }

    container(
        row![
            column![
                tooltip_wrap(text(label).size(12).color(tokens.text_muted), label_tip, tokens),
                text(format_gb_precise(bytes, lang))
                    .size(20)
                    .font(MONO_FONT)
                    .color(tokens.text),
            ]
            .spacing(2)
            .width(Length::Fill),
            tooltip_wrap(reset_btn, reset_tip, tokens),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([10, 14])
    .style(card_style(tokens))
    .into()
}

pub fn view<'a>(
    state: &'a HistoryViewState,
    history: &'a [JobHistoryEntry],
    skip_list: &'a [SkipListEntry],
    summary: Option<&'a DashboardSummary>,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, HistoryMsg> {
    // `history` kommt neueste zuerst aus der Datenbank: die Einträge seit Programmstart
    // stehen also am Anfang der Liste.
    let since_start_len = entries_since(history, state.session_started_at);
    let scoped: &[JobHistoryEntry] = match state.scope {
        HistoryScope::SinceStart => &history[..since_start_len],
        HistoryScope::All => history,
    };
    let counts = StatusCounts::of(scoped);
    let failed_all = match state.scope {
        HistoryScope::All => counts.failed,
        HistoryScope::SinceStart => StatusCounts::of(history).failed,
    };

    let mut header_actions = Row::new().spacing(8).align_y(Alignment::Center);
    header_actions = header_actions
        .push(
            button(
                text(format!(
                    "{} ({})",
                    pick(lang, "Verlauf", "History"),
                    format_decimal(history.len() as f64, 0, lang)
                ))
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
                text(format!(
                    "{} ({})",
                    pick(lang, "Merkliste", "Skip List"),
                    format_decimal(skip_list.len() as f64, 0, lang)
                ))
                .size(12),
            )
            .padding([5, 10])
            .style(chip_button_style(
                tokens,
                state.active_tab == HistoryTab::SkipList,
            ))
            .on_press(HistoryMsg::SetTab(HistoryTab::SkipList)),
        );

    if state.active_tab == HistoryTab::History && failed_all > 0 {
        header_actions = header_actions.push(tooltip_wrap(
            button(
                row![
                    render_icon(Icon::RotateCcw, 13.0, tokens.text),
                    text(match lang {
                        AppLanguage::De => format!("Fehler neu starten ({failed_all})"),
                        AppLanguage::En => format!("Retry Failed ({failed_all})"),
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
                "Löscht die Liste. Die Platz-Zähler bleiben erhalten.",
                "Deletes the list. The space counters are kept.",
            ),
            tokens,
        ));
    }

    if state.active_tab == HistoryTab::SkipList && !skip_list.is_empty() {
        header_actions = header_actions.push(tooltip_wrap(
            button(
                row![
                    render_icon(Icon::Trash, 13.0, tokens.status_err),
                    text(pick(lang, "Merkliste leeren", "Clear Skip List")).size(12),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .style(danger_button_style(tokens))
            .on_press(HistoryMsg::RequestClearSkipList),
            pick(
                lang,
                "Alle Einträge entfernen. Beim nächsten Scan werden die Videos neu geprüft.",
                "Remove all entries. The videos are checked again on the next scan.",
            ),
            tokens,
        ));
    }

    let header = container(
        row![
            column![
                text(pick(lang, "Verlauf & Statistik", "History & Stats"))
                    .size(16)
                    .color(tokens.text),
                text(pick(
                    lang,
                    "Fertige Videos, eingesparter Platz, Fehler-Logs und Merkliste.",
                    "Finished videos, space saved, error logs, and skip list.",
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

    let search_input = text_input(
        pick(lang, "Dateiname oder Pfad suchen...", "Search filename or path..."),
        &state.query,
    )
    .on_input(HistoryMsg::QueryChanged)
    .size(12)
    .padding([6, 9])
    .width(Length::Fixed(260.0))
    .style(text_input_style(tokens));

    if state.active_tab == HistoryTab::History {
        // Platz-Zähler: seit Programmstart und gesamt, getrennt leerbar
        let session_label = if state.session_saved_was_reset {
            match lang {
                AppLanguage::De => format!(
                    "Eingespart seit {}",
                    format_since(state.session_saved_since, lang)
                ),
                AppLanguage::En => format!(
                    "Saved since {}",
                    format_since(state.session_saved_since, lang)
                ),
            }
        } else {
            pick(lang, "Eingespart seit Programmstart", "Saved since app start").to_string()
        };
        let session_tip = match lang {
            AppLanguage::De => format!(
                "Zählt ab {}. Wird beim nächsten Programmstart wieder bei 0 begonnen.",
                format_since(state.session_saved_since, lang)
            ),
            AppLanguage::En => format!(
                "Counting since {}. Starts again at 0 the next time the app starts.",
                format_since(state.session_saved_since, lang)
            ),
        };
        let lifetime_bytes = summary.map(|s| s.total_saved_bytes).unwrap_or(0);
        let reset_at = summary.and_then(|s| s.stats_reset_at.as_deref());
        let lifetime_label = match reset_at {
            Some(ts) => match lang {
                AppLanguage::De => format!("Eingespart seit {}", format_timestamp(ts, lang)),
                AppLanguage::En => format!("Saved since {}", format_timestamp(ts, lang)),
            },
            None => pick(lang, "Eingespart seit Installation", "Saved since installation")
                .to_string(),
        };
        let lifetime_tip = pick(
            lang,
            "Bleibt auch nach Neustart und nach „Verlauf leeren“ erhalten.",
            "Kept across restarts and when clearing the history.",
        )
        .to_string();

        root = root.push(
            row![
                savings_tile(
                    session_label,
                    session_tip,
                    state.session_saved_bytes,
                    HistoryMsg::ResetSessionSaved,
                    pick(lang, "Diesen Zähler auf 0 setzen", "Reset this counter to 0"),
                    lang,
                    tokens,
                ),
                savings_tile(
                    lifetime_label,
                    lifetime_tip,
                    lifetime_bytes,
                    HistoryMsg::RequestResetStats,
                    pick(
                        lang,
                        "Diesen Zähler auf 0 setzen (fragt vorher nach)",
                        "Reset this counter to 0 (asks first)",
                    ),
                    lang,
                    tokens,
                ),
            ]
            .spacing(14),
        );

        // Zeitraum + Suche, darunter die anklickbaren Zähler
        let scope_btn = |scope: HistoryScope, label: &'a str, count: usize, tip: String| {
            tooltip_wrap(
                button(
                    row![
                        text(label).size(12),
                        text(format_decimal(count as f64, 0, lang))
                            .size(12)
                            .font(MONO_FONT),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([5, 10])
                .style(chip_button_style(tokens, state.scope == scope))
                .on_press(HistoryMsg::ScopeChanged(scope)),
                tip,
                tokens,
            )
        };
        let start_local: DateTime<Local> = state.session_started_at.with_timezone(&Local);
        let scope_row = row![
            scope_btn(
                HistoryScope::SinceStart,
                pick(lang, "Seit Programmstart", "Since app start"),
                since_start_len,
                match lang {
                    AppLanguage::De => format!(
                        "Nur Videos, die seit dem Start um {} fertig wurden",
                        format_since(start_local, lang)
                    ),
                    AppLanguage::En => format!(
                        "Only videos finished since the app started at {}",
                        format_since(start_local, lang)
                    ),
                },
            ),
            scope_btn(
                HistoryScope::All,
                pick(lang, "Gesamter Verlauf", "Entire history"),
                history.len(),
                pick(lang, "Alle gespeicherten Einträge", "All saved entries").to_string(),
            ),
            Space::new().width(Length::Fill),
            search_input,
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let chips_row = row![
            status_chip(
                state,
                HistoryStatusFilter::All,
                pick(lang, "Alle", "All"),
                counts.total(),
                None,
                lang,
                tokens,
            ),
            status_chip(
                state,
                HistoryStatusFilter::Replaced,
                pick(lang, "Ersetzt", "Replaced"),
                counts.replaced,
                Some(tokens.status_ok),
                lang,
                tokens,
            ),
            status_chip(
                state,
                HistoryStatusFilter::DryRunSaved,
                pick(lang, "Testmodus", "Dry-Run"),
                counts.dry_run,
                Some(tokens.accent),
                lang,
                tokens,
            ),
            status_chip(
                state,
                HistoryStatusFilter::Skipped,
                pick(lang, "Übersprungen", "Skipped"),
                counts.skipped,
                Some(tokens.status_warn),
                lang,
                tokens,
            ),
            status_chip(
                state,
                HistoryStatusFilter::Failed,
                pick(lang, "Fehler", "Failed"),
                counts.failed,
                Some(tokens.status_err),
                lang,
                tokens,
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        root = root.push(
            container(column![scope_row, chips_row].spacing(10))
                .width(Length::Fill)
                .padding([10, 14])
                .style(card_style(tokens)),
        );
    } else {
        root = root.push(row![search_input].align_y(Alignment::Center));
    }

    let q_lower = state.query.trim().to_lowercase();

    match state.active_tab {
        HistoryTab::History => {
            let mut filtered: Vec<&JobHistoryEntry> = scoped
                .iter()
                .filter(|h| {
                    if !matches_status(state.status_filter, h.status) {
                        return false;
                    }
                    if q_lower.is_empty() {
                        return true;
                    }
                    h.file_name.to_lowercase().contains(&q_lower)
                        || h.source_path.to_lowercase().contains(&q_lower)
                })
                .collect();

            // Nach Zeit ist die Liste schon sortiert (neueste zuerst) – spart bei
            // großen Verläufen das Sortieren bei jedem Neuzeichnen.
            if state.sort_field == HistorySortField::FinishedAt {
                if state.sort_dir == SortDir::Asc {
                    filtered.reverse();
                }
            } else {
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
            }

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
                let empty_msg = if history.is_empty() {
                    pick(lang, "Noch keine Verlaufseinträge vorhanden.", "No history entries yet.")
                } else if scoped.is_empty() {
                    pick(
                        lang,
                        "Seit dem Programmstart ist noch kein Video fertig geworden.",
                        "No video has finished since the app started.",
                    )
                } else {
                    pick(
                        lang,
                        "Keine Einträge für diese Auswahl.",
                        "No entries match this selection.",
                    )
                };
                table_col = table_col.push(
                    container(
                        text(empty_msg)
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
                            .map(|c| format_cq(c, lang))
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
                        text(if skip_list.is_empty() {
                            pick(lang, "Keine Einträge auf der Merkliste.", "No entries on the Skip List.")
                        } else {
                            pick(lang, "Keine Einträge für diese Suche.", "No entries match this search.")
                        })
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
                        tooltip_wrap(
                            button(
                                row![
                                    render_icon(Icon::RotateCcw, 12.0, tokens.text),
                                    text(pick(lang, "Entfernen", "Remove")).size(11),
                                ]
                                .spacing(4)
                                .align_y(Alignment::Center),
                            )
                            .padding([4, 8])
                            .style(secondary_button_style(tokens))
                            .on_press(HistoryMsg::RemoveSkipEntry(item.source_path.clone())),
                            pick(
                                lang,
                                "Von der Merkliste nehmen – wird beim nächsten Scan neu geprüft",
                                "Take off the Skip List – checked again on the next scan",
                            ),
                            tokens,
                        ),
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

    fn entry_at(status: HistoryStatus, finished_at: &str) -> JobHistoryEntry {
        let mut e = dummy_history_entry(status, None, None);
        e.finished_at = finished_at.to_string();
        e
    }

    #[test]
    fn session_counter_counts_only_growth_and_survives_lifetime_reset() {
        let mut st = HistoryViewState::default();
        st.observe_lifetime_saved(1_000); // Stand beim Programmstart
        assert_eq!(st.session_saved_bytes, 0);
        st.observe_lifetime_saved(1_500);
        st.observe_lifetime_saved(1_500);
        assert_eq!(st.session_saved_bytes, 500);
        // Gesamtzähler wird geleert: Sitzungszähler bleibt
        st.observe_lifetime_saved(0);
        assert_eq!(st.session_saved_bytes, 500);
        st.observe_lifetime_saved(200);
        assert_eq!(st.session_saved_bytes, 700);
        // Sitzungszähler leeren: Gesamtzähler läuft getrennt weiter
        st.reset_session_saved();
        assert_eq!(st.session_saved_bytes, 0);
        assert!(st.session_saved_was_reset);
        st.observe_lifetime_saved(260);
        assert_eq!(st.session_saved_bytes, 60);
    }

    #[test]
    fn entries_since_counts_newest_prefix() {
        let since = DateTime::parse_from_rfc3339("2026-12-20T10:00:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        let history = vec![
            entry_at(HistoryStatus::Replaced, "2026-12-20T12:00:00.5+00:00"),
            entry_at(HistoryStatus::Skipped, "2026-12-20T11:00:00+01:00"), // = 10:00 UTC
            entry_at(HistoryStatus::Failed, "2026-12-20T09:59:59+00:00"),
            entry_at(HistoryStatus::Replaced, "2026-12-19T08:00:00+00:00"),
        ];
        assert_eq!(entries_since(&history, since), 2);
        assert_eq!(entries_since(&[], since), 0);
    }

    #[test]
    fn status_counts_and_filter_agree() {
        let history = vec![
            entry_at(HistoryStatus::Replaced, "2026-12-20T12:00:00+00:00"),
            entry_at(HistoryStatus::Replaced, "2026-12-20T11:00:00+00:00"),
            entry_at(HistoryStatus::DryRunSaved, "2026-12-20T10:00:00+00:00"),
            entry_at(HistoryStatus::Skipped, "2026-12-20T09:00:00+00:00"),
            entry_at(HistoryStatus::Failed, "2026-12-20T08:00:00+00:00"),
        ];
        let c = StatusCounts::of(&history);
        assert_eq!(
            c,
            StatusCounts {
                replaced: 2,
                dry_run: 1,
                skipped: 1,
                failed: 1
            }
        );
        assert_eq!(c.total(), 5);
        for (filter, expected) in [
            (HistoryStatusFilter::All, 5),
            (HistoryStatusFilter::Replaced, 2),
            (HistoryStatusFilter::DryRunSaved, 1),
            (HistoryStatusFilter::Skipped, 1),
            (HistoryStatusFilter::Failed, 1),
        ] {
            let n = history
                .iter()
                .filter(|h| matches_status(filter, h.status))
                .count();
            assert_eq!(n, expected);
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
