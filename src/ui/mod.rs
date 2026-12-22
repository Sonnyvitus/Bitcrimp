pub mod changelog;
pub mod charts;
pub mod dashboard;
pub mod history;
pub mod i18n;
pub mod icons;
pub mod pipeline;
#[cfg(test)]
mod preview;
pub mod queue;
pub mod settings;
pub mod sidebar;
pub mod theme;
pub mod widgets;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::keyboard::{self, Key};
use iced::widget::{Column, container, row, scrollable, text};
use iced::{Element, Event, Length, Subscription, Task, Theme, event, time, window};

use crate::media::scanner::{ScanPhase, ScanProgress, ScanReport};
use crate::media::tools::ToolsStatus;
use crate::models::{
    AppInfo, AppLanguage, AppSettings, DashboardSummary, EncoderCapabilities, JobHistoryEntry,
    QueueJob, SchedulerSnapshot, SchedulerState, SkipListEntry, WatchCycleReport, WatchedFolder,
};
use crate::service::AppCore;
use crate::ui::charts::{SavingsChartMode, TelemetryChartMode, TelemetryHistory};
use crate::ui::dashboard::DashboardMsg;
use crate::ui::history::{HistoryMsg, HistoryViewState};
use crate::ui::i18n::{format_status_note, pick};
use crate::ui::pipeline::PipelineMsg;
use crate::ui::queue::{QueueMsg, QueueViewState, apply_row_selection, is_active_status};
use crate::ui::settings::{FolderPickerTarget, SettingsMsg, SettingsViewState, format_cleanup_result};
use crate::ui::sidebar::{NavSection, SidebarMsg};
use crate::ui::icons::{Icon, render_icon};
use crate::ui::theme::{
    PaletteTokens, TEXT_BODY, Tone, banner_style, canvas_style, icon_button_style, iced_theme, resolve_is_dark,
    scrollable_style,
};

/// So lange bleibt der Hinweis „Werkzeuge aktualisiert“ sichtbar (Fehler bleiben bis zum Schließen).
const TOOL_NOTICE_SECS: Duration = Duration::from_secs(20);
use crate::ui::widgets::{changelog_modal_overlay, confirm_dialog_overlay, log_modal_overlay};
use crate::updater::{self, AvailableUpdate};

#[derive(Debug, Clone)]
pub enum ConfirmModal {
    AbortScheduler,
    ClearQueue(usize),
    ClearHistory(usize),
    ResetStats,
    ClearSkipList(usize),
    EnableReplaceMode,
    EnableDeleteCorrupt,
}

#[derive(Debug, Clone)]
pub struct LogModalState {
    pub title: String,
    pub subtitle: String,
    pub body: String,
    pub copied: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    BootLoaded(Result<Box<BootPayload>, String>),
    Refreshed(Result<RefreshPayload, String>),
    TelemetryTick,
    AnimTick,
    Sidebar(SidebarMsg),
    Dashboard(DashboardMsg),
    Queue(QueueMsg),
    History(HistoryMsg),
    Pipeline(PipelineMsg),
    Settings(SettingsMsg),
    FoldersPicked(Vec<PathBuf>),
    WatchFoldersPicked(Vec<PathBuf>),
    WatchFoldersUpdated(Result<(Vec<WatchedFolder>, Option<String>), String>),
    WatchScanFinished(Result<(WatchCycleReport, Vec<WatchedFolder>), String>),
    SettingsFolderPicked(FolderPickerTarget, Option<PathBuf>),
    ScanFinished(Result<ScanReport, String>),
    ToolsChecked(Result<ToolsStatus, String>),
    EncodersDetected(Result<EncoderCapabilities, String>),
    ToolDownloaded(Result<crate::media::tools::ToolDownloadResult, String>),
    /// Ergebnis des automatischen Tool-Updates beim Programmstart (ein Eintrag je Tool).
    ToolsAutoUpdated(Vec<Result<crate::media::tools::ToolDownloadResult, String>>),
    DismissToolNotice,
    TempCleaned(Result<crate::media::staging::CleanupReport, String>),
    SettingsSaved(Result<Box<AppSettings>, String>),
    SchedulerActionDone(Result<SchedulerSnapshot, String>),
    AbortDone,
    ActionRefreshed(Result<(), String>),
    HistoryEntryRetried(Result<bool, String>),
    FailedHistoryRetried(Result<usize, String>),
    UpdateChecked {
        silent: bool,
        result: Result<Option<AvailableUpdate>, String>,
    },
    UpdateInstalled(Result<(), String>),
    RevealResult(Result<(), String>),
    ConfirmAccept,
    ConfirmCancel,
    CloseLogModal,
    CopyLogModal,
    CloseChangelogModal,
    WindowEvent(window::Id, window::Event),
    KeyboardModifiers(keyboard::Modifiers),
    EscapePressed,
    GracefulExitReady(window::Id),
    Noop,
}

#[derive(Debug, Clone)]
pub struct BootPayload {
    pub info: AppInfo,
    pub settings: AppSettings,
    pub summary: DashboardSummary,
    pub scheduler: SchedulerSnapshot,
    pub history: Vec<JobHistoryEntry>,
    pub watched_folders: Vec<WatchedFolder>,
}

#[derive(Debug, Clone)]
pub struct RefreshPayload {
    pub summary: DashboardSummary,
    pub queue: Option<Vec<QueueJob>>,
    pub history: Option<Vec<JobHistoryEntry>>,
    pub skips: Option<Vec<SkipListEntry>>,
    pub watched_folders: Option<Vec<WatchedFolder>>,
}

/// Rollbereich der aktuellen Seite.
const PAGE_SCROLL_ID: &str = "page";

/// Fensterbreite beim ersten Start.
pub const START_WINDOW_WIDTH: f32 = 1360.0;
/// Rand um jede Seite.
const PAGE_PADDING: f32 = 20.0;

pub struct BitcrimpApp {
    core: Arc<AppCore>,
    active_section: NavSection,
    app_info: Option<AppInfo>,
    settings: AppSettings,
    summary: Option<DashboardSummary>,
    scheduler: SchedulerSnapshot,
    queue_jobs: Vec<QueueJob>,
    history: Vec<JobHistoryEntry>,
    skip_list: Vec<SkipListEntry>,
    watched_folders: Vec<WatchedFolder>,
    output_path_by_source: HashMap<String, String>,
    load_error: Option<String>,

    telemetry: TelemetryHistory,
    /// Letzter Eintrag in die Verlaufs-Grafik (bleibt bei 1 Punkt pro Sekunde, auch bei schnellerer Abfrage).
    last_telemetry_push: Instant,
    /// Beim Start: nach der Online-Prüfung neuere ffmpeg-/ab-av1-Versionen automatisch laden.
    auto_tool_update_pending: bool,
    /// Kurzer Hinweis oben im Fenster (Text, Fehler?, seit wann sichtbar).
    tool_notice: Option<(String, bool, Instant)>,
    telemetry_mode: TelemetryChartMode,
    savings_mode: SavingsChartMode,

    queue_state: QueueViewState,
    history_state: HistoryViewState,
    settings_state: SettingsViewState,

    scanning: bool,
    watch_scanning: bool,
    last_watch_cycle_at: Option<Instant>,
    last_watch_report: Option<WatchCycleReport>,
    scan_progress_shared: Arc<Mutex<Option<ScanProgress>>>,
    scan_progress: Option<ScanProgress>,
    last_scan_report: Option<ScanReport>,
    pending_drop_paths: Vec<String>,
    earlier_scan_report: Option<ScanReport>,

    pending_update: Option<AvailableUpdate>,
    update_status_text: Option<String>,
    checking_update: bool,
    installing_update: bool,
    update_progress_shared: Arc<AtomicU32>,
    update_progress_pct: Option<f32>,
    update_install_error: Option<String>,
    dismissed_update_version: Option<String>,

    changelog_open: bool,
    confirm_modal: Option<ConfirmModal>,
    log_modal: Option<LogModalState>,

    shift_held: bool,
    anim_phase: f32,
    /// Aktuelle Fensterbreite, danach richtet sich die Anordnung der Karten.
    window_width: f32,
    is_dark: bool,
    last_completed_count: u64,
    last_scheduler_state: SchedulerState,
    last_refresh_at: Instant,
    refresh_in_flight: bool,
    refresh_pending: bool,
    shutting_down_window: bool,
}

impl BitcrimpApp {
    pub fn boot() -> (Self, Task<Message>) {
        Self::with_core(
            AppCore::initialize().expect("Bitcrimp-Backend konnte nicht initialisiert werden"),
        )
    }

