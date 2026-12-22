//! Rendert jede Seite mit erfundenen Daten als Bild, ohne Fenster, Datenbank oder Encoder.
//!
//! `BITCRIMP_PREVIEW_DIR=<Ordner> cargo test --lib preview -- --ignored`

use std::path::PathBuf;

use chrono::{Duration as ChronoDuration, Local};
use iced::{Settings, Size};

use super::*;
use crate::models::{
    ActiveWorkerSnapshot, HardwareSnapshot, HistoryStatus, QueueStatus, SchedulerState, SkipReason,
    StagingLocation,
};
use crate::ui::theme::UI_FONT;

const GIB: f64 = 1_073_741_824.0;
const TITLES: [&str; 12] = [
    "Nordlicht über Tromsø (2021).mkv",
    "Die Bäckerei am Fluss S01E03.mkv",
    "Gipfelsturm (2019) 2160p.mkv",
    "Hafenkante S04E11.mkv",
    "Der letzte Leuchtturm (1998).mkv",
    "Sommer in Kalabrien.mp4",
    "Bahnhof Mitte S02E08.mkv",
    "Wüstenwind (2023) 2160p HDR.mkv",
    "Das Uhrwerk (2008).mkv",
    "Kleine Inseln S01E01 - Eine ziemlich lange Folge mit langem Namen 1080p WEB-DL.mkv",
    "Winterquartier (2015).mkv",
    "Kartografie der Stille.avi",
];

fn queue_job(i: usize, status: QueueStatus) -> QueueJob {
    let uhd = i % 5 == 2;
    let folder = if i % 3 == 0 { r"\\NAS\Serien" } else { r"\\NAS\Filme" };
    let name = TITLES[i % TITLES.len()].to_string();
    QueueJob {
        id: format!("job-{i}"),
        source_path: format!(r"{folder}\{name}"),
        file_name: name,
        folder_group: folder.to_string(),
        source_size_bytes: ((2.1 + (i * 7 % 23) as f64) * GIB) as i64,
        priority: i32::from(i == 1),
        sort_order: i as i64,
        status,
        width: Some(if uhd { 3840 } else { 1920 }),
        height: Some(if uhd { 2160 } else { 1080 }),
        codec: Some(if i % 2 == 0 { "h264" } else { "hevc" }.to_string()),
        bitrate: Some(9_400_000),
        duration_secs: Some(5400.0 + i as f64 * 61.0),
        fps: Some(23.976),
        interlaced: Some(false),
        determined_cq: None,
        predicted_vmaf: None,
        predicted_savings_pct: None,
        staging_location: None,
        progress_pct: 0.0,
        current_fps: None,
        eta_secs: None,
        error_message: None,
        created_at: Local::now().to_rfc3339(),
        updated_at: Local::now().to_rfc3339(),
    }
}

fn history_entry(i: usize) -> JobHistoryEntry {
    let old = ((3.0 + (i * 11 % 29) as f64) * GIB) as i64;
    let pct = 38.0 + (i * 13 % 37) as f64;
    let status = match i % 12 {
        5 => HistoryStatus::Skipped,
        9 => HistoryStatus::Failed,
        _ => HistoryStatus::Replaced,
    };
    let done = status == HistoryStatus::Replaced;
    let saved = if done { (old as f64 * pct / 100.0) as i64 } else { 0 };
    let name = TITLES[(i + 3) % TITLES.len()].to_string();
    JobHistoryEntry {
        id: format!("hist-{i}"),
        source_path: format!(r"\\NAS\Filme\{name}"),
        output_path: done.then(|| format!(r"\\NAS\Filme\{name}")),
        file_name: name,
        old_size_bytes: old,
        new_size_bytes: done.then_some(old - saved),
        savings_bytes: saved,
        savings_pct: done.then_some(pct),
        determined_cq: done.then_some(29.0 + (i * 3 % 11) as f64 + (i % 4) as f64 * 0.25),
        quality_metric: done.then(|| "vmaf".to_string()),
        quality_score: done.then_some(95.0 + (i % 9) as f64 * 0.1),
        encoder_profile: Some("av1_nvenc p7".to_string()),
        duration_secs: 640.0 + i as f64 * 37.0,
        status,
        error_log: match status {
            HistoryStatus::Failed => Some("Netzlaufwerk nicht erreichbar".to_string()),
            HistoryStatus::Skipped => Some("Ersparnis zu gering (4 %)".to_string()),
            _ => None,
        },
        finished_at: (Local::now() - ChronoDuration::hours(i as i64 * 7 + i as i64 % 5)).to_rfc3339(),
    }
}

