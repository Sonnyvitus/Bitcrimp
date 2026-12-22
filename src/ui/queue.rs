use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Local};
use iced::widget::{
    Column, Row, Space, button, checkbox, column, container, pick_list, row, text, text_input,
    toggler,
};
use iced::widget::text::Wrapping;
use iced::{Alignment, Element, Length};

use crate::media::scanner::{ScanPhase, ScanProgress, ScanReport};
use crate::models::{
    ActiveWorkerSnapshot, AppLanguage, AppSettings, QueueJob, QueueStatus, WatchCycleReport,
    WatchedFolder,
};
use crate::ui::i18n::{
    format_decimal, format_size_short, format_status_note, format_step_label, pick,
};
use crate::ui::icons::{Icon, render_icon};
use crate::ui::theme::{
    CARD_GAP, PaletteTokens, TEXT_BODY, TEXT_HEAD, TEXT_SMALL, Tone, card_style, checkbox_style,
    dropzone_card_style, icon_button_style, link_button_style, menu_style, pick_list_style,
    primary_button_style, secondary_button_style, subtle_card_style, table_row_style,
    text_input_style, toggler_style,
};
use crate::ui::widgets::{
    action_button, badge, divider, heading, icon_action, muted, page_header, pagination_bar,
    progress_bar, segments, sort_header, tooltip_wrap,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueStatusFilter {
    All,
    Pending,
    Active,
}

impl QueueStatusFilter {
    pub fn label(self, lang: AppLanguage) -> &'static str {
        match self {
            Self::All => pick(lang, "Alle", "All"),
            Self::Pending => pick(lang, "Wartend", "Waiting"),
            Self::Active => pick(lang, "In Arbeit", "In progress"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueSortField {
    Order,
    Name,
    Resolution,
    Size,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDir {
    Asc,
    Desc,
}

impl SortDir {
    pub fn toggle(self) -> Self {
        match self {
            Self::Asc => Self::Desc,
            Self::Desc => Self::Asc,
        }
    }
}

#[derive(Debug, Clone)]
pub struct QueueViewState {
    pub unc_input: String,
    pub watch_input: String,
    pub watch_expanded: bool,
    pub query: String,
    pub status_filter: QueueStatusFilter,
    pub sort_field: QueueSortField,
    pub sort_dir: SortDir,
    pub page: usize,
    pub page_size: usize,
    pub selected_ids: HashSet<String>,
    pub last_clicked_id: Option<String>,
    pub is_drag_over: bool,
}

impl Default for QueueViewState {
    fn default() -> Self {
        Self {
            unc_input: String::new(),
            watch_input: String::new(),
            watch_expanded: false,
            query: String::new(),
            status_filter: QueueStatusFilter::All,
            sort_field: QueueSortField::Order,
            sort_dir: SortDir::Asc,
            page: 1,
            page_size: 100,
            selected_ids: HashSet::new(),
            last_clicked_id: None,
            is_drag_over: false,
        }
    }
}

#[derive(Debug, Clone)]
pub enum QueueMsg {
    ChooseFolders,
    UncInputChanged(String),
    ScanUncSubmit,
    DismissScanReport,
    ToggleWatchExpanded,
    WatchChooseFolders,
    WatchInputChanged(String),
    WatchAddInputSubmit,
    WatchToggleFolder(String, bool),
    WatchRemoveFolder(String),
    WatchScanAllNow,
    WatchScanFolderNow(String),
    WatchToggleEnabled(bool),
    WatchIntervalChanged(u32),
    WatchToggleOnStartup(bool),
    WatchToggleAutoStart(bool),
    DismissWatchReport,
    QueryChanged(String),
    StatusFilterChanged(QueueStatusFilter),
    ToggleSort(QueueSortField),
    PageChanged(usize),
    PageSizeChanged(usize),
    ToggleSelectAll(Vec<String>),
    ToggleSelectRow(String, Vec<String>),
    MoveSelectedToFront(Vec<String>),
    MoveSelectedToBack(Vec<String>),
    RetrySelected(Vec<String>),
    RemoveSelected(Vec<String>),
    RequestClearQueue(usize),
    RevealPath(String),
    TogglePriority(String, i32),
    MoveJob(String, &'static str),
    SkipJob(String),
    RetryJob(String),
    RemoveJob(String),
}

pub fn is_active_status(status: QueueStatus) -> bool {
    matches!(
        status,
        QueueStatus::Analyzing
            | QueueStatus::Staging
            | QueueStatus::Encoding
            | QueueStatus::Verifying
            | QueueStatus::CopyingBack
    )
}

pub fn status_tone(status: QueueStatus) -> Tone {
    match status {
        QueueStatus::Completed => Tone::Ok,
        QueueStatus::Failed => Tone::Err,
        QueueStatus::Skipped | QueueStatus::Paused => Tone::Warn,
        QueueStatus::Analyzing
        | QueueStatus::Staging
        | QueueStatus::Encoding
        | QueueStatus::Verifying
        | QueueStatus::CopyingBack => Tone::Accent,
        QueueStatus::Pending => Tone::Neutral,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WatchIntervalOption(u32, String);

impl std::fmt::Display for WatchIntervalOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

fn format_local_time_short(rfc3339: &str) -> String {
    DateTime::parse_from_rfc3339(rfc3339)
        .map(|dt| dt.with_timezone(&Local).format("%H:%M").to_string())
        .unwrap_or_else(|_| rfc3339.to_string())
}

#[allow(clippy::too_many_arguments)]
fn watched_folders_card<'a>(
    state: &'a QueueViewState,
    watched_folders: &'a [WatchedFolder],
    settings: &'a AppSettings,
    scanning: bool,
    watch_scanning: bool,
    last_watch_report: Option<&'a WatchCycleReport>,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, QueueMsg> {
    let busy = scanning || watch_scanning;
    let enabled_count = watched_folders.iter().filter(|f| f.enabled).count();
    let total_count = watched_folders.len();

    let (status_label, status_tone) = if watch_scanning {
        (
            pick(lang, "Prüfe Ordner...", "Checking folders...").to_string(),
            Tone::Accent,
        )
    } else if total_count == 0 {
        (pick(lang, "0 Ordner", "0 folders").to_string(), Tone::Neutral)
    } else if !settings.watch_enabled || enabled_count == 0 {
        (
            format!(
                "{total_count} · {}",
                pick(lang, "Pausiert", "Paused")
            ),
            Tone::Warn,
        )
    } else {
        (
            format!(
                "{enabled_count} {} · {} {} {}",
                pick(lang, "aktiv", "active"),
                pick(lang, "alle", "every"),
                settings.watch_interval_mins,
                pick(lang, "Min.", "min"),
            ),
            Tone::Ok,
        )
    };

    let chevron = if state.watch_expanded {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };

    let toggle_header_btn = button(
        row![
            render_icon(chevron, 14.0, tokens.text_muted),
            heading(pick(lang, "Überwachte Ordner", "Watched folders"), tokens),
            badge(status_label, status_tone, tokens),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([4, 0])
    .style(link_button_style(tokens))
    .on_press(QueueMsg::ToggleWatchExpanded);

    let mut check_now_btn = action_button(Icon::Refresh, pick(lang, "Jetzt prüfen", "Check now"), tokens.text)
        .style(secondary_button_style(tokens));
    if !busy && enabled_count > 0 {
        check_now_btn = check_now_btn.on_press(QueueMsg::WatchScanAllNow);
    }

    let mut add_folder_btn = action_button(Icon::FolderPlus, pick(lang, "Ordner hinzufügen", "Add folder"), tokens.text)
        .style(secondary_button_style(tokens));
    if !busy {
        add_folder_btn = add_folder_btn.on_press(QueueMsg::WatchChooseFolders);
    }

    let top_row = row![
        toggle_header_btn,
        Space::new().width(Length::Fill),
        check_now_btn,
        add_folder_btn,
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut card_col = Column::new().spacing(10).push(top_row);

    // Kompakter Ergebnis-Hinweis nach letztem Watch-Durchlauf (auch eingeklappt sichtbar bei Funden/Fehlern)
    if let Some(rep) = last_watch_report
        && (rep.total_enqueued > 0 || rep.folders_failed > 0 || state.watch_expanded)
    {
        let mut msg = format!(
            "{}: {} {} · +{} {}",
            pick(lang, "Überwachung", "Watch check"),
            rep.folders_checked,
            pick(lang, "Ordner geprüft", "folders checked"),
            rep.total_enqueued,
            pick(lang, "neu eingereiht", "newly queued"),
        );
        if rep.total_skipped_processed > 0 {
            msg.push_str(&format!(
                " · {} {}",
                rep.total_skipped_processed,
                pick(lang, "bereits verarbeitet", "already processed"),
            ));
        }
        if rep.total_skipped_unstable > 0 {
            msg.push_str(&format!(
                " · {} {}",
                rep.total_skipped_unstable,
                pick(lang, "noch aktiv (später)", "still writing (later)"),
            ));
        }
        if rep.auto_started {
            msg.push_str(&format!(
                " · {}",
                pick(lang, "Verarbeitung automatisch gestartet", "Processing auto-started"),
            ));
        }
        if rep.folders_failed > 0 {
            msg.push_str(&format!(
                " · {} {}",
                rep.folders_failed,
                pick(lang, "nicht erreichbar", "unreachable"),
            ));
        }

        let tone_color = if rep.folders_failed > 0 {
            tokens.status_err
        } else if rep.total_enqueued > 0 {
            tokens.status_ok
        } else {
            tokens.text_muted
        };

        card_col = card_col.push(
            container(
                row![
                    text(msg).size(TEXT_SMALL).color(tone_color).width(Length::Fill),
                    button(render_icon(Icon::X, 15.0, tokens.text_muted))
                        .padding(3)
                        .style(icon_button_style(tokens))
                        .on_press(QueueMsg::DismissWatchReport),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 12])
            .style(subtle_card_style(tokens)),
        );
    }

    if state.watch_expanded {
        let interval_choices: Vec<WatchIntervalOption> = [5_u32, 15, 30, 60]
            .into_iter()
            .map(|m| {
                WatchIntervalOption(
                    m,
                    format!(
                        "{} {m} {}",
                        pick(lang, "Alle", "Every"),
                        pick(lang, "Min.", "min"),
                    ),
                )
            })
            .collect();
        let selected_interval = interval_choices
            .iter()
            .find(|o| o.0 == settings.watch_interval_mins)
            .cloned()
            .unwrap_or_else(|| {
                WatchIntervalOption(
                    settings.watch_interval_mins,
                    format!(
                        "{} {} {}",
                        pick(lang, "Alle", "Every"),
                        settings.watch_interval_mins,
                        pick(lang, "Min.", "min"),
                    ),
                )
            });

        let auto_start_help = tooltip_wrap(
            render_icon(Icon::HelpCircle, 15.0, tokens.text_muted),
            pick(
                lang,
                "Startet die Verarbeitung automatisch, sobald die Überwachung neue Videos in die Liste setzt.",
                "Automatically starts processing whenever folder watching queues new videos.",
            ),
            tokens,
        );

        let controls_bar = container(
            row![
                toggler(settings.watch_enabled)
                    .label(pick(lang, "Automatisch überwachen", "Auto-watch"))
                    .size(20)
                    .spacing(8)
                    .text_size(TEXT_BODY)
                    .style(toggler_style(tokens))
                    .on_toggle(QueueMsg::WatchToggleEnabled),
                pick_list(
                    interval_choices,
                    Some(selected_interval),
                    |opt: WatchIntervalOption| QueueMsg::WatchIntervalChanged(opt.0),
                )
                .text_size(TEXT_BODY)
                .padding([4, 8])
                .style(pick_list_style(tokens))
                .menu_style(menu_style(tokens)),
                toggler(settings.watch_scan_on_startup)
                    .label(pick(lang, "Beim Start prüfen", "Check on startup"))
                    .size(20)
                    .spacing(8)
                    .text_size(TEXT_BODY)
                    .style(toggler_style(tokens))
                    .on_toggle(QueueMsg::WatchToggleOnStartup),
                row![
                    toggler(settings.watch_auto_start)
                    .label(pick(lang, "Automatisch starten", "Auto-start"))
                    .size(20)
                    .spacing(8)
                    .text_size(TEXT_BODY)
                    .style(toggler_style(tokens))
                        .on_toggle(QueueMsg::WatchToggleAutoStart),
                    auto_start_help,
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([8, 12])
        .style(subtle_card_style(tokens));

        card_col = card_col.push(controls_bar);

        // Pfad / UNC manuell dauerhaft eintragen
        let can_add_input = !busy && !state.watch_input.trim().is_empty();
        let mut watch_input = text_input(
            pick(
                lang,
                r"Pfad dauerhaft eintragen, z. B. \\NAS\Filme\Neu oder D:\Videos",
                r"Add folder permanently, e.g. \\NAS\Movies\New or D:\Videos",
            ),
            &state.watch_input,
        )
        .on_input(QueueMsg::WatchInputChanged)
        .size(TEXT_BODY)
        .padding([8, 12])
        .width(Length::Fill)
        .style(text_input_style(tokens));
        if can_add_input {
            watch_input = watch_input.on_submit(QueueMsg::WatchAddInputSubmit);
        }

        let mut add_input_btn = button(text(pick(lang, "Eintragen", "Add")).size(TEXT_BODY))
            .padding([8, 12])
            .style(secondary_button_style(tokens));
        if can_add_input {
            add_input_btn = add_input_btn.on_press(QueueMsg::WatchAddInputSubmit);
        }

        card_col = card_col.push(
            row![watch_input, add_input_btn]
                .spacing(8)
                .align_y(Alignment::Center),
        );

        // Liste der eingetragenen Ordner
        if watched_folders.is_empty() {
            card_col = card_col.push(
                text(pick(
                    lang,
                    "Noch keine überwachten Ordner eingetragen. Bereits verarbeitete Videos, erzeugte Ausgaben, Einträge auf der Merkliste sowie gerade noch kopierte Dateien werden automatisch übersprungen.",
                    "No watched folders added yet. Already processed videos, generated outputs, skip-list entries, and files still being written are skipped automatically.",
                ))
                .size(TEXT_SMALL)
                .color(tokens.text_muted),
            );
        } else {
            let mut list_col = Column::new().spacing(6);
            for folder in watched_folders {
                let status_text: Element<'a, QueueMsg> = if let Some(err) = &folder.last_error {
                    text(err.as_str()).size(TEXT_SMALL).color(tokens.status_err).into()
                } else if let Some(ts) = &folder.last_scanned_at {
                    let time_str = format_local_time_short(ts);
                    let summary = if folder.last_new_count > 0 {
                        format!(
                            "{} {time_str} · +{} {} ({} {})",
                            pick(lang, "Zuletzt:", "Last:"),
                            folder.last_new_count,
                            pick(lang, "neu", "new"),
                            folder.last_total_files,
                            pick(lang, "Videos", "videos"),
                        )
                    } else {
                        format!(
                            "{} {time_str} · {} ({} {})",
                            pick(lang, "Zuletzt:", "Last:"),
                            pick(lang, "Keine neuen Videos", "No new videos"),
                            folder.last_total_files,
                            pick(lang, "Videos", "videos"),
                        )
                    };
                    text(summary).size(TEXT_SMALL).color(tokens.text_muted).into()
                } else {
                    text(pick(lang, "Noch nicht geprüft", "Not checked yet"))
                        .size(TEXT_SMALL)
                        .color(tokens.text_muted)
                        .into()
                };

                let folder_id_toggle = folder.id.clone();
                let folder_id_scan = folder.id.clone();
                let folder_id_remove = folder.id.clone();
                let folder_path_open = folder.path.clone();

                let mut scan_one_btn = button(render_icon(Icon::Refresh, 15.0, tokens.text_muted))
                    .padding(4)
                    .style(icon_button_style(tokens));
                if !busy {
                    scan_one_btn = scan_one_btn.on_press(QueueMsg::WatchScanFolderNow(folder_id_scan));
                }

                let open_btn = button(render_icon(Icon::FolderOpen, 15.0, tokens.text_muted))
                    .padding(4)
                    .style(icon_button_style(tokens))
                    .on_press(QueueMsg::RevealPath(folder_path_open));

                let remove_btn = button(render_icon(Icon::Trash, 15.0, tokens.text_muted))
                    .padding(4)
                    .style(icon_button_style(tokens))
                    .on_press(QueueMsg::WatchRemoveFolder(folder_id_remove));

                let row_content = row![
                    toggler(folder.enabled)
                        .size(20)
                        .style(toggler_style(tokens))
                        .on_toggle(move |val| QueueMsg::WatchToggleFolder(
                            folder_id_toggle.clone(),
                            val
                        )),
                    column![
                        text(&folder.path)
                            .size(TEXT_BODY)
                            .color(if folder.enabled {
                                tokens.text
                            } else {
                                tokens.text_muted
                            }),
                        status_text,
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    tooltip_wrap(
                        scan_one_btn,
                        pick(lang, "Diesen Ordner jetzt prüfen", "Check this folder now"),
                        tokens,
                    ),
                    tooltip_wrap(
                        open_btn,
                        pick(lang, "Im Explorer öffnen", "Open in Explorer"),
                        tokens,
                    ),
                    tooltip_wrap(
                        remove_btn,
                        pick(
                            lang,
                            "Aus Überwachung entfernen (löscht keine Dateien)",
                            "Remove from watched folders (does not delete files)"
                        ),
                        tokens,
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                list_col = list_col.push(
                    container(row_content)
                        .width(Length::Fill)
                        .padding([10, 12])
                        .style(subtle_card_style(tokens)),
                );
            }
            card_col = card_col.push(list_col);
        }
    }

    container(card_col)
        .width(Length::Fill)
        .padding([12, 16])
        .style(card_style(tokens))
        .into()
}

/// Platz für alle Symbol-Knöpfe einer Zeile.
const ACTIONS_WIDTH: f32 = 164.0;

#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    state: &'a QueueViewState,
    jobs: &'a [QueueJob],
    watched_folders: &'a [WatchedFolder],
    settings: &'a AppSettings,
    scanning: bool,
    watch_scanning: bool,
    scan_progress: Option<&'a ScanProgress>,
    last_scan_report: Option<&'a ScanReport>,
    last_watch_report: Option<&'a WatchCycleReport>,
    output_path_by_source: &'a HashMap<String, String>,
    active_workers: &'a [ActiveWorkerSnapshot],
    anim_phase: f32,
    width: f32,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, QueueMsg> {
    // Die DB kennt während der Verarbeitung nur „Analysiert“ (SSD-schonend wird nur der Start
    // gespeichert). Der echte Schritt kommt live aus dem Scheduler.
    let live_step: HashMap<&str, QueueStatus> = active_workers
        .iter()
        .map(|w| (w.job_id.as_str(), w.step))
        .collect();
    let status_of = |j: &QueueJob| -> QueueStatus {
        live_step.get(j.id.as_str()).copied().unwrap_or(j.status)
    };
    let choose_btn = action_button(
        Icon::FolderPlus,
        if scanning {
            pick(lang, "Suche läuft...", "Searching...")
        } else {
            pick(lang, "Ordner wählen", "Choose folder")
        },
        tokens.accent_fg,
    )
    .style(primary_button_style(tokens))
    .on_press_maybe((!scanning).then_some(QueueMsg::ChooseFolders));

    let can_scan_unc = !scanning && !state.unc_input.trim().is_empty();
    let unc_input = text_input(
        pick(lang, r"oder Pfad: \\NAS\Filme", r"or path: \\NAS\Movies"),
        &state.unc_input,
    )
    .on_input(QueueMsg::UncInputChanged)
    .on_submit_maybe(can_scan_unc.then_some(QueueMsg::ScanUncSubmit))
    .size(TEXT_BODY)
    .padding([9, 12])
    .width(Length::Fixed(220.0))
    .style(text_input_style(tokens));

    let mut header_actions = row![unc_input].spacing(8).align_y(Alignment::Center);
    if can_scan_unc {
        header_actions = header_actions.push(
            button(text(pick(lang, "Hinzufügen", "Add")).size(TEXT_BODY))
                .padding([9, 14])
                .style(secondary_button_style(tokens))
                .on_press(QueueMsg::ScanUncSubmit),
        );
    }

    let active_count = jobs.iter().filter(|j| is_active_status(status_of(j))).count();
    let number = |n: usize| format_decimal(n as f64, 0, lang);
    let subtitle = if jobs.is_empty() {
        pick(
            lang,
            "Ziehe Ordner oder Videos einfach ins Fenster.",
            "Just drag folders or videos into the window.",
        )
        .to_string()
    } else {
        match lang {
            AppLanguage::De => format!(
                "{} warten, {} in Arbeit. Fertige Videos stehen im Verlauf.",
                number(jobs.len() - active_count),
                number(active_count)
            ),
            AppLanguage::En => format!(
                "{} waiting, {} in progress. Finished videos move to History.",
                number(jobs.len() - active_count),
                number(active_count)
            ),
        }
    };
    let mut header = Column::new().spacing(12).push(page_header(
        pick(lang, "Liste", "Queue"),
        muted(subtitle, tokens),
        header_actions.push(choose_btn),
        tokens,
    ));
    if state.is_drag_over {
        header = header.push(
            container(
                row![
                    render_icon(Icon::FolderPlus, 20.0, tokens.accent),
                    text(pick(
                        lang,
                        "Loslassen, um alles in die Liste aufzunehmen",
                        "Drop to add everything to the queue",
                    ))
                    .size(TEXT_HEAD)
                    .color(tokens.accent),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .center_x(Length::Fill)
            .padding(28)
            .style(dropzone_card_style(tokens, true)),
        );
    }

    let mut root = Column::new().spacing(CARD_GAP).push(header).push(
        watched_folders_card(
            state,
            watched_folders,
            settings,
            scanning,
            watch_scanning,
            last_watch_report,
            lang,
            tokens,
        ),
    );

    // Live-Scan-Fortschritt
    if (scanning || watch_scanning) && let Some(prog) = scan_progress {
        let is_discovering = prog.phase == ScanPhase::Discovering;
        let (title_text, right_text, pct_opt) = if is_discovering {
            (
                pick(
                    lang,
                    "Durchsuche Ordnerstruktur...",
                    "Scanning folder structure...",
                )
                .to_string(),
                format!(
                    "{} {}",
                    prog.discovered_files,
                    pick(lang, "gefunden", "found")
                ),
                None,
            )
        } else {
            let pct = if prog.total_files > 0 {
                ((prog.processed_files as f32 / prog.total_files as f32) * 100.0).min(100.0)
            } else {
                0.0
            };
            (
                pick(
                    lang,
                    "Reihe Videodateien ein (Schnell-Scan)...",
                    "Queueing video files (fast scan)...",
                )
                .to_string(),
                format!("{} / {} ({:.0}%)", prog.processed_files, prog.total_files, pct),
                Some(pct),
            )
        };

        let cur_file = prog.current_file.as_deref().unwrap_or_else(|| {
            pick(
                lang,
                "Warte auf Antwort vom Share...",
                "Waiting for share response...",
            )
        });
        let mut counts = format!(
            "+{} {} · {} {}",
            prog.enqueued_count,
            pick(lang, "eingereiht", "queued"),
            prog.skipped_count,
            pick(lang, "übersprungen", "skipped")
        );
        if prog.error_count > 0 {
            counts.push_str(&format!(
                " · {} {}",
                prog.error_count,
                pick(lang, "Fehler", "errors")
            ));
        }

        root = root.push(
            container(
                column![
                    row![
                        text(title_text).size(TEXT_BODY).color(tokens.text),
                        Space::new().width(Length::Fill),
                        text(right_text)
                            .size(TEXT_BODY)
                            .color(tokens.text_muted),
                    ]
                    .align_y(Alignment::Center),
                    progress_bar(
                        pct_opt,
                        anim_phase,
                        6.0,
                        tokens.accent,
                        tokens.surface_subtle,
                    ),
                    row![
                        text(format!("{} {cur_file}", pick(lang, "Aktuell:", "Current:")))
                            .size(TEXT_SMALL)
                            .color(tokens.text_muted)
                            .width(Length::Fill),
                        text(counts)
                            .size(TEXT_SMALL)
                            .color(tokens.text_muted),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                    text(&prog.folder_path)
                        .size(TEXT_SMALL)
                        .color(tokens.text_muted),
                ]
                .spacing(6),
            )
            .width(Length::Fill)
            .padding([10, 14])
            .style(card_style(tokens)),
        );
    }

    // Letzter Scan-Bericht
    if let Some(rep) = last_scan_report {
        let mut details = format!(
            "+{} {} · {}: {} · {}: {} · {}: {} · {}: {} · {}: {}",
            rep.enqueued_count,
            pick(lang, "eingereiht", "queued"),
            pick(lang, "Bereits in Liste", "Already queued"),
            rep.already_queued_count,
            pick(lang, "Codec übersprungen", "Codec skipped"),
            rep.skipped_codec_count,
            pick(lang, "Kollisionen", "Collisions"),
            rep.skipped_collision_count,
            pick(lang, "Disc-Ordner", "Disc folders"),
            rep.skipped_disc_count,
            pick(lang, "Merkliste", "Skip list"),
            rep.skipped_cached_count,
        );
        if rep.skipped_processed_count > 0 {
            details.push_str(&format!(
                " · {}: {}",
                pick(lang, "Bereits verarbeitet", "Already processed"),
                rep.skipped_processed_count
            ));
        }
        if rep.skipped_unstable_count > 0 {
            details.push_str(&format!(
                " · {}: {}",
                pick(lang, "Noch in Bearbeitung", "Still writing"),
                rep.skipped_unstable_count
            ));
        }
        if rep.skipped_tiny_count > 0 {
            details.push_str(&format!(
                " · {}: {}",
                pick(lang, "Zu klein (< 1 MB)", "Too small (< 1 MB)"),
                rep.skipped_tiny_count
            ));
        }
        if rep.error_count > 0 {
            details.push_str(&format!(
                " · {}: {}",
                pick(lang, "Fehler", "Errors"),
                rep.error_count
            ));
        }

        root = root.push(
            container(
                row![
                    column![
                        text(format!("Scan: {}", rep.folder_path))
                            .size(TEXT_BODY)
                            .color(tokens.text),
                        text(details).size(TEXT_SMALL).color(tokens.text_muted),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    button(render_icon(Icon::X, 14.0, tokens.text_muted))
                        .padding(4)
                        .style(icon_button_style(tokens))
                        .on_press(QueueMsg::DismissScanReport),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([10, 14])
            .style(card_style(tokens)),
        );
    }

    // Filtern & Sortieren
    let q_lower = state.query.trim().to_lowercase();
    let mut filtered: Vec<(usize, &QueueJob)> = jobs
        .iter()
        .enumerate()
        .filter(|(_, j)| {
            let status_ok = match state.status_filter {
                QueueStatusFilter::All => true,
                QueueStatusFilter::Pending => j.status == QueueStatus::Pending,
                QueueStatusFilter::Active => is_active_status(j.status),
            };
            if !status_ok {
                return false;
            }
            if q_lower.is_empty() {
                return true;
            }
            j.file_name.to_lowercase().contains(&q_lower)
                || j.source_path.to_lowercase().contains(&q_lower)
                || j.codec
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&q_lower)
        })
        .collect();

    filtered.sort_by(|(pos_a, a), (pos_b, b)| {
        let ord = match state.sort_field {
            // Die Datenbank liefert die Liste schon in der Reihenfolge der Bearbeitung.
            QueueSortField::Order => pos_a.cmp(pos_b),
            QueueSortField::Name => a
                .file_name
                .to_lowercase()
                .cmp(&b.file_name.to_lowercase()),
            QueueSortField::Resolution => {
                let ra = a.width.unwrap_or(0) as i64 * a.height.unwrap_or(0) as i64;
                let rb = b.width.unwrap_or(0) as i64 * b.height.unwrap_or(0) as i64;
                ra.cmp(&rb)
            }
            QueueSortField::Size => a.source_size_bytes.cmp(&b.source_size_bytes),
        };
        if state.sort_dir == SortDir::Asc {
            ord
        } else {
            ord.reverse()
        }
    });

    let total_filtered = filtered.len();
    let total_pages = total_filtered.div_ceil(state.page_size).max(1);
    let safe_page = state.page.clamp(1, total_pages);
    let start_idx = (safe_page - 1) * state.page_size;
    let visible_slice: Vec<(usize, &QueueJob)> = filtered
        .into_iter()
        .skip(start_idx)
        .take(state.page_size)
        .collect();

    let selectable_visible_ids: Vec<String> = visible_slice
        .iter()
        .map(|(_, j)| j)
        .filter(|j| !is_active_status(j.status))
        .map(|j| j.id.clone())
        .collect();

    let movable_selected_ids: Vec<String> = jobs
        .iter()
        .filter(|j| {
            state.selected_ids.contains(&j.id)
                && matches!(j.status, QueueStatus::Pending | QueueStatus::Paused)
        })
        .map(|j| j.id.clone())
        .collect();

    let retryable_selected_ids: Vec<String> = jobs
        .iter()
        .filter(|j| {
            state.selected_ids.contains(&j.id)
                && matches!(j.status, QueueStatus::Failed | QueueStatus::Skipped)
        })
        .map(|j| j.id.clone())
        .collect();

    let removable_selected_ids: Vec<String> = jobs
        .iter()
        .filter(|j| state.selected_ids.contains(&j.id) && !is_active_status(j.status))
        .map(|j| j.id.clone())
        .collect();

    let deletable_total_count = jobs.iter().filter(|j| !is_active_status(j.status)).count();

    let mut toolbar = row![
        text_input(
            pick(lang, "Name oder Ordner suchen", "Search name or folder"),
            &state.query,
        )
        .on_input(QueueMsg::QueryChanged)
        .size(TEXT_BODY)
        .padding([9, 12])
        .width(Length::Fixed(240.0))
        .style(text_input_style(tokens)),
        segments(
            [QueueStatusFilter::All, QueueStatusFilter::Pending, QueueStatusFilter::Active]
                .into_iter()
                .map(|f| (f, f.label(lang).to_string()))
                .collect(),
            state.status_filter,
            QueueMsg::StatusFilterChanged,
            tokens,
        ),
        Space::new().width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if !movable_selected_ids.is_empty() {
        let n = movable_selected_ids.len();
        toolbar = toolbar
            .push(tooltip_wrap(
                action_button(Icon::ArrowUpToLine, match lang {
                            AppLanguage::De => format!("Nach vorne ({n})"),
                            AppLanguage::En => format!("To front ({n})"),
                        }, tokens.text)
                .style(secondary_button_style(tokens))
                .on_press(QueueMsg::MoveSelectedToFront(movable_selected_ids.clone())),
                pick(
                    lang,
                    "Ausgewählte Videos ganz an den Anfang der Liste setzen",
                    "Move selected videos to the front of the queue",
                ),
                tokens,
            ))
            .push(tooltip_wrap(
                action_button(Icon::ArrowDownToLine, match lang {
                            AppLanguage::De => format!("Nach hinten ({n})"),
                            AppLanguage::En => format!("To back ({n})"),
                        }, tokens.text)
                .style(secondary_button_style(tokens))
                .on_press(QueueMsg::MoveSelectedToBack(movable_selected_ids)),
                pick(
                    lang,
                    "Ausgewählte Videos ganz ans Ende der Liste setzen",
                    "Move selected videos to the back of the queue",
                ),
                tokens,
            ));
    }

    if !retryable_selected_ids.is_empty() {
        let n = retryable_selected_ids.len();
        toolbar = toolbar.push(
            action_button(Icon::RotateCcw, match lang {
                        AppLanguage::De => format!("Auswahl erneut versuchen ({n})"),
                        AppLanguage::En => format!("Retry Selected ({n})"),
                    }, tokens.text)
                .style(secondary_button_style(tokens))
            .on_press(QueueMsg::RetrySelected(retryable_selected_ids)),
        );
    }

    let removable_count = removable_selected_ids.len();
    if !removable_selected_ids.is_empty() {
        let n = removable_selected_ids.len();
        toolbar = toolbar.push(
            action_button(Icon::Trash, match lang {
                        AppLanguage::De => format!("Entfernen ({n})"),
                        AppLanguage::En => format!("Remove ({n})"),
                    }, tokens.text)
                .style(secondary_button_style(tokens))
            .on_press(QueueMsg::RemoveSelected(removable_selected_ids)),
        );
    }

    if deletable_total_count > 0 && removable_count == 0 {
        toolbar = toolbar.push(
            action_button(Icon::Trash, pick(lang, "Liste leeren", "Clear queue"), tokens.text)
                .style(secondary_button_style(tokens))
            .on_press(QueueMsg::RequestClearQueue(deletable_total_count)),
        );
    }

    root = root.push(toolbar);

    // Tabelle
    let all_visible_selected = !selectable_visible_ids.is_empty()
        && selectable_visible_ids
            .iter()
            .all(|id| state.selected_ids.contains(id));

    let sort_btn = |label: &'static str, field: QueueSortField| {
        sort_header(
            label,
            (state.sort_field == field).then_some(state.sort_dir == SortDir::Asc),
            QueueMsg::ToggleSort(field),
            tokens,
        )
    };
    let show_codec = width >= 960.0;
    let col = |content: Element<'a, QueueMsg>, w: f32| container(content).width(Length::Fixed(w));

    let mut table_header = row![
        col(
            checkbox(all_visible_selected)
                .on_toggle(move |_| QueueMsg::ToggleSelectAll(selectable_visible_ids.clone()))
                .size(16)
                .style(checkbox_style(tokens))
                .into(),
            24.0
        ),
        col(sort_btn(pick(lang, "Nr.", "No."), QueueSortField::Order), 52.0),
        container(sort_btn(pick(lang, "Datei", "File"), QueueSortField::Name)).width(Length::Fill),
        col(sort_btn(pick(lang, "Bild", "Picture"), QueueSortField::Resolution), 72.0),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    if show_codec {
        table_header = table_header.push(col(muted("Codec", tokens), 64.0));
    }
    let table_header = container(
        table_header
            .push(col(sort_btn(pick(lang, "Größe", "Size"), QueueSortField::Size), 72.0))
            .push(col(muted("Status", tokens), 116.0))
            .push(Space::new().width(ACTIONS_WIDTH)),
    )
    .width(Length::Fill)
    .padding([10, 16]);

    let mut table_col = Column::new().push(table_header);

    if visible_slice.is_empty() {
        let empty_msg = if jobs.is_empty() {
            pick(
                lang,
                "Die Liste ist leer. Wähle oben einen Ordner oder ziehe Ordner und Videos ins Fenster.",
                "The queue is empty. Choose a folder above or drag folders and videos into the window.",
            )
        } else {
            pick(
                lang,
                "Nichts gefunden.",
                "Nothing found.",
            )
        };
        table_col = table_col.push(
            container(text(empty_msg).size(TEXT_BODY).color(tokens.text_muted))
                .width(Length::Fill)
                .padding([32, 16])
                .center_x(Length::Fill),
        );
    } else {
        let selectable_page_ids: Vec<String> = visible_slice
            .iter()
            .map(|(_, j)| j)
            .filter(|j| !is_active_status(j.status))
            .map(|j| j.id.clone())
            .collect();

        for (position, job) in &visible_slice {
            let active = is_active_status(job.status);
            let is_selected = state.selected_ids.contains(&job.id);
            let output_path = output_path_by_source.get(&job.source_path).cloned();
            let reveal_target = output_path.clone().unwrap_or_else(|| job.source_path.clone());

            let row_cb = if active {
                Element::from(Space::new().width(16))
            } else {
                let job_id = job.id.clone();
                let page_ids = selectable_page_ids.clone();
                Element::from(
                    checkbox(is_selected)
                        .on_toggle(move |_| QueueMsg::ToggleSelectRow(job_id.clone(), page_ids.clone()))
                        .size(16)
                        .style(checkbox_style(tokens)),
                )
            };

            let mut file_title = Row::new().spacing(5).align_y(Alignment::Center);
            if job.priority > 0 {
                file_title = file_title.push(render_icon(Icon::Star, 15.0, tokens.status_warn));
            }
            file_title = file_title.push(
                text(&job.file_name)
                    .size(TEXT_BODY)
                    .color(tokens.text)
                    .width(Length::Fill)
                    .wrapping(Wrapping::WordOrGlyph),
            );

            let sub_line: Element<'a, QueueMsg> = if job.status == QueueStatus::Completed
                && let Some(out_p) = output_path
            {
                tooltip_wrap(
                    button(
                        text(crate::ui::widgets::parent_folder(&out_p))
                            .size(TEXT_SMALL)
                            .wrapping(Wrapping::None),
                    )
                        .padding(0)
                        .width(Length::Fill)
                        .clip(true)
                        .style(link_button_style(tokens))
                        .on_press(QueueMsg::RevealPath(out_p)),
                    pick(lang, "Im Windows Explorer öffnen", "Open in Windows Explorer"),
                    tokens,
                )
            } else {
                text(&job.folder_group)
                    .size(TEXT_SMALL)
                    .wrapping(Wrapping::WordOrGlyph)
                    .color(tokens.text_muted)
                    .into()
            };

            let file_col = column![
                tooltip_wrap(file_title, job.source_path.clone(), tokens),
                sub_line,
            ]
            .spacing(2);

            let picture: Element<'a, QueueMsg> = match (job.width, job.height) {
                (Some(w), Some(h)) => tooltip_wrap(
                    text(crate::media::resolution::label(w, h).unwrap_or("SD"))
                        .size(TEXT_BODY)
                        .color(tokens.text),
                    format!("{w}×{h}"),
                    tokens,
                ),
                _ => tooltip_wrap(
                    muted("—", tokens),
                    pick(
                        lang,
                        "Wird direkt vor dem Kodieren geprüft",
                        "Checked right before encoding",
                    ),
                    tokens,
                ),
            };

            let codec_txt = job
                .codec
                .as_deref()
                .map(|c| c.to_uppercase())
                .unwrap_or_else(|| "—".to_string());

            let status_note = format_status_note(
                job.error_message.as_deref(),
                job.predicted_savings_pct,
                lang,
            )
            .unwrap_or_default();
            let status_cell = tooltip_wrap(
                badge(format_step_label(status_of(job), lang), status_tone(status_of(job)), tokens),
                status_note,
                tokens,
            );

            // Aktionen
            let mut actions = Row::new().spacing(2).push(icon_action(
                Icon::FolderOpen,
                tokens.text_muted,
                pick(lang, "Im Explorer anzeigen", "Reveal in Explorer"),
                Some(QueueMsg::RevealPath(reveal_target)),
                tokens,
            ));
            if job.status == QueueStatus::Pending {
                let (star, next_prio, star_tip) = if job.priority > 0 {
                    (
                        tokens.status_warn,
                        0,
                        pick(lang, "Vorrang aufheben", "Remove priority"),
                    )
                } else {
                    (
                        tokens.text_muted,
                        10,
                        pick(lang, "Mit Vorrang bearbeiten", "Process with priority"),
                    )
                };
                for (icon, color, tip, msg) in [
                    (
                        Icon::Star,
                        star,
                        star_tip,
                        QueueMsg::TogglePriority(job.id.clone(), next_prio),
                    ),
                    (
                        Icon::ArrowUp,
                        tokens.text_muted,
                        pick(lang, "Nach oben", "Move up"),
                        QueueMsg::MoveJob(job.id.clone(), "up"),
                    ),
                    (
                        Icon::ArrowDown,
                        tokens.text_muted,
                        pick(lang, "Nach unten", "Move down"),
                        QueueMsg::MoveJob(job.id.clone(), "down"),
                    ),
                    (
                        Icon::SkipForward,
                        tokens.text_muted,
                        pick(
                            lang,
                            "Überspringen und auf die Merkliste setzen",
                            "Skip and put on the skip list",
                        ),
                        QueueMsg::SkipJob(job.id.clone()),
                    ),
                ] {
                    actions = actions.push(icon_action(icon, color, tip, Some(msg), tokens));
                }
            }
            if matches!(job.status, QueueStatus::Failed | QueueStatus::Skipped) {
                actions = actions.push(icon_action(
                    Icon::RotateCcw,
                    tokens.accent,
                    pick(lang, "Noch einmal versuchen", "Try again"),
                    Some(QueueMsg::RetryJob(job.id.clone())),
                    tokens,
                ));
            }
            if !active {
                actions = actions.push(icon_action(
                    Icon::Trash,
                    tokens.text_muted,
                    pick(
                        lang,
                        "Aus der Liste nehmen (das Video bleibt)",
                        "Remove from the queue (the video stays)",
                    ),
                    Some(QueueMsg::RemoveJob(job.id.clone())),
                    tokens,
                ));
            }

            let mut line = row![
                col(row_cb, 24.0),
                col(muted((position + 1).to_string(), tokens), 52.0),
                container(file_col).width(Length::Fill).clip(true),
                col(picture, 72.0),
            ]
            .spacing(12)
            .align_y(Alignment::Center);
            if show_codec {
                line = line.push(col(muted(codec_txt, tokens), 64.0));
            }
            let size = text(format_size_short(job.source_size_bytes, lang))
                .size(TEXT_BODY)
                .color(tokens.text);
            table_col = table_col.push(divider(tokens)).push(
                container(
                    line.push(col(size.into(), 72.0))
                        .push(col(status_cell, 116.0))
                        .push(
                            container(actions)
                                .width(Length::Fixed(ACTIONS_WIDTH))
                                .align_x(Alignment::End),
                        ),
                )
                .width(Length::Fill)
                .padding([9, 16])
                .style(table_row_style(tokens, is_selected)),
            );
        }
    }

    root = root.push(
        container(table_col)
            .width(Length::Fill)
            .style(card_style(tokens)),
    );

    if total_filtered > 0 {
        root = root.push(pagination_bar(
            safe_page,
            state.page_size,
            total_filtered,
            lang,
            tokens,
            QueueMsg::PageChanged,
            QueueMsg::PageSizeChanged,
        ));
    }

    root.into()
}

/// Hilfsfunktion für Shift+Klick Bereichsauswahl in `QueueViewState`.
pub fn apply_row_selection(
    state: &mut QueueViewState,
    job_id: String,
    page_ids: &[String],
    shift_held: bool,
) {
    if shift_held
        && let Some(anchor) = &state.last_clicked_id
        && let (Some(a), Some(b)) = (
            page_ids.iter().position(|id| id == anchor),
            page_ids.iter().position(|id| id == &job_id),
        )
    {
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        let should_select = !state.selected_ids.contains(&job_id);
        for id in &page_ids[lo..=hi] {
            if should_select {
                state.selected_ids.insert(id.clone());
            } else {
                state.selected_ids.remove(id);
            }
        }
        state.last_clicked_id = Some(job_id);
        return;
    }

    if !state.selected_ids.remove(&job_id) {
        state.selected_ids.insert(job_id.clone());
    }
    state.last_clicked_id = Some(job_id);
}