    fn with_core(core: Arc<AppCore>) -> (Self, Task<Message>) {
        let initial_settings = core.db.get_settings().unwrap_or_default();
        let initial_snap = core.get_scheduler_snapshot();
        let is_dark = resolve_is_dark(initial_settings.theme);

        let mut settings_state = SettingsViewState::default();
        settings_state.sync_from_settings(&initial_settings);
        settings_state.checking_tools = true;
        settings_state.checking_encoders = true;

        let mut telemetry = TelemetryHistory::new();
        telemetry.push(&initial_snap);

        let app = Self {
            core: Arc::clone(&core),
            active_section: NavSection::Dashboard,
            app_info: None,
            settings: initial_settings.clone(),
            summary: None,
            scheduler: initial_snap.clone(),
            queue_jobs: Vec::new(),
            history: Vec::new(),
            skip_list: Vec::new(),
            watched_folders: Vec::new(),
            output_path_by_source: HashMap::new(),
            load_error: None,
            telemetry,
            telemetry_mode: TelemetryChartMode::ThroughputFps,
            savings_mode: SavingsChartMode::Days,
            queue_state: QueueViewState::default(),
            history_state: HistoryViewState::default(),
            settings_state,
            scanning: false,
            watch_scanning: false,
            last_watch_cycle_at: None,
            last_watch_report: None,
            scan_progress_shared: Arc::new(Mutex::new(None)),
            scan_progress: None,
            last_scan_report: None,
            pending_drop_paths: Vec::new(),
            earlier_scan_report: None,
            pending_update: None,
            update_status_text: None,
            checking_update: false,
            installing_update: false,
            update_progress_shared: Arc::new(AtomicU32::new(0)),
            update_progress_pct: None,
            update_install_error: None,
            dismissed_update_version: None,
            changelog_open: false,
            confirm_modal: None,
            log_modal: None,
            shift_held: false,
            anim_phase: 0.0,
            window_width: START_WINDOW_WIDTH,
            is_dark,
            last_completed_count: initial_snap.session_completed_count,
            last_scheduler_state: initial_snap.state,
            last_refresh_at: Instant::now(),
            last_telemetry_push: Instant::now(),
            auto_tool_update_pending: false,
            tool_notice: None,
            refresh_in_flight: false,
            refresh_pending: false,
            shutting_down_window: false,
        };

        let core_boot = Arc::clone(&core);
        let boot_task = Task::perform(
            async move {
                let info = core_boot.get_app_info().await.map_err(|e| e.to_string())?;
                let settings = core_boot.get_settings().await.map_err(|e| e.to_string())?;
                let summary = core_boot
                    .get_dashboard_summary()
                    .await
                    .map_err(|e| e.to_string())?;
                let scheduler = core_boot.get_scheduler_snapshot();
                let history = core_boot
                    .get_history(None)
                    .await
                    .map_err(|e| e.to_string())?;
                let watched_folders = core_boot
                    .get_watched_folders()
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(Box::new(BootPayload {
                    info,
                    settings,
                    summary,
                    scheduler,
                    history,
                    watched_folders,
                }))
            },
            Message::BootLoaded,
        );

        let core_tools = Arc::clone(&core);
        let tools_task = Task::perform(
            async move { core_tools.check_tools().await.map_err(|e| e.to_string()) },
            Message::ToolsChecked,
        );

        let core_enc = Arc::clone(&core);
        let enc_task = Task::perform(
            async move {
                core_enc
                    .detect_encoders(false)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::EncodersDetected,
        );

        (app, Task::batch([boot_task, tools_task, enc_task]))
    }

    pub fn title(&self) -> String {
        let ver = self
            .app_info
            .as_ref()
            .map(|i| i.version.as_str())
            .unwrap_or(env!("CARGO_PKG_VERSION"));
        format!("Bitcrimp v{ver}")
    }

    pub fn theme(&self) -> Theme {
        iced_theme(self.tokens())
    }

    fn tokens(&self) -> PaletteTokens {
        PaletteTokens::from_dark(self.is_dark)
    }

    fn lang(&self) -> AppLanguage {
        self.settings.language
    }

    /// Lädt beim Programmstart neuere ffmpeg-/ab-av1-Versionen automatisch, aber nur, solange
    /// kein Job läuft (ein laufendes Encoding darf sein Werkzeug nicht verlieren).
    fn spawn_auto_tool_update(&mut self, ts: &ToolsStatus) -> Option<Task<Message>> {
        use crate::media::tools::ToolUpdateState;
        if !self.scheduler.active_workers.is_empty()
            || self.scheduler.state != SchedulerState::Idle
            || self.settings_state.downloading_tool.is_some()
        {
            return None;
        }
        let mut names: Vec<&'static str> = Vec::new();
        if ts.ffmpeg.update_state == ToolUpdateState::UpdateAvailable
            || ts.ffprobe.update_state == ToolUpdateState::UpdateAvailable
        {
            names.push("ffmpeg");
        }
        if ts.ab_av1.update_state == ToolUpdateState::UpdateAvailable {
            names.push("ab-av1");
        }
        if names.is_empty() {
            return None;
        }
        self.settings_state.downloading_tool = Some(names.join(", "));
        let core = Arc::clone(&self.core);
        Some(Task::perform(
            async move {
                let mut results = Vec::new();
                for name in names {
                    results.push(core.download_tool(name.to_string()).await.map_err(|e| e.to_string()));
                }
                results
            },
            Message::ToolsAutoUpdated,
        ))
    }

    fn needs_animation_tick(&self) -> bool {
        if self.scanning || self.watch_scanning || self.installing_update {
            return true;
        }
        self.scheduler
            .active_workers
            .iter()
            .any(|w| w.stage_progress_pct.is_none())
    }

    pub fn subscription(&self) -> Subscription<Message> {
        // Laufende Jobs: Fortschritt 4x pro Sekunde (flüssig, Hardware wird im Backend trotzdem
        // nur 1x pro Sekunde gemessen). Leerlauf: 1x pro Sekunde reicht.
        let tick_interval = if self.scheduler.active_workers.is_empty() {
            Duration::from_secs(1)
        } else {
            Duration::from_millis(250)
        };
        let mut subs = vec![
            time::every(tick_interval).map(|_| Message::TelemetryTick),
            window::events().map(|(id, ev)| Message::WindowEvent(id, ev)),
            event::listen_with(|ev, _status, _id| match ev {
                Event::Keyboard(keyboard::Event::ModifiersChanged(mods)) => {
                    Some(Message::KeyboardModifiers(mods))
                }
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: Key::Named(keyboard::key::Named::Escape),
                    ..
                }) => Some(Message::EscapePressed),
                _ => None,
            }),
        ];

        if self.needs_animation_tick() {
            subs.push(time::every(Duration::from_millis(33)).map(|_| Message::AnimTick));
        }

        Subscription::batch(subs)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let section_before = self.active_section;
        let task = self.handle(message);
        if self.active_section == section_before {
            return task;
        }
        // Neue Seite: oben anfangen, die alte Speichermeldung gilt nicht mehr.
        self.settings_state.save_message = None;
        let to_top = iced::widget::operation::snap_to(
            PAGE_SCROLL_ID,
            scrollable::RelativeOffset::START,
        );
        Task::batch([to_top, task])
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::BootLoaded(res) => match res {
                Ok(payload) => {
                    self.app_info = Some(payload.info);
                    self.settings = payload.settings.clone();
                    self.is_dark = resolve_is_dark(self.settings.theme);
                    self.settings_state.sync_from_settings(&self.settings);
                    self.history_state
                        .observe_lifetime_saved(payload.summary.total_saved_bytes);
                    self.summary = Some(payload.summary);
                    self.scheduler = payload.scheduler.clone();
                    self.last_completed_count = payload.scheduler.session_completed_count;
                    self.last_scheduler_state = payload.scheduler.state;
                    self.set_history(payload.history);
                    self.watched_folders = payload.watched_folders;
                    self.telemetry.push(&self.scheduler);
                    self.last_refresh_at = Instant::now();

                    let mut tasks: Vec<Task<Message>> = Vec::new();

                    if self.settings.auto_check_updates {
                        self.settings_state.checking_tools = true;
                        let core_tools = Arc::clone(&self.core);
                        let online_tools_task = Task::perform(
                            async move { core_tools.check_tools_online().await.map_err(|e| e.to_string()) },
                            Message::ToolsChecked,
                        );
                        tasks.push(self.spawn_update_check(true));
                        tasks.push(online_tools_task);
                        self.auto_tool_update_pending = true;
                    }

                    if self.settings.watch_enabled
                        && self.settings.watch_scan_on_startup
                        && self.watched_folders.iter().any(|f| f.enabled)
                    {
                        tasks.push(self.spawn_watch_scan(None));
                    } else {
                        self.last_watch_cycle_at = Some(Instant::now());
                    }

                    if !tasks.is_empty() {
                        return Task::batch(tasks);
                    }
                }
                Err(err) => {
                    self.load_error = Some(format!("Backend-Initialisierung fehlgeschlagen: {err}"));
                }
            },

            Message::TelemetryTick => {
                let snap = self.core.get_scheduler_snapshot();
                let finished_another = snap.session_completed_count != self.last_completed_count;
                let transitioned_idle = snap.state == SchedulerState::Idle
                    && self.last_scheduler_state != SchedulerState::Idle;
                self.last_completed_count = snap.session_completed_count;
                self.last_scheduler_state = snap.state;
                self.scheduler = snap.clone();
                if self.last_telemetry_push.elapsed() >= Duration::from_millis(950) {
                    self.telemetry.push(&snap);
                    self.last_telemetry_push = Instant::now();
                }

                // Aktive Jobs aus Mehrfachauswahl entfernen
                if !self.queue_state.selected_ids.is_empty() {
                    let active_ids: std::collections::HashSet<&str> = self
                        .queue_jobs
                        .iter()
                        .filter(|j| is_active_status(j.status))
                        .map(|j| j.id.as_str())
                        .collect();
                    self.queue_state
                        .selected_ids
                        .retain(|id| !active_ids.contains(id.as_str()));
                }

                if self
                    .tool_notice
                    .as_ref()
                    .is_some_and(|(_, is_err, since)| !is_err && since.elapsed() >= TOOL_NOTICE_SECS)
                {
                    self.tool_notice = None;
                }

                let mut tasks: Vec<Task<Message>> = Vec::new();
                if finished_another || transitioned_idle {
                    tasks.push(self.trigger_refresh(false));
                }

                if self.settings.watch_enabled
                    && !self.scanning
                    && !self.watch_scanning
                    && self.watched_folders.iter().any(|f| f.enabled)
                {
                    let interval =
                        Duration::from_secs(u64::from(self.settings.watch_interval_mins.max(1)) * 60);
                    let due = self
                        .last_watch_cycle_at
                        .map(|t| t.elapsed() >= interval)
                        .unwrap_or(false);
                    if due {
                        tasks.push(self.spawn_watch_scan(None));
                    }
                }

                if !tasks.is_empty() {
                    return Task::batch(tasks);
                }
            }

            Message::AnimTick => {
                self.anim_phase = (self.anim_phase + 0.032).fract();
                if (self.scanning || self.watch_scanning)
                    && let Ok(guard) = self.scan_progress_shared.lock()
                    && let Some(prog) = guard.as_ref()
                {
                    self.scan_progress = Some(prog.clone());
                }
                if self.installing_update {
                    let permille = self.update_progress_shared.load(Ordering::Relaxed);
                    self.update_progress_pct = Some(permille as f32 / 10.0);
                }
            }