fn worker(slot: usize, step: QueueStatus) -> ActiveWorkerSnapshot {
    let encoding = step == QueueStatus::Encoding;
    ActiveWorkerSnapshot {
        slot_id: slot,
        job_id: format!("active-{slot}"),
        file_name: TITLES[(slot * 2) % TITLES.len()].to_string(),
        staging_location: Some(StagingLocation::Ram),
        width: Some(if slot == 1 { 3840 } else { 1920 }),
        height: Some(if slot == 1 { 2160 } else { 1080 }),
        determined_cq: encoding.then_some(31.25),
        quality_metric: "vmaf".to_string(),
        quality_target: 95.0,
        step,
        progress_pct: if encoding { 62.0 } else { 14.0 },
        stage_progress_pct: Some(if encoding { 58.0 } else { 40.0 }),
        stage_detail: (!encoding).then(|| "CQ 34 · VMAF 94".to_string()),
        fps: encoding.then_some(284.0),
        eta_secs: encoding.then_some(431),
    }
}

/// App im Speicher mit erfundenen Daten. `workers` = 0 zeigt den Ruhezustand.
fn app(workers: usize, filled: bool, dark: bool, lang: AppLanguage) -> BitcrimpApp {
    let (mut app, _) = BitcrimpApp::with_core(AppCore::in_memory());
    app.is_dark = dark;
    app.settings.language = lang;
    app.settings.dry_run = !filled;
    app.settings_state.sync_from_settings(&app.settings);
    app.app_info = Some(AppInfo {
        name: "Bitcrimp".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        db_path: r"C:\Beispiel\bitcrimp.db".to_string(),
        platform: "windows".to_string(),
        dry_run: !filled,
    });
    let queue: Vec<QueueJob> = if filled {
        (0..17)
            .map(|i| queue_job(i, if i < workers { QueueStatus::Encoding } else { QueueStatus::Pending }))
            .collect()
    } else {
        Vec::new()
    };
    let history: Vec<JobHistoryEntry> = if filled { (0..70).map(history_entry).collect() } else { Vec::new() };
    let old: i64 = history.iter().map(|h| h.old_size_bytes).sum();
    let saved: i64 = history.iter().map(|h| h.savings_bytes).sum();
    let count = |s: HistoryStatus| history.iter().filter(|h| h.status == s).count() as i64;
    app.summary = Some(DashboardSummary {
        pending_count: (queue.len() - workers.min(queue.len())) as i64,
        active_count: workers as i64,
        completed_count: count(HistoryStatus::Replaced),
        skipped_count: count(HistoryStatus::Skipped),
        failed_count: count(HistoryStatus::Failed),
        total_saved_bytes: saved * 3,
        total_encode_secs: 412_000.0,
        dry_run: !filled,
        total_old_bytes: old * 3,
        lifetime_replaced_count: count(HistoryStatus::Replaced) * 3,
        lifetime_dry_run_count: 0,
        lifetime_skipped_count: count(HistoryStatus::Skipped) * 3,
        lifetime_failed_count: count(HistoryStatus::Failed),
        stats_reset_at: None,
        pending_bytes: queue.iter().map(|q| q.source_size_bytes).sum(),
        next_files: queue
            .iter()
            .skip(8)
            .take(3)
            .map(|q| (q.file_name.clone(), q.source_size_bytes))
            .collect(),
    });
    app.set_history(history);
    app.queue_jobs = queue;
    if filled {
        app.skip_list = (0..4)
            .map(|i| SkipListEntry {
                source_path: format!(r"\\NAS\Filme\{}", TITLES[i + 4]),
                file_name: TITLES[i + 4].to_string(),
                file_size_bytes: (3.4 * GIB) as i64,
                file_mtime: None,
                reason: SkipReason::LowSavings,
                predicted_savings_pct: Some(4.0),
                details: Some("Ersparnis zu gering (4 %)".to_string()),
                created_at: Local::now().to_rfc3339(),
            })
            .collect();
        app.watched_folders = vec![WatchedFolder {
            id: "w1".to_string(),
            path: r"\\NAS\Filme".to_string(),
            enabled: true,
            last_scanned_at: Some(Local::now().to_rfc3339()),
            last_new_count: 2,
            last_total_files: 814,
            last_error: None,
            created_at: Local::now().to_rfc3339(),
        }];
    }
    app.scheduler.state = if workers > 0 { SchedulerState::Running } else { SchedulerState::Idle };
    app.scheduler.hardware = HardwareSnapshot {
        gpu_name: Some("NVIDIA GeForce RTX".to_string()),
        gpu_encode_pct: Some(if workers > 0 { 87.0 } else { 0.0 }),
        vram_used_bytes: Some((4.2 * GIB) as u64),
        vram_total_bytes: Some((16.0 * GIB) as u64),
        gpu_temp_c: Some(if workers > 0 { 61 } else { 38 }),
        cpu_usage_pct: if workers > 0 { 34.0 } else { 3.0 },
        ram_used_bytes: (21.4 * GIB) as u64,
        ram_total_bytes: (64.0 * GIB) as u64,
        ramdisk_used_bytes: None,
        ramdisk_total_bytes: None,
    };
    if workers > 0 {
        app.scheduler.total_fps = 412.0;
        app.scheduler.files_per_hour = 5.6;
        app.scheduler.estimated_remaining_secs = Some(9_700);
        app.scheduler.nas_io_busy = true;
        let steps = [QueueStatus::Encoding, QueueStatus::Analyzing, QueueStatus::CopyingBack, QueueStatus::Verifying];
        app.scheduler.active_workers =
            (0..workers).map(|i| worker(i, steps[i % steps.len()])).collect();
    }
    let live = app.scheduler.clone();
    for i in 0..110 {
        let mut snap = live.clone();
        let wave = (i as f64 * 0.21).sin();
        if workers > 0 {
            snap.total_fps = 390.0 + wave * 46.0 + (i * 17 % 23) as f64;
            snap.hardware.gpu_encode_pct = Some(84.0 + wave * 7.0);
            snap.hardware.cpu_usage_pct = 33.0 + wave * 9.0;
        }
        app.telemetry.push(&snap);
    }
    app
}