            Message::Refreshed(res) => {
                self.refresh_in_flight = false;
                if let Ok(payload) = res {
                    self.history_state
                        .observe_lifetime_saved(payload.summary.total_saved_bytes);
                    self.summary = Some(payload.summary);
                    if let Some(q) = payload.queue {
                        self.queue_jobs = q;
                    }
                    if let Some(h) = payload.history {
                        self.set_history(h);
                    }
                    if let Some(s) = payload.skips {
                        self.skip_list = s;
                    }
                    if let Some(wf) = payload.watched_folders {
                        self.watched_folders = wf;
                    }
                    self.last_refresh_at = Instant::now();
                }
                if self.refresh_pending {
                    self.refresh_pending = false;
                    return self.trigger_refresh(false);
                }
            }

            Message::Sidebar(smsg) => match smsg {
                SidebarMsg::Select(sec) => {
                    self.active_section = sec;
                    if matches!(
                        sec,
                        NavSection::Dashboard | NavSection::Queue | NavSection::History
                    ) {
                        return self.trigger_refresh(false);
                    }
                }
                SidebarMsg::ChangeLanguage(lang) => {
                    if self.settings.language != lang {
                        let mut updated = self.settings.clone();
                        updated.language = lang;
                        return self.save_settings_async(updated);
                    }
                }
                SidebarMsg::OpenChangelog => {
                    self.changelog_open = true;
                }
            },

            Message::Dashboard(dmsg) => match dmsg {
                DashboardMsg::Start => {
                    self.load_error = None;
                    match self.core.start_scheduler() {
                        Ok(snap) => {
                            self.scheduler = snap;
                            return self.trigger_refresh(false);
                        }
                        Err(e) => self.load_error = Some(e.to_string()),
                    }
                }
                DashboardMsg::Pause => {
                    self.scheduler = self.core.pause_scheduler();
                }
                DashboardMsg::StopAfterCurrent => {
                    self.scheduler = self.core.stop_after_current();
                }
                DashboardMsg::RequestAbort => {
                    self.confirm_modal = Some(ConfirmModal::AbortScheduler);
                }
                DashboardMsg::InstallUpdate => return self.spawn_install_update(),
                DashboardMsg::OpenChangelog => self.changelog_open = true,
                DashboardMsg::DismissUpdateBanner => {
                    self.dismissed_update_version =
                        self.pending_update.as_ref().map(|u| u.version.clone());
                }
                DashboardMsg::OpenQueue => {
                    return self.handle(Message::Sidebar(SidebarMsg::Select(NavSection::Queue)));
                }
                DashboardMsg::OpenHistory => {
                    return self.handle(Message::Sidebar(SidebarMsg::Select(NavSection::History)));
                }
                DashboardMsg::SetTelemetryMode(mode) => {
                    self.telemetry_mode = mode;
                    self.telemetry.clear_cache();
                }
                DashboardMsg::SetSavingsMode(mode) => {
                    self.savings_mode = mode;
                }
            },

            Message::Queue(qmsg) => match qmsg {
                QueueMsg::ChooseFolders => {
                    let title = pick(
                        self.lang(),
                        "Ordner in die Liste aufnehmen",
                        "Add media folders to queue",
                    )
                    .to_string();
                    return Task::perform(
                        async move {
                            rfd::AsyncFileDialog::new()
                                .set_title(title)
                                .pick_folders()
                                .await
                                .map(|handles| {
                                    handles
                                        .into_iter()
                                        .map(|h| h.path().to_path_buf())
                                        .collect::<Vec<_>>()
                                })
                                .unwrap_or_default()
                        },
                        Message::FoldersPicked,
                    );
                }
                QueueMsg::UncInputChanged(v) => self.queue_state.unc_input = v,
                QueueMsg::ScanUncSubmit => {
                    let path = self.queue_state.unc_input.trim().to_string();
                    if !path.is_empty() && !self.scanning {
                        self.queue_state.unc_input.clear();
                        return self.start_scan_paths(vec![path]);
                    }
                }
                QueueMsg::DismissScanReport => self.last_scan_report = None,
                QueueMsg::ToggleWatchExpanded => {
                    self.queue_state.watch_expanded = !self.queue_state.watch_expanded;
                }
                QueueMsg::WatchChooseFolders => {
                    let title = pick(
                        self.lang(),
                        "Ordner dauerhaft zur Überwachung hinzufügen",
                        "Add folders to permanent watch list",
                    )
                    .to_string();
                    return Task::perform(
                        async move {
                            rfd::AsyncFileDialog::new()
                                .set_title(title)
                                .pick_folders()
                                .await
                                .map(|handles| {
                                    handles
                                        .into_iter()
                                        .map(|h| h.path().to_path_buf())
                                        .collect::<Vec<_>>()
                                })
                                .unwrap_or_default()
                        },
                        Message::WatchFoldersPicked,
                    );
                }
                QueueMsg::WatchInputChanged(v) => self.queue_state.watch_input = v,
                QueueMsg::WatchAddInputSubmit => {
                    let path = self.queue_state.watch_input.trim().to_string();
                    if !path.is_empty() {
                        self.queue_state.watch_input.clear();
                        self.queue_state.watch_expanded = true;
                        let core = Arc::clone(&self.core);
                        return Task::perform(
                            async move {
                                let added = core
                                    .add_watched_folder(path)
                                    .await
                                    .map_err(|e| e.to_string())?;
                                let list = core
                                    .get_watched_folders()
                                    .await
                                    .map_err(|e| e.to_string())?;
                                Ok((list, Some(added.id)))
                            },
                            Message::WatchFoldersUpdated,
                        );
                    }
                }
                QueueMsg::WatchToggleFolder(id, enabled) => {
                    let core = Arc::clone(&self.core);
                    return Task::perform(
                        async move {
                            core.set_watched_folder_enabled(id, enabled)
                                .await
                                .map_err(|e| e.to_string())?;
                            let list = core
                                .get_watched_folders()
                                .await
                                .map_err(|e| e.to_string())?;
                            Ok((list, None))
                        },
                        Message::WatchFoldersUpdated,
                    );
                }
                QueueMsg::WatchRemoveFolder(id) => {
                    let core = Arc::clone(&self.core);
                    return Task::perform(
                        async move {
                            core.remove_watched_folder(id)
                                .await
                                .map_err(|e| e.to_string())?;
                            let list = core
                                .get_watched_folders()
                                .await
                                .map_err(|e| e.to_string())?;
                            Ok((list, None))
                        },
                        Message::WatchFoldersUpdated,
                    );
                }
                QueueMsg::WatchScanAllNow => {
                    if !self.scanning && !self.watch_scanning {
                        return self.spawn_watch_scan(None);
                    }
                }
                QueueMsg::WatchScanFolderNow(id) => {
                    if !self.scanning && !self.watch_scanning {
                        return self.spawn_watch_scan(Some(id));
                    }
                }
                QueueMsg::WatchToggleEnabled(val) => {
                    self.settings.watch_enabled = val;
                    if val {
                        self.last_watch_cycle_at = Some(Instant::now());
                    }
                    let updated = self.settings.clone();
                    return self.save_settings_async(updated);
                }
                QueueMsg::WatchIntervalChanged(mins) => {
                    self.settings.watch_interval_mins = mins;
                    self.last_watch_cycle_at = Some(Instant::now());
                    let updated = self.settings.clone();
                    return self.save_settings_async(updated);
                }
                QueueMsg::WatchToggleOnStartup(val) => {
                    self.settings.watch_scan_on_startup = val;
                    let updated = self.settings.clone();
                    return self.save_settings_async(updated);
                }
                QueueMsg::WatchToggleAutoStart(val) => {
                    self.settings.watch_auto_start = val;
                    let updated = self.settings.clone();
                    return self.save_settings_async(updated);
                }
                QueueMsg::DismissWatchReport => self.last_watch_report = None,
                QueueMsg::QueryChanged(q) => {
                    self.queue_state.query = q;
                    self.queue_state.page = 1;
                }
                QueueMsg::StatusFilterChanged(f) => {
                    self.queue_state.status_filter = f;
                    self.queue_state.page = 1;
                }
                QueueMsg::ToggleSort(field) => {
                    if self.queue_state.sort_field == field {
                        self.queue_state.sort_dir = self.queue_state.sort_dir.toggle();
                    } else {
                        self.queue_state.sort_field = field;
                        self.queue_state.sort_dir = match field {
                            queue::QueueSortField::Name | queue::QueueSortField::Order => {
                                queue::SortDir::Asc
                            }
                            queue::QueueSortField::Resolution | queue::QueueSortField::Size => {
                                queue::SortDir::Desc
                            }
                        };
                    }
                    self.queue_state.page = 1;
                }
                QueueMsg::PageChanged(p) => self.queue_state.page = p,
                QueueMsg::PageSizeChanged(ps) => {
                    self.queue_state.page_size = ps;
                    self.queue_state.page = 1;
                }
                QueueMsg::ToggleSelectAll(visible_ids) => {
                    let all_selected = !visible_ids.is_empty()
                        && visible_ids
                            .iter()
                            .all(|id| self.queue_state.selected_ids.contains(id));
                    if all_selected {
                        for id in visible_ids {
                            self.queue_state.selected_ids.remove(&id);
                        }
                    } else {
                        for id in visible_ids {
                            self.queue_state.selected_ids.insert(id);
                        }
                    }
                }
                QueueMsg::ToggleSelectRow(job_id, page_ids) => {
                    apply_row_selection(&mut self.queue_state, job_id, &page_ids, self.shift_held);
                }
                QueueMsg::MoveSelectedToFront(ids) => {
                    let core = Arc::clone(&self.core);
                    for id in &ids {
                        self.queue_state.selected_ids.remove(id);
                    }
                    return Task::perform(
                        async move {
                            core.move_queue_jobs_to_edge(ids, true)
                                .await
                                .map_err(|e| e.to_string())?;
                            Ok(())
                        },
                        Message::ActionRefreshed,
                    );
                }
                QueueMsg::MoveSelectedToBack(ids) => {
                    let core = Arc::clone(&self.core);
                    for id in &ids {
                        self.queue_state.selected_ids.remove(id);
                    }
                    return Task::perform(
                        async move {
                            core.move_queue_jobs_to_edge(ids, false)
                                .await
                                .map_err(|e| e.to_string())?;
                            Ok(())
                        },
                        Message::ActionRefreshed,
                    );
                }
                QueueMsg::RetrySelected(ids) => {
                    let core = Arc::clone(&self.core);
                    self.queue_state.selected_ids.clear();
                    return Task::perform(
                        async move {
                            core.retry_queue_jobs(ids).await.map_err(|e| e.to_string())?;
                            Ok(())
                        },
                        Message::ActionRefreshed,
                    );
                }
                QueueMsg::RemoveSelected(ids) => {
                    let core = Arc::clone(&self.core);
                    for id in &ids {
                        self.queue_state.selected_ids.remove(id);
                    }
                    return Task::perform(
                        async move {
                            core.remove_queue_jobs(ids).await.map_err(|e| e.to_string())?;
                            Ok(())
                        },
                        Message::ActionRefreshed,
                    );
                }
                QueueMsg::RequestClearQueue(cnt) => {
                    self.confirm_modal = Some(ConfirmModal::ClearQueue(cnt));
                }
                QueueMsg::RevealPath(p) => return self.spawn_reveal_path(p),
                QueueMsg::TogglePriority(id, prio) => {
                    let core = Arc::clone(&self.core);
                    return Task::perform(
                        async move {
                            core.set_queue_job_priority(id, prio)
                                .await
                                .map_err(|e| e.to_string())?;
                            Ok(())
                        },
                        Message::ActionRefreshed,
                    );
                }
                QueueMsg::MoveJob(id, dir) => {
                    let core = Arc::clone(&self.core);
                    return Task::perform(
                        async move {
                            core.move_queue_job(id, dir.to_string())
                                .await
                                .map_err(|e| e.to_string())?;
                            Ok(())
                        },
                        Message::ActionRefreshed,
                    );
                }
                QueueMsg::SkipJob(id) => {
                    let core = Arc::clone(&self.core);
                    return Task::perform(
                        async move {
                            core.skip_queue_job(id).await.map_err(|e| e.to_string())?;
                            Ok(())
                        },
                        Message::ActionRefreshed,
                    );
                }
                QueueMsg::RetryJob(id) => {
                    let core = Arc::clone(&self.core);
                    return Task::perform(
                        async move {
                            core.retry_queue_job(id).await.map_err(|e| e.to_string())?;
                            Ok(())
                        },
                        Message::ActionRefreshed,
                    );
                }
                QueueMsg::RemoveJob(id) => {
                    let core = Arc::clone(&self.core);
                    self.queue_state.selected_ids.remove(&id);
                    return Task::perform(
                        async move {
                            core.remove_queue_job(id).await.map_err(|e| e.to_string())?;
                            Ok(())
                        },
                        Message::ActionRefreshed,
                    );
                }
            },

            Message::FoldersPicked(paths) => {
                if !paths.is_empty() {
                    let strings: Vec<String> = paths
                        .into_iter()
                        .map(|p| p.to_string_lossy().into_owned())
                        .collect();
                    return self.start_scan_paths(strings);
                }
            }

            Message::WatchFoldersPicked(paths) => {
                if !paths.is_empty() {
                    self.queue_state.watch_expanded = true;
                    let core = Arc::clone(&self.core);
                    let strings: Vec<String> = paths
                        .into_iter()
                        .map(|p| p.to_string_lossy().into_owned())
                        .collect();
                    return Task::perform(
                        async move {
                            let mut last_id = None;
                            let single = strings.len() == 1;
                            for p in strings {
                                let added = core
                                    .add_watched_folder(p)
                                    .await
                                    .map_err(|e| e.to_string())?;
                                last_id = Some(added.id);
                            }
                            let list = core
                                .get_watched_folders()
                                .await
                                .map_err(|e| e.to_string())?;
                            // Bei genau einem neuen Ordner nur diesen direkt prüfen, bei mehreren alle aktiven.
                            Ok((list, if single { last_id } else { Some(String::new()) }))
                        },
                        Message::WatchFoldersUpdated,
                    );
                }
            }

            Message::WatchFoldersUpdated(res) => match res {
                Ok((list, scan_target)) => {
                    self.watched_folders = list;
                    if let Some(target) = scan_target
                        && !self.scanning
                        && !self.watch_scanning
                    {
                        let only_id = if target.is_empty() {
                            None
                        } else {
                            Some(target)
                        };
                        return self.spawn_watch_scan(only_id);
                    }
                }
                Err(err) => {
                    self.load_error = Some(match self.lang() {
                        AppLanguage::En => format!("Could not update watched folders: {err}"),
                        AppLanguage::De => {
                            format!("Überwachte Ordner konnten nicht aktualisiert werden: {err}")
                        }
                    });
                }
            },

            Message::WatchScanFinished(res) => {
                self.watch_scanning = false;
                self.scan_progress = None;
                self.last_watch_cycle_at = Some(Instant::now());
                if let Ok(mut guard) = self.scan_progress_shared.lock() {
                    *guard = None;
                }
                match res {
                    Ok((report, folders)) => {
                        self.watched_folders = folders;
                        self.last_watch_report = Some(report);
                    }
                    Err(err) => {
                        self.load_error = Some(match self.lang() {
                            AppLanguage::En => format!("Watched folder check failed: {err}"),
                            AppLanguage::De => format!("Ordner-Überwachung fehlgeschlagen: {err}"),
                        });
                    }
                }
                return self.trigger_refresh(false);
            }

            Message::ScanFinished(res) => {
                self.scanning = false;
                self.scan_progress = None;
                if let Ok(mut guard) = self.scan_progress_shared.lock() {
                    *guard = None;
                }
                match res {
                    Ok(mut report) => {
                        if let Some(earlier) = self.earlier_scan_report.take() {
                            report.add_earlier(earlier);
                        }
                        // Es warten noch weitere hineingezogene Dateien: zusammen zählen.
                        if !self.pending_drop_paths.is_empty() {
                            self.earlier_scan_report = Some(report.clone());
                        }
                        self.last_scan_report = Some(report);
                    }
                    Err(err) => {
                        self.load_error = Some(match self.lang() {
                            AppLanguage::En => format!("Folder scan failed: {err}"),
                            AppLanguage::De => format!("Ordner-Scan fehlgeschlagen: {err}"),
                        });
                    }
                }
                if !self.pending_drop_paths.is_empty() {
                    let next = std::mem::take(&mut self.pending_drop_paths);
                    return Task::batch([
                        self.trigger_refresh(false),
                        self.start_scan_paths(next),
                    ]);
                }
                return self.trigger_refresh(false);
            }