fn shoot(app: &mut BitcrimpApp, name: &str, width: f32, height: f32) {
    let Ok(dir) = std::env::var("BITCRIMP_PREVIEW_DIR") else {
        return;
    };
    app.window_width = width;
    let settings = Settings {
        default_font: UI_FONT,
        ..Settings::default()
    };
    let theme = app.theme();
    let mut ui = iced_test::Simulator::with_size(settings, Size::new(width, height), app.view());
    let image = ui.snapshot(&theme).expect("Seite lässt sich zeichnen");
    assert!(image.matches_image(PathBuf::from(dir).join(name)).expect("Bild lässt sich speichern"));
}

#[test]
#[ignore = "schreibt Vorschaubilder nach BITCRIMP_PREVIEW_DIR"]
fn preview_all_pages() {
    let pages = [
        (NavSection::Dashboard, "uebersicht", 1200.0),
        (NavSection::Queue, "liste", 1300.0),
        (NavSection::History, "verlauf", 1000.0),
        (NavSection::Pipeline, "ablauf", 900.0),
        (NavSection::Settings, "optionen", 2100.0),
    ];
    for (theme, dark) in [("dunkel", true), ("hell", false)] {
        let mut full = app(2, true, dark, AppLanguage::De);
        for (section, name, height) in pages {
            full.active_section = section;
            shoot(&mut full, &format!("{name}-{theme}"), 1360.0, height);
        }
    }
    let mut full = app(2, true, true, AppLanguage::En);
    for (section, name, height) in pages {
        full.active_section = section;
        shoot(&mut full, &format!("{name}-schmal-en"), 980.0, if name == "uebersicht" { 1500.0 } else { height });
    }
    shoot(&mut app(2, true, true, AppLanguage::En), "uebersicht-en", 1360.0, 1200.0);

    let mut full = app(2, true, true, AppLanguage::De);
    full.active_section = NavSection::Queue;
    full.queue_state.watch_expanded = true;
    full.queue_state.is_drag_over = true;
    full.queue_state.selected_ids = ["job-4", "job-6"].map(String::from).into();
    shoot(&mut full, "liste-auswahl", 1360.0, 900.0);
    full.active_section = NavSection::History;
    full.history_state.active_tab = history::HistoryTab::SkipList;
    shoot(&mut full, "merkliste", 1360.0, 700.0);

    full.active_section = NavSection::Settings;
    let tool = |name: &str, update_state| crate::media::tools::ToolInfo {
        name: name.to_string(),
        path: Some(format!(r"C:\Beispiel\tools\{name}.exe")),
        version: Some("8.0".to_string()),
        available: true,
        installed_version: Some("8.0".to_string()),
        latest_version: Some("9.1".to_string()),
        update_state,
        check_error: None,
    };
    use crate::media::tools::ToolUpdateState;
    let state = &mut full.settings_state;
    state.advanced_open = true;
    state.checking_tools = false;
    state.checking_encoders = false;
    state.min_savings_input = "15".to_string();
    state.draft.dry_run = true;
    state.cleanup_message = Some("Nichts zum Aufräumen gefunden.".to_string());
    state.tools_status = Some(crate::media::tools::ToolsStatus {
        ab_av1: tool("ab-av1", ToolUpdateState::UpToDate),
        ffmpeg: tool("ffmpeg", ToolUpdateState::UpdateAvailable),
        ffprobe: tool("ffprobe", ToolUpdateState::Missing),
    });
    shoot(&mut full, "optionen-erweitert", 1360.0, 2700.0);

    for (i, modal) in [
        ConfirmModal::AbortScheduler,
        ConfirmModal::ClearQueue(15),
        ConfirmModal::ClearHistory(70),
        ConfirmModal::ResetStats,
        ConfirmModal::ClearSkipList(4),
        ConfirmModal::EnableReplaceMode,
        ConfirmModal::EnableDeleteCorrupt,
    ]
    .into_iter()
    .enumerate()
    {
        full.confirm_modal = Some(modal);
        shoot(&mut full, &format!("dialog-{i}"), 980.0, 500.0);
    }
    full.confirm_modal = None;
    full.log_modal = Some(LogModalState {
        title: "Protokoll".to_string(),
        subtitle: TITLES[0].to_string(),
        body: "ffmpeg: Netzlaufwerk nicht erreichbar\nZeile 2".to_string(),
        copied: false,
    });
    shoot(&mut full, "protokoll", 1360.0, 900.0);
    full.log_modal = None;
    full.changelog_open = true;
    shoot(&mut full, "neuigkeiten", 1360.0, 900.0);

    shoot(&mut app(0, false, true, AppLanguage::De), "uebersicht-leer", 1360.0, 1300.0);
    shoot(&mut app(4, true, true, AppLanguage::De), "uebersicht-vier", 1360.0, 1700.0);
}