            Message::History(hmsg) => match hmsg {
                HistoryMsg::SetTab(tab) => {
                    self.history_state.active_tab = tab;
                    self.history_state.page = 1;
                    return self.trigger_refresh(false);
                }
                HistoryMsg::QueryChanged(q) => {
                    self.history_state.query = q;
                    self.history_state.page = 1;
                }
                HistoryMsg::StatusFilterChanged(f) => {
                    self.history_state.status_filter = f;
                    self.history_state.page = 1;
                }
                HistoryMsg::ScopeChanged(scope) => {
                    self.history_state.scope = scope;
                    self.history_state.page = 1;
                }
                HistoryMsg::ResetSessionSaved => {
                    self.history_state.reset_session_saved();
                }
                HistoryMsg::ToggleSort(field) => {
                    if self.history_state.sort_field == field {
                        self.history_state.sort_dir = self.history_state.sort_dir.toggle();
                    } else {
                        self.history_state.sort_field = field;
                        self.history_state.sort_dir = match field {
                            history::HistorySortField::FileName => queue::SortDir::Asc,
                            _ => queue::SortDir::Desc,
                        };
                    }
                    self.history_state.page = 1;
                }
                HistoryMsg::PageChanged(p) => self.history_state.page = p,
                HistoryMsg::PageSizeChanged(ps) => {
                    self.history_state.page_size = ps;
                    self.history_state.page = 1;
                }
                HistoryMsg::RetryFailedHistory => {
                    let core = Arc::clone(&self.core);
                    return Task::perform(
                        async move {
                            core.retry_failed_history_entries()
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::FailedHistoryRetried,
                    );
                }
                HistoryMsg::RequestClearHistory => {
                    self.confirm_modal = Some(ConfirmModal::ClearHistory(self.history.len()));
                }
                HistoryMsg::RequestResetStats => {
                    self.confirm_modal = Some(ConfirmModal::ResetStats);
                }
                HistoryMsg::RequestClearSkipList => {
                    self.confirm_modal = Some(ConfirmModal::ClearSkipList(self.skip_list.len()));
                }
                HistoryMsg::RevealPath(p) => return self.spawn_reveal_path(p),
                HistoryMsg::RetryHistoryEntry(id) => {
                    let core = Arc::clone(&self.core);
                    return Task::perform(
                        async move {
                            core.retry_history_entry(id)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::HistoryEntryRetried,
                    );
                }
                HistoryMsg::OpenLogModal(id) => {
                    if let Some(entry) = self.history.iter().find(|h| h.id == id) {
                        let lang = self.lang();
                        let title = if entry.status == crate::models::HistoryStatus::Skipped {
                            format!(
                                "{}: {}",
                                pick(lang, "Hinweis (Übersprungen)", "Note (Skipped)"),
                                entry.file_name
                            )
                        } else {
                            format!("Log: {}", entry.file_name)
                        };
                        let body = format_status_note(
                            entry.error_log.as_deref(),
                            entry.savings_pct,
                            lang,
                        )
                        .unwrap_or_default();
                        self.log_modal = Some(LogModalState {
                            title,
                            subtitle: entry.source_path.clone(),
                            body,
                            copied: false,
                        });
                    }
                }
                HistoryMsg::RemoveSkipEntry(src) => {
                    let core = Arc::clone(&self.core);
                    return Task::perform(
                        async move {
                            core.remove_skip_entry(src)
                                .await
                                .map_err(|e| e.to_string())?;
                            Ok(())
                        },
                        Message::ActionRefreshed,
                    );
                }
            },

            Message::HistoryEntryRetried(res) => {
                return self.after_retry(matches!(res, Ok(true)));
            }

            Message::FailedHistoryRetried(res) => {
                return self.after_retry(matches!(res, Ok(count) if count > 0));
            }

            Message::Pipeline(PipelineMsg::OpenSettings) => {
                self.active_section = NavSection::Settings;
            }

            Message::Settings(smsg) => match smsg {
                SettingsMsg::OpenPipeline => {
                    self.active_section = NavSection::Pipeline;
                }
                SettingsMsg::Save => {
                    let updated = self.settings_state.build_settings_for_save();
                    self.settings_state.saving = true;
                    self.settings_state.save_message = None;
                    return self.save_settings_async(updated);
                }
                SettingsMsg::Discard => {
                    self.settings_state.sync_from_settings(&self.settings);
                    self.settings_state.save_message = None;
                    // Das Farbschema gilt schon beim Auswählen, also auch zurücknehmen.
                    self.is_dark = resolve_is_dark(self.settings.theme);
                    self.telemetry.clear_cache();
                }
                SettingsMsg::ToggleDryRun(checked) => {
                    if checked {
                        self.settings_state.draft.dry_run = true;
                        self.settings_state.draft.replace_originals = false;
                    } else if self.settings_state.draft.dry_run {
                        self.confirm_modal = Some(ConfirmModal::EnableReplaceMode);
                    }
                }
                SettingsMsg::ToggleDeleteCorrupt(checked) => {
                    if checked {
                        self.confirm_modal = Some(ConfirmModal::EnableDeleteCorrupt);
                    } else {
                        self.settings_state.draft.delete_corrupt_files = false;
                    }
                }
                SettingsMsg::DryRunOutputDirChanged(v) => {
                    self.settings_state.draft.dry_run_output_dir = v;
                }
                SettingsMsg::BrowseFolder(target) => {
                    let title = pick(self.lang(), "Ordner auswählen", "Select Folder").to_string();
                    return Task::perform(
                        async move {
                            let picked = rfd::AsyncFileDialog::new()
                                .set_title(title)
                                .pick_folder()
                                .await
                                .map(|h| h.path().to_path_buf());
                            (target, picked)
                        },
                        |(t, p)| Message::SettingsFolderPicked(t, p),
                    );
                }
                SettingsMsg::VideoCodecChanged(c) => self.settings_state.draft.video_codec = c,
                SettingsMsg::EncoderBackendChanged(b) => {
                    self.settings_state.draft.encoder_backend = b
                }
                SettingsMsg::OutputFormatChanged(f) => self.settings_state.draft.output_format = f,
                SettingsMsg::AudioModeChanged(m) => self.settings_state.draft.audio_mode = m,
                SettingsMsg::SmartAudioSurroundChanged(s) => {
                    self.settings_state.draft.smart_audio_surround = s
                }
                SettingsMsg::KeepAudioLangsChanged(v) => {
                    self.settings_state.keep_audio_langs_input = v
                }
                SettingsMsg::KeepSubtitleLangsChanged(v) => {
                    self.settings_state.keep_subtitle_langs_input = v
                }
                SettingsMsg::SearchSpeedChanged(s) => self.settings_state.draft.search_speed = s,
                SettingsMsg::PreserveHdrChanged(v) => {
                    self.settings_state.draft.preserve_hdr_metadata = v
                }
                SettingsMsg::ProtectWeakScenesChanged(v) => {
                    self.settings_state.draft.protect_weak_scenes = v
                }
                SettingsMsg::RestoreFilmGrainChanged(v) => {
                    self.settings_state.draft.restore_film_grain = v;
                    // Werkzeug gleich mitladen, damit der nächste Job schon Korn bekommt.
                    if v
                        && !crate::media::film_grain::is_grain_tool_installed()
                        && self.settings_state.downloading_tool.is_none()
                    {
                        self.settings_state.downloading_tool = Some("grav1synth".to_string());
                        self.settings_state.tool_message = None;
                        let core = Arc::clone(&self.core);
                        return Task::perform(
                            async move {
                                core.download_tool("grav1synth".to_string())
                                    .await
                                    .map_err(|e| e.to_string())
                            },
                            Message::ToolDownloaded,
                        );
                    }
                }
                SettingsMsg::RefreshEncoders => {
                    self.settings_state.checking_encoders = true;
                    let core = Arc::clone(&self.core);
                    return Task::perform(
                        async move {
                            core.detect_encoders(true)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::EncodersDetected,
                    );
                }
                SettingsMsg::LanguageChanged(l) => self.settings_state.draft.language = l,
                SettingsMsg::ThemeChanged(t) => {
                    self.settings_state.draft.theme = t;
                    self.is_dark = resolve_is_dark(t);
                    self.telemetry.clear_cache();
                }
                SettingsMsg::SsdFallbackPathChanged(v) => {
                    self.settings_state.draft.ssd_fallback_path = v
                }
                SettingsMsg::CleanupTempFiles => {
                    let core = Arc::clone(&self.core);
                    return Task::perform(
                        async move {
                            core.cleanup_temp_files()
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::TempCleaned,
                    );
                }
                SettingsMsg::CheckTools => {
                    self.settings_state.checking_tools = true;
                    self.settings_state.tool_message = None;
                    let core = Arc::clone(&self.core);
                    return Task::perform(
                        async move { core.check_tools_online().await.map_err(|e| e.to_string()) },
                        Message::ToolsChecked,
                    );
                }
                SettingsMsg::DownloadTool(name) => {
                    self.settings_state.downloading_tool = Some(name.to_string());
                    self.settings_state.tool_message = None;
                    let core = Arc::clone(&self.core);
                    return Task::perform(
                        async move {
                            core.download_tool(name.to_string())
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::ToolDownloaded,
                    );
                }
                SettingsMsg::ToggleAdvanced => {
                    self.settings_state.advanced_open = !self.settings_state.advanced_open;
                }
                SettingsMsg::QualityMetricChanged(m) => {
                    self.settings_state.draft.quality_metric = m;
                    self.settings_state.sync_quality_target_input();
                }
                SettingsMsg::QualityTargetInputChanged(v) => {
                    self.settings_state.quality_target_input = v
                }
                SettingsMsg::MinSavingsInputChanged(v) => {
                    self.settings_state.min_savings_input = v
                }
                SettingsMsg::EncoderProfileChanged(p) => {
                    self.settings_state.draft.encoder_profile = p
                }
                SettingsMsg::AqStrengthInputChanged(v) => {
                    self.settings_state.aq_strength_input = v
                }
                SettingsMsg::MaxWorkers4kInputChanged(v) => {
                    self.settings_state.max_workers_4k_input = v
                }
                SettingsMsg::MaxWorkersHdInputChanged(v) => {
                    self.settings_state.max_workers_hd_input = v
                }
                SettingsMsg::SkipCodecsInputChanged(v) => {
                    self.settings_state.skip_codecs_input = v
                }
                SettingsMsg::AbAv1PathChanged(v) => self.settings_state.draft.ab_av1_path = v,
                SettingsMsg::FfmpegPathChanged(v) => self.settings_state.draft.ffmpeg_path = v,
                SettingsMsg::FfprobePathChanged(v) => self.settings_state.draft.ffprobe_path = v,
                SettingsMsg::AutoCheckUpdatesChanged(v) => {
                    self.settings_state.draft.auto_check_updates = v
                }
                SettingsMsg::OpenChangelog => self.changelog_open = true,
                SettingsMsg::CheckUpdates => return self.spawn_update_check(false),
                SettingsMsg::InstallUpdate => return self.spawn_install_update(),
            },

            Message::SettingsFolderPicked(target, path_opt) => {
                if let Some(p) = path_opt {
                    let s = p.to_string_lossy().into_owned();
                    match target {
                        FolderPickerTarget::DryRunOutputDir => {
                            self.settings_state.draft.dry_run_output_dir = s
                        }
                        FolderPickerTarget::SsdFallbackPath => {
                            self.settings_state.draft.ssd_fallback_path = s
                        }
                    }
                }
            }

            Message::SettingsSaved(res) => {
                // Sprache und Überwachung speichern sich sofort von anderen Seiten aus.
                let from_settings_page = std::mem::take(&mut self.settings_state.saving);
                match res {
                    Ok(saved) if !from_settings_page => {
                        self.settings = *saved;
                        self.settings_state.adopt_instant_settings(&self.settings);
                        return self.trigger_refresh(false);
                    }
                    Ok(saved) => {
                        let saved = *saved;
                        self.settings = saved.clone();
                        self.is_dark = resolve_is_dark(saved.theme);
                        self.telemetry.clear_cache();
                        self.settings_state.sync_from_settings(&saved);
                        self.settings_state.save_message = Some((
                            pick(
                                self.lang(),
                                "Gespeichert.",
                                "Saved.",
                            )
                            .to_string(),
                            false,
                        ));
                        let core1 = Arc::clone(&self.core);
                        let core2 = Arc::clone(&self.core);
                        return Task::batch([
                            self.trigger_refresh(false),
                            Task::perform(
                                async move { core1.check_tools().await.map_err(|e| e.to_string()) },
                                Message::ToolsChecked,
                            ),
                            Task::perform(
                                async move {
                                    core2
                                        .detect_encoders(false)
                                        .await
                                        .map_err(|e| e.to_string())
                                },
                                Message::EncodersDetected,
                            ),
                        ]);
                    }
                    Err(err) => {
                        self.settings_state.save_message = Some((
                            format!("{}: {err}", pick(self.lang(), "Fehler", "Error")),
                            true,
                        ));
                    }
                }
            }

            Message::ToolsChecked(res) => {
                self.settings_state.checking_tools = false;
                let lang = self.lang();
                match res {
                    Ok(ts) => {
                        let auto_task = if std::mem::take(&mut self.auto_tool_update_pending) {
                            self.spawn_auto_tool_update(&ts)
                        } else {
                            None
                        };
                        let first_err = ts
                            .ab_av1
                            .check_error
                            .as_ref()
                            .or(ts.ffmpeg.check_error.as_ref())
                            .or(ts.ffprobe.check_error.as_ref())
                            .cloned();
                        self.settings_state.tools_status = Some(ts);
                        if let Some(err) = first_err {
                            self.settings_state.tool_message = Some((
                                format!(
                                    "{}: {err}",
                                    pick(
                                        lang,
                                        "Online-Versionsabgleich teilweise fehlgeschlagen",
                                        "Online version check partially failed",
                                    )
                                ),
                                true,
                            ));
                        } else if matches!(self.settings_state.tool_message, Some((_, true))) {
                            self.settings_state.tool_message = None;
                        }
                        if let Some(task) = auto_task {
                            return task;
                        }
                    }
                    Err(err) => {
                        self.settings_state.tool_message = Some((
                            format!(
                                "{}: {err}",
                                pick(lang, "Tool-Prüfung fehlgeschlagen", "Tool check failed")
                            ),
                            true,
                        ));
                    }
                }
            }

            Message::ToolsAutoUpdated(results) => {
                self.settings_state.downloading_tool = None;
                let lang = self.lang();
                let mut ok_parts = Vec::new();
                let mut err_parts = Vec::new();
                for res in results {
                    match res {
                        Ok(dl) => {
                            let ver = dl
                                .version
                                .as_deref()
                                .and_then(|v| {
                                    if dl.tool == "ab-av1" {
                                        crate::media::tools::parse_ab_av1_version(v)
                                    } else {
                                        crate::media::tools::parse_ffmpeg_version(v).map(|fv| {
                                            match crate::media::tools::parse_ffmpeg_build(v) {
                                                Some(b) => format!(
                                                    "{} (Build {})",
                                                    fv.display(),
                                                    b.date.format("%d.%m.%Y")
                                                ),
                                                None => fv.display(),
                                            }
                                        })
                                    }
                                })
                                .map(|v| format!(" {v}"))
                                .unwrap_or_default();
                            ok_parts.push(format!("{}{ver}", dl.tool));
                        }
                        Err(e) => err_parts.push(e),
                    }
                }
                tracing::info!(updated = ?ok_parts, errors = ?err_parts, "Automatisches Tool-Update");
                let notice = if err_parts.is_empty() {
                    (
                        format!(
                            "{} {}",
                            pick(lang, "Werkzeuge automatisch aktualisiert:", "Tools updated automatically:"),
                            ok_parts.join(", ")
                        ),
                        false,
                    )
                } else {
                    (
                        format!(
                            "{} {}",
                            pick(lang, "Automatisches Tool-Update fehlgeschlagen:", "Automatic tool update failed:"),
                            err_parts.join(" | ")
                        ),
                        true,
                    )
                };
                self.tool_notice = Some((notice.0, notice.1, Instant::now()));
                self.settings_state.checking_tools = true;
                let core1 = Arc::clone(&self.core);
                let core2 = Arc::clone(&self.core);
                return Task::batch([
                    Task::perform(
                        async move { core1.check_tools_online().await.map_err(|e| e.to_string()) },
                        Message::ToolsChecked,
                    ),
                    Task::perform(
                        async move {
                            core2
                                .detect_encoders(false)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::EncodersDetected,
                    ),
                ]);
            }

            Message::DismissToolNotice => self.tool_notice = None,

            Message::EncodersDetected(res) => {
                self.settings_state.checking_encoders = false;
                self.settings_state.encoder_caps = res.ok();
            }

            Message::ToolDownloaded(res) => {
                self.settings_state.downloading_tool = None;
                let lang = self.lang();
                match res {
                    Ok(dl) => {
                        let ver = dl
                            .version
                            .as_deref()
                            .map(|v| format!(" ({v})"))
                            .unwrap_or_default();
                        self.settings_state.tool_message = Some((
                            match lang {
                                AppLanguage::De => format!("{} geladen{ver}.", dl.tool),
                                AppLanguage::En => format!("{} downloaded{ver}.", dl.tool),
                            },
                            false,
                        ));
                        self.settings_state.checking_tools = true;
                        let core1 = Arc::clone(&self.core);
                        let core2 = Arc::clone(&self.core);
                        return Task::batch([
                            Task::perform(
                                async move {
                                    core1.check_tools_online().await.map_err(|e| e.to_string())
                                },
                                Message::ToolsChecked,
                            ),
                            Task::perform(
                                async move {
                                    core2
                                        .detect_encoders(false)
                                        .await
                                        .map_err(|e| e.to_string())
                                },
                                Message::EncodersDetected,
                            ),
                        ]);
                    }
                    Err(err) => {
                        self.settings_state.tool_message = Some((
                            format!(
                                "{}: {err}",
                                pick(lang, "Download fehlgeschlagen", "Download failed")
                            ),
                            true,
                        ));
                    }
                }
            }

            Message::TempCleaned(res) => {
                let lang = self.lang();
                self.settings_state.cleanup_message = Some(match res {
                    Ok(rep) => format_cleanup_result(rep.removed_dirs, rep.freed_bytes, lang),
                    Err(err) => format!(
                        "{}: {err}",
                        pick(lang, "Bereinigung fehlgeschlagen", "Cleanup failed")
                    ),
                });
            }

            Message::SchedulerActionDone(res) => {
                if let Ok(snap) = res {
                    self.scheduler = snap;
                }
                return self.trigger_refresh(false);
            }

            Message::AbortDone => {
                self.scheduler = self.core.get_scheduler_snapshot();
                return self.trigger_refresh(false);
            }

            Message::ActionRefreshed(res) => {
                if let Err(err) = res {
                    self.load_error = Some(err);
                }
                return self.trigger_refresh(false);
            }

            Message::UpdateChecked { silent, result } => {
                self.checking_update = false;
                let lang = self.lang();
                match result {
                    Ok(Some(upd)) => {
                        self.update_status_text = Some(match lang {
                            AppLanguage::De => format!("Neue Version v{} verfügbar.", upd.version),
                            AppLanguage::En => format!("New version v{} available.", upd.version),
                        });
                        self.pending_update = Some(upd);
                    }
                    Ok(None) => {
                        self.pending_update = None;
                        if !silent {
                            self.update_status_text = Some(
                                pick(
                                    lang,
                                    "Bitcrimp ist auf dem neuesten Stand.",
                                    "Bitcrimp is up to date.",
                                )
                                .to_string(),
                            );
                        }
                    }
                    Err(err) => {
                        if !silent {
                            self.update_status_text = Some(match lang {
                                AppLanguage::De => format!(
                                    "Update-Prüfung nicht möglich (GitHub Release fehlt oder offline): {err}"
                                ),
                                AppLanguage::En => format!(
                                    "Update check failed (GitHub release missing or offline): {err}"
                                ),
                            });
                        }
                    }
                }
            }

            Message::UpdateInstalled(res) => {
                match res {
                    Ok(()) => {
                        // Installer wurde gestartet; App sauber herunterfahren
                        let core = Arc::clone(&self.core);
                        return Task::perform(
                            async move {
                                core.abort_and_cleanup().await;
                            },
                            |_| Message::Noop,
                        )
                        .chain(iced::exit());
                    }
                    Err(err) => {
                        let lang = self.lang();
                        let msg = match lang {
                            AppLanguage::De => format!("Update-Installation fehlgeschlagen: {err}"),
                            AppLanguage::En => format!("Update installation failed: {err}"),
                        };
                        self.update_status_text = Some(msg.clone());
                        self.update_install_error = Some(msg);
                        self.update_progress_pct = None;
                        self.installing_update = false;
                    }
                }
            }

            Message::RevealResult(res) => {
                if let Err(err) = res {
                    let lang = self.lang();
                    self.load_error = Some(match lang {
                        AppLanguage::De => {
                            format!("Ordner konnte nicht im Explorer geöffnet werden: {err}")
                        }
                        AppLanguage::En => format!("Could not open folder in Explorer: {err}"),
                    });
                }
            }

            Message::ConfirmAccept => {
                let Some(kind) = self.confirm_modal.take() else {
                    return Task::none();
                };
                match kind {
                    ConfirmModal::AbortScheduler => {
                        let core = Arc::clone(&self.core);
                        return Task::perform(
                            async move {
                                core.abort_and_cleanup().await;
                            },
                            |_| Message::AbortDone,
                        );
                    }
                    ConfirmModal::ClearQueue(_) => {
                        let core = Arc::clone(&self.core);
                        self.queue_state.selected_ids.clear();
                        return Task::perform(
                            async move {
                                core.clear_queue().await.map_err(|e| e.to_string())?;
                                Ok(())
                            },
                            Message::ActionRefreshed,
                        );
                    }
                    ConfirmModal::ClearHistory(_) => {
                        let core = Arc::clone(&self.core);
                        return Task::perform(
                            async move {
                                core.clear_history().await.map_err(|e| e.to_string())?;
                                Ok(())
                            },
                            Message::ActionRefreshed,
                        );
                    }
                    ConfirmModal::ResetStats => {
                        let core = Arc::clone(&self.core);
                        return Task::perform(
                            async move {
                                core.reset_stats().await.map_err(|e| e.to_string())?;
                                Ok(())
                            },
                            Message::ActionRefreshed,
                        );
                    }
                    ConfirmModal::ClearSkipList(_) => {
                        let core = Arc::clone(&self.core);
                        return Task::perform(
                            async move {
                                core.clear_skip_list().await.map_err(|e| e.to_string())?;
                                Ok(())
                            },
                            Message::ActionRefreshed,
                        );
                    }
                    ConfirmModal::EnableReplaceMode => {
                        self.settings_state.draft.dry_run = false;
                        self.settings_state.draft.replace_originals = true;
                    }
                    ConfirmModal::EnableDeleteCorrupt => {
                        self.settings_state.draft.delete_corrupt_files = true;
                    }
                }
            }

            Message::ConfirmCancel => {
                self.confirm_modal = None;
            }

            Message::CloseLogModal => {
                self.log_modal = None;
            }

            Message::CopyLogModal => {
                if let Some(modal) = &mut self.log_modal {
                    modal.copied = true;
                    return iced::clipboard::write(modal.body.clone());
                }
            }

            Message::CloseChangelogModal => {
                self.changelog_open = false;
            }

            Message::KeyboardModifiers(mods) => {
                self.shift_held = mods.shift();
            }

            Message::EscapePressed => {
                if self.confirm_modal.is_some() {
                    self.confirm_modal = None;
                } else if self.log_modal.is_some() {
                    self.log_modal = None;
                } else if self.changelog_open {
                    self.changelog_open = false;
                }
            }

            Message::WindowEvent(id, ev) => match ev {
                window::Event::Opened { size, .. } | window::Event::Resized(size) => {
                    self.window_width = size.width;
                }
                window::Event::FileHovered(_) => {
                    self.queue_state.is_drag_over = true;
                }
                window::Event::FilesHoveredLeft => {
                    self.queue_state.is_drag_over = false;
                }
                window::Event::FileDropped(path) => {
                    self.queue_state.is_drag_over = false;
                    // Ordner werden durchsucht, eine einzelne Datei wird nur selbst eingereiht.
                    let folder_str = path.to_string_lossy().into_owned();
                    if self.scanning {
                        if !self.pending_drop_paths.contains(&folder_str) {
                            self.pending_drop_paths.push(folder_str);
                        }
                    } else {
                        self.active_section = NavSection::Queue;
                        return self.start_scan_paths(vec![folder_str]);
                    }
                }
                window::Event::CloseRequested if !self.shutting_down_window => {
                    self.shutting_down_window = true;
                    let core = Arc::clone(&self.core);
                    return Task::perform(
                        async move {
                            core.scheduler.graceful_shutdown().await;
                            id
                        },
                        Message::GracefulExitReady,
                    );
                }
                _ => {}
            },

            Message::GracefulExitReady(id) => {
                return window::close(id);
            }

            Message::Noop => {}
        }

        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let tokens = self.tokens();
        let lang = self.lang();

        let queue_open_count = self.summary.as_ref().map(|s| s.pending_count).unwrap_or(0)
            + self
                .summary
                .as_ref()
                .map(|s| s.active_count)
                .unwrap_or(0)
                .max(self.scheduler.active_workers.len() as i64);

        let version = self
            .app_info
            .as_ref()
            .map(|i| i.version.as_str())
            .unwrap_or(env!("CARGO_PKG_VERSION"));

        let sidebar_el = sidebar::view(
            self.active_section,
            version,
            self.settings.dry_run,
            queue_open_count,
            self.pending_update.is_some(),
            lang,
            tokens,
        )
        .map(Message::Sidebar);

        let mut main_col = Column::new().spacing(12).width(Length::Fill);

        if let Some(err) = &self.load_error {
            main_col = main_col.push(
                container(text(err.as_str()).size(TEXT_BODY).color(tokens.status_err))
                    .width(Length::Fill)
                    .padding([8, 12])
                    .style(banner_style(tokens, Tone::Err)),
            );
        }

        if let Some((msg, is_err, _)) = &self.tool_notice {
            let (icon, color, tone) = if *is_err {
                (Icon::AlertTriangle, tokens.status_err, Tone::Err)
            } else {
                (Icon::Download, tokens.status_ok, Tone::Ok)
            };
            main_col = main_col.push(
                container(
                    row![
                        render_icon(icon, 14.0, color),
                        text(msg.as_str()).size(TEXT_BODY).color(color).width(Length::Fill),
                        iced::widget::button(render_icon(Icon::X, 15.0, tokens.text_muted))
                            .padding(3)
                            .style(icon_button_style(tokens))
                            .on_press(Message::DismissToolNotice),
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 12])
                .style(banner_style(tokens, tone)),
            );
        }

        let content_width = self.window_width - sidebar::SIDEBAR_WIDTH - 2.0 * PAGE_PADDING;
        let section_view: Element<'_, Message> = match self.active_section {
            NavSection::Dashboard => dashboard::view(
                dashboard::DashboardData {
                    summary: self.summary.as_ref(),
                    scheduler: &self.scheduler,
                    history: &self.history,
                    telemetry: &self.telemetry,
                    telemetry_mode: self.telemetry_mode,
                    savings_mode: self.savings_mode,
                    pending_update: self.pending_update.as_ref(),
                    installing_update: self.installing_update,
                    update_progress_pct: self.update_progress_pct,
                    update_install_error: self.update_install_error.as_deref(),
                    update_banner_dismissed: self.pending_update.as_ref().is_some_and(|u| {
                        self.dismissed_update_version.as_deref() == Some(&u.version)
                    }),
                    anim_phase: self.anim_phase,
                    width: content_width,
                },
                lang,
                tokens,
            )
            .map(Message::Dashboard),
            NavSection::Queue => queue::view(
                &self.queue_state,
                &self.queue_jobs,
                &self.watched_folders,
                &self.settings,
                self.scanning,
                self.watch_scanning,
                self.scan_progress.as_ref(),
                self.last_scan_report.as_ref(),
                self.last_watch_report.as_ref(),
                &self.output_path_by_source,
                &self.scheduler.active_workers,
                self.anim_phase,
                content_width,
                lang,
                tokens,
            )
            .map(Message::Queue),
            NavSection::History => history::view(
                &self.history_state,
                &self.history,
                &self.skip_list,
                self.summary.as_ref(),
                content_width,
                lang,
                tokens,
            )
            .map(Message::History),
            NavSection::Pipeline => pipeline::view(&self.settings, content_width, lang, tokens)
                .map(Message::Pipeline),
            NavSection::Settings => settings::view(
                &self.settings_state,
                self.app_info.as_ref(),
                settings::UpdateInfo {
                    pending: self.pending_update.as_ref(),
                    status_text: self.update_status_text.as_deref(),
                    checking: self.checking_update,
                    installing: self.installing_update,
                    progress_pct: self.update_progress_pct,
                },
                lang,
                tokens,
            )
            .map(Message::Settings),
        };

        main_col = main_col.push(section_view);

        let main_scroll = scrollable(
            container(main_col)
                .width(Length::Fill)
                .padding(PAGE_PADDING),
        )
        .id(PAGE_SCROLL_ID)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(scrollable_style(tokens));

        let mut page = Column::new().push(main_scroll);
        if self.active_section == NavSection::Settings
            && let Some(bar) =
                settings::save_bar(&self.settings_state, &self.settings, lang, tokens)
        {
            page = page.push(bar.map(Message::Settings));
        }

        let mut base: Element<'_, Message> = container(
            row![sidebar_el, page]
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(canvas_style(tokens))
        .into();

        if self.changelog_open {
            base = changelog_modal_overlay(
                base,
                version,
                self.pending_update.as_ref(),
                lang,
                Message::CloseChangelogModal,
                tokens,
            );
        }

        if let Some(modal) = &self.log_modal {
            base = log_modal_overlay(
                base,
                modal.title.clone(),
                modal.subtitle.clone(),
                modal.body.clone(),
                modal.copied,
                lang,
                Message::CopyLogModal,
                Message::CloseLogModal,
                tokens,
            );
        }

        if let Some(confirm) = &self.confirm_modal {
            let (title, desc, confirm_lbl, destructive) = match confirm {
                ConfirmModal::AbortScheduler => (
                    pick(
                        lang,
                        "Laufende Videos sofort abbrechen?",
                        "Abort running videos now?",
                    )
                    .to_string(),
                    pick(
                        lang,
                        "Der Fortschritt der laufenden Videos geht verloren. Sie kommen zurück in die Liste und starten später von vorn. Deine Originale bleiben unberührt.",
                        "The progress of the running videos is lost. They return to the queue and start over later. Your originals are not touched.",
                    )
                    .to_string(),
                    pick(lang, "Sofort abbrechen", "Abort Immediately").to_string(),
                    true,
                ),
                ConfirmModal::ClearQueue(cnt) => (
                    pick(lang, "Liste leeren?", "Clear the queue?")
                        .to_string(),
                    match lang {
                        AppLanguage::De => format!(
                            "{cnt} wartende Videos werden aus der Liste genommen. Die Videos selbst bleiben erhalten, laufende werden zu Ende bearbeitet."
                        ),
                        AppLanguage::En => format!(
                            "{cnt} waiting videos are removed from the queue. The videos themselves stay, running ones are finished."
                        ),
                    },
                    pick(lang, "Liste leeren", "Clear queue").to_string(),
                    true,
                ),
                ConfirmModal::ClearHistory(cnt) => (
                    pick(lang, "Verlauf leeren?", "Clear history?").to_string(),
                    match lang {
                        AppLanguage::De => format!(
                            "{} Einträge werden aus der Liste gelöscht. Deine Videos, die Merkliste und beide Platz-Zähler bleiben erhalten.",
                            i18n::format_decimal(*cnt as f64, 0, lang)
                        ),
                        AppLanguage::En => format!(
                            "{} entries will be deleted from the list. Your videos, the skip list and both space counters are kept.",
                            i18n::format_decimal(*cnt as f64, 0, lang)
                        ),
                    },
                    pick(lang, "Verlauf leeren", "Clear history").to_string(),
                    true,
                ),
                ConfirmModal::ResetStats => (
                    pick(
                        lang,
                        "Gesamtzähler auf 0 setzen?",
                        "Reset the total counter to 0?",
                    )
                    .to_string(),
                    pick(
                        lang,
                        "Der eingesparte Platz seit Installation, die Rechenzeit und die Ergebnisse in der Übersicht beginnen wieder bei 0. Der Verlauf, die Merkliste und der Zähler seit Programmstart bleiben erhalten.",
                        "Space saved since installation, encode time and the outcome breakdown on the dashboard start again at 0. The history, the skip list and the counter since app start are kept.",
                    )
                    .to_string(),
                    pick(lang, "Auf 0 setzen", "Reset to 0").to_string(),
                    true,
                ),
                ConfirmModal::ClearSkipList(cnt) => (
                    pick(lang, "Merkliste leeren?", "Clear Skip List?").to_string(),
                    match lang {
                        AppLanguage::De => format!(
                            "{} Einträge werden von der Merkliste entfernt. Die Videos selbst bleiben unverändert. Beim nächsten Scan werden sie neu geprüft und landen bei Bedarf wieder in der Liste.",
                            i18n::format_decimal(*cnt as f64, 0, lang)
                        ),
                        AppLanguage::En => format!(
                            "{} entries will be removed from the Skip List. The videos themselves are not changed. The next scan checks them again and queues them if needed.",
                            i18n::format_decimal(*cnt as f64, 0, lang)
                        ),
                    },
                    pick(lang, "Merkliste leeren", "Clear Skip List").to_string(),
                    true,
                ),
                ConfirmModal::EnableReplaceMode => {
                    (
                        pick(
                            lang,
                            "Originale wirklich ersetzen?",
                            "Really replace originals?",
                        )
                        .to_string(),
                        match lang {
                            AppLanguage::De => String::from(
                                "Bitcrimp löscht dann jedes Original endgültig, sobald die neue Datei geprüft und vollständig gespeichert ist. Es gilt erst, wenn Du die Optionen speicherst."
                            ),
                            AppLanguage::En => String::from(
                                "Bitcrimp then permanently deletes each original once the new file is checked and completely stored. It only applies after you save the settings."
                            ),
                        },
                        pick(lang, "Ersetzen einschalten", "Turn on replacing").to_string(),
                        true,
                    )
                }
                ConfirmModal::EnableDeleteCorrupt => (
                    pick(
                        lang,
                        "Defekte Videos wirklich löschen lassen?",
                        "Really let Bitcrimp delete corrupt videos?",
                    )
                    .to_string(),
                    pick(
                        lang,
                        "Bitcrimp löscht dann Videos endgültig, die sich nicht abspielen lassen (z. B. abgebrochene Downloads). Vorher prüft es jede Datei neu mit ffprobe und ffmpeg. Nie bei Laufwerks- oder Zugriffsfehlern, bei Dateien jünger als 24 Stunden oder im Testmodus. Auf NAS-Freigaben gibt es keinen Papierkorb: Gelöschte Dateien sind weg. Jede Löschung steht im Verlauf.",
                        "Bitcrimp will then permanently delete videos that cannot be played (e.g. aborted downloads). It first re-checks each file with ffprobe and ffmpeg. Never on drive or access errors, files younger than 24 hours, or in Dry-Run mode. Network shares have no recycle bin: deleted files are gone. Every deletion is logged in the history.",
                    )
                    .to_string(),
                    pick(lang, "Löschen erlauben", "Allow deletion").to_string(),
                    true,
                ),
            };

            base = confirm_dialog_overlay(
                base,
                title,
                desc,
                confirm_lbl,
                pick(lang, "Zurück", "Back"),
                destructive,
                Message::ConfirmAccept,
                Message::ConfirmCancel,
                tokens,
            );
        }

        base
    }

    fn set_history(&mut self, history: Vec<JobHistoryEntry>) {
        let mut map = HashMap::new();
        for item in &history {
            if matches!(
                item.status,
                crate::models::HistoryStatus::Replaced
                    | crate::models::HistoryStatus::DryRunSaved
            ) && let Some(out_p) = &item.output_path
            {
                map.entry(item.source_path.clone())
                    .or_insert_with(|| out_p.clone());
            }
        }
        self.output_path_by_source = map;
        self.history = history;
    }

    fn trigger_refresh(&mut self, force_all: bool) -> Task<Message> {
        if self.refresh_in_flight {
            self.refresh_pending = true;
            return Task::none();
        }
        self.refresh_in_flight = true;
        let active = self.active_section;
        let need_queue = force_all || active == NavSection::Queue;
        let need_hist =
            force_all || active == NavSection::History || active == NavSection::Dashboard;
        let need_skip = force_all || active == NavSection::History;

        let core = Arc::clone(&self.core);
        Task::perform(
            async move {
                let summary = core
                    .get_dashboard_summary()
                    .await
                    .map_err(|e| e.to_string())?;
                let queue = if need_queue {
                    Some(core.get_queue_jobs().await.map_err(|e| e.to_string())?)
                } else {
                    None
                };
                let history = if need_hist {
                    Some(
                        core.get_history(None)
                            .await
                            .map_err(|e| e.to_string())?,
                    )
                } else {
                    None
                };
                let skips = if need_skip {
                    Some(core.get_skip_list().await.map_err(|e| e.to_string())?)
                } else {
                    None
                };
                let watched_folders = if need_queue {
                    Some(core.get_watched_folders().await.map_err(|e| e.to_string())?)
                } else {
                    None
                };
                Ok(RefreshPayload {
                    summary,
                    queue,
                    history,
                    skips,
                    watched_folders,
                })
            },
            Message::Refreshed,
        )
    }

    /// Startet wiederholte Videos sofort, aber nur, wenn sonst nichts wartet. Sonst würde ein
    /// einzelner Versuch die ganze Liste loslaufen lassen; dann zeigt Bitcrimp nur die Liste.
    fn after_retry(&mut self, requeued: bool) -> Task<Message> {
        if requeued && self.scheduler.state == SchedulerState::Idle {
            if self.summary.as_ref().is_some_and(|s| s.pending_count > 0) {
                self.active_section = NavSection::Queue;
            } else if let Ok(snap) = self.core.start_scheduler() {
                self.scheduler = snap;
            }
        }
        self.trigger_refresh(false)
    }

    fn save_settings_async(&self, updated: AppSettings) -> Task<Message> {
        let core = Arc::clone(&self.core);
        Task::perform(
            async move {
                core.update_settings(updated)
                    .await
                    .map(Box::new)
                    .map_err(|e| e.to_string())
            },
            Message::SettingsSaved,
        )
    }

    fn start_scan_paths(&mut self, paths: Vec<String>) -> Task<Message> {
        if paths.is_empty() {
            return Task::none();
        }
        self.scanning = true;
        self.load_error = None;
        let initial = ScanProgress {
            folder_path: paths[0].clone(),
            phase: ScanPhase::Discovering,
            discovered_files: 0,
            processed_files: 0,
            total_files: 0,
            enqueued_count: 0,
            skipped_count: 0,
            error_count: 0,
            current_file: None,
        };
        self.scan_progress = Some(initial.clone());
        if let Ok(mut guard) = self.scan_progress_shared.lock() {
            *guard = Some(initial);
        }

        let core = Arc::clone(&self.core);
        let shared = Arc::clone(&self.scan_progress_shared);

        Task::perform(
            async move {
                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                let fwd = tokio::spawn(async move {
                    while let Some(prog) = rx.recv().await {
                        if let Ok(mut g) = shared.lock() {
                            *g = Some(prog);
                        }
                    }
                });

                // Ein nicht lesbarer Pfad hält die übrigen nicht auf.
                let mut total: Option<ScanReport> = None;
                let mut failed: Vec<String> = Vec::new();
                for folder in paths {
                    match core.scan_folder(folder, Some(tx.clone())).await {
                        Ok(mut report) => {
                            if let Some(earlier) = total.take() {
                                report.add_earlier(earlier);
                            }
                            total = Some(report);
                        }
                        Err(e) => failed.push(e.to_string()),
                    }
                }
                drop(tx);
                let _ = fwd.await;
                match total {
                    Some(mut report) => {
                        report.error_count += failed.len();
                        report.errors.extend(failed);
                        Ok(report)
                    }
                    None => Err(failed.join("\n")),
                }
            },
            Message::ScanFinished,
        )
    }

    fn spawn_watch_scan(&mut self, only_folder_id: Option<String>) -> Task<Message> {
        self.watch_scanning = true;
        self.load_error = None;
        self.last_watch_cycle_at = Some(Instant::now());

        let core = Arc::clone(&self.core);
        let shared = Arc::clone(&self.scan_progress_shared);

        Task::perform(
            async move {
                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                let fwd = tokio::spawn(async move {
                    while let Some(prog) = rx.recv().await {
                        if let Ok(mut g) = shared.lock() {
                            *g = Some(prog);
                        }
                    }
                });

                let report = core
                    .scan_watched_folders(only_folder_id, Some(tx.clone()))
                    .await
                    .map_err(|e| e.to_string())?;
                drop(tx);
                let _ = fwd.await;
                let folders = core
                    .get_watched_folders()
                    .await
                    .map_err(|e| e.to_string())?;
                Ok((report, folders))
            },
            Message::WatchScanFinished,
        )
    }

    fn spawn_reveal_path(&mut self, path: String) -> Task<Message> {
        self.load_error = None;
        let core = Arc::clone(&self.core);
        Task::perform(
            async move {
                core.reveal_in_explorer(path)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::RevealResult,
        )
    }

    fn spawn_update_check(&mut self, silent: bool) -> Task<Message> {
        self.checking_update = true;
        self.update_install_error = None;
        if !silent {
            self.update_status_text = None;
        }
        let ver = self
            .app_info
            .as_ref()
            .map(|i| i.version.as_str())
            .unwrap_or(env!("CARGO_PKG_VERSION"))
            .to_string();

        Task::perform(
            async move { updater::check_for_update(&ver).await },
            move |result| Message::UpdateChecked { silent, result },
        )
    }

    fn spawn_install_update(&mut self) -> Task<Message> {
        let Some(upd) = self.pending_update.clone() else {
            return Task::none();
        };
        self.installing_update = true;
        self.update_install_error = None;
        self.update_progress_pct = Some(0.0);
        self.update_progress_shared.store(0, Ordering::Relaxed);

        let shared_pct = Arc::clone(&self.update_progress_shared);
        Task::perform(
            async move {
                updater::download_and_launch_installer(&upd, |pct| {
                    let permille = (pct.clamp(0.0, 100.0) * 10.0).round() as u32;
                    shared_pct.store(permille, Ordering::Relaxed);
                })
                .await
                .map(|_| ())
            },
            Message::UpdateInstalled,
        )
    }
}
