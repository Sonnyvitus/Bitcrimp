use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use directories::ProjectDirs;
use tokio::sync::mpsc;

use crate::db::Database;
use crate::error::AppError;
use crate::media::encoders;
use crate::media::ffprobe::{self, ProbeResult};
use crate::media::nas_lock::NasIoLock;
use crate::media::scanner::{self, ScanOptions, ScanProgress, ScanReport};
use crate::media::staging::{CleanupReport, StagingManager};
use crate::media::tools::{self, ToolDownloadResult, ToolsStatus};
use crate::models::{
    AppInfo, AppSettings, DashboardSummary, EncoderCapabilities, HardwareSnapshot, JobHistoryEntry,
    QueueJob, SchedulerSnapshot, SchedulerState, SkipListEntry, WatchCycleReport, WatchedFolder,
};
use crate::scheduler::SchedulerEngine;

/// Ermittelt den persistenten SQLite-Datenbankpfad (identisch zu früheren Releases).
pub fn resolve_db_path() -> PathBuf {
    if let Some(proj_dirs) = ProjectDirs::from("de", "Sonnyvitus", "Bitcrimp") {
        return proj_dirs.data_local_dir().join("bitcrimp.db");
    }
    PathBuf::from("data").join("bitcrimp.db")
}

async fn run_db<F, T>(db: &Arc<Database>, op: F) -> Result<T, AppError>
where
    F: FnOnce(&Database) -> Result<T, AppError> + Send + 'static,
    T: Send + 'static,
{
    let db = Arc::clone(db);
    tokio::task::spawn_blocking(move || op(&db))
        .await
        .map_err(|e| AppError::Internal(format!("Datenbank-Task fehlgeschlagen: {e}")))?
}

/// Zentraler Backend-Kern ohne WebView-/IPC-Umweg, direkt von der nativen Iced-GUI genutzt.
pub struct AppCore {
    pub db: Arc<Database>,
    pub nas_lock: Arc<NasIoLock>,
    pub staging: Arc<StagingManager>,
    pub scheduler: Arc<SchedulerEngine>,
}

impl AppCore {
    /// Initialisiert Datenbank, Crash-Log, Start-Bereinigung und Scheduler-Engine.
    pub fn initialize() -> Result<Arc<Self>, AppError> {
        let db_path = resolve_db_path();
        let crash_log_path = db_path.with_file_name("crash.log");
        let default_panic_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&crash_log_path)
            {
                use std::io::Write;
                let ts = chrono::Utc::now().to_rfc3339();
                let _ = writeln!(file, "[{ts}] PANIC: {info}");
            }
            default_panic_hook(info);
        }));

        let db = Arc::new(Database::open(&db_path)?);

        if let Ok(reconciled) = db.reconcile_resolved_failed_history()
            && reconciled > 0
        {
            tracing::info!(
                "Start-Bereinigung: {} erledigte Alt-Fehlereinträge aus dem Verlauf bereinigt",
                reconciled
            );
        }

        if let Ok(pruned) = db.prune_finished_queue_jobs()
            && pruned > 0
        {
            tracing::info!(
                "Start-Bereinigung: {} erledigte/übersprungene Einträge aus der Warteschlange entfernt",
                pruned
            );
        }

        if let Ok(reset_count) = db.reset_interrupted_jobs()
            && reset_count > 0
        {
            tracing::info!(
                "Start-Wiederherstellung: {} unterbrochene Jobs auf 'pending' zurückgesetzt",
                reset_count
            );
        }

        let staging = Arc::new(StagingManager::new());
        if let Ok(settings) = db.get_settings() {
            let report = staging.cleanup_orphaned_temp_dirs(
                &settings.ramdisk_path,
                &settings.ssd_fallback_path,
            );
            if report.removed_dirs > 0 {
                tracing::info!(
                    "Start-Bereinigung: {} verwaiste Temp-Ordner entfernt ({} Bytes freigegeben)",
                    report.removed_dirs,
                    report.freed_bytes
                );
            }
        }

        let nas_lock = Arc::new(NasIoLock::new());
        let scheduler = SchedulerEngine::new(
            Arc::clone(&db),
            Arc::clone(&nas_lock),
            Arc::clone(&staging),
        );

        Ok(Arc::new(Self {
            db,
            nas_lock,
            staging,
            scheduler,
        }))
    }

    /// Kern ohne Dateien und ohne Hintergrundarbeit, nur für Tests.
    #[cfg(test)]
    pub fn in_memory() -> Arc<Self> {
        let db = Arc::new(Database::open_in_memory().expect("In-Memory-DB"));
        let nas_lock = Arc::new(NasIoLock::new());
        let staging = Arc::new(StagingManager::new());
        let scheduler =
            SchedulerEngine::new(Arc::clone(&db), Arc::clone(&nas_lock), Arc::clone(&staging));
        Arc::new(Self { db, nas_lock, staging, scheduler })
    }

    pub async fn get_app_info(&self) -> Result<AppInfo, AppError> {
        run_db(&self.db, |db| {
            let settings = db.get_settings()?;
            Ok(AppInfo {
                name: "Bitcrimp".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                db_path: db.path().to_string_lossy().into_owned(),
                platform: std::env::consts::OS.to_string(),
                dry_run: settings.dry_run,
            })
        })
        .await
    }

    pub async fn get_settings(&self) -> Result<AppSettings, AppError> {
        run_db(&self.db, |db| db.get_settings()).await
    }

    pub async fn update_settings(&self, settings: AppSettings) -> Result<AppSettings, AppError> {
        let normalized = normalize_settings(settings);
        run_db(&self.db, move |db| {
            db.save_settings(&normalized)?;
            Ok(normalized)
        })
        .await
    }

    pub async fn get_dashboard_summary(&self) -> Result<DashboardSummary, AppError> {
        run_db(&self.db, |db| db.get_dashboard_summary()).await
    }

    pub async fn get_queue_jobs(&self) -> Result<Vec<QueueJob>, AppError> {
        run_db(&self.db, |db| db.list_queue_jobs()).await
    }

    pub async fn get_history(&self, limit: Option<u32>) -> Result<Vec<JobHistoryEntry>, AppError> {
        // Ohne Grenze wird der gesamte Verlauf geladen (Blättern in der Oberfläche).
        let effective_limit = limit.unwrap_or(u32::MAX);
        run_db(&self.db, move |db| db.list_history(effective_limit)).await
    }

    pub async fn get_skip_list(&self) -> Result<Vec<SkipListEntry>, AppError> {
        run_db(&self.db, |db| db.list_skip_entries()).await
    }

    pub async fn get_watched_folders(&self) -> Result<Vec<WatchedFolder>, AppError> {
        run_db(&self.db, |db| db.list_watched_folders()).await
    }

    pub async fn add_watched_folder(&self, path: String) -> Result<WatchedFolder, AppError> {
        run_db(&self.db, move |db| db.add_watched_folder(&path)).await
    }

    pub async fn remove_watched_folder(&self, id: String) -> Result<bool, AppError> {
        run_db(&self.db, move |db| db.remove_watched_folder(&id)).await
    }

    pub async fn set_watched_folder_enabled(
        &self,
        id: String,
        enabled: bool,
    ) -> Result<bool, AppError> {
        run_db(&self.db, move |db| {
            db.set_watched_folder_enabled(&id, enabled)
        })
        .await
    }

    /// Prüft einen bestimmten oder alle aktiven überwachten Ordner intelligent auf neue,
    /// noch nicht verarbeitete Videos und startet bei Bedarf den Scheduler.
    pub async fn scan_watched_folders(
        &self,
        only_folder_id: Option<String>,
        progress_tx: Option<mpsc::UnboundedSender<ScanProgress>>,
    ) -> Result<WatchCycleReport, AppError> {
        let settings = run_db(&self.db, |db| db.get_settings()).await?;
        let all_folders = run_db(&self.db, |db| db.list_watched_folders()).await?;

        let targets: Vec<WatchedFolder> = match only_folder_id {
            Some(ref id) => all_folders.into_iter().filter(|f| &f.id == id).collect(),
            None => all_folders.into_iter().filter(|f| f.enabled).collect(),
        };

        let mut cycle = WatchCycleReport::default();
        let options = ScanOptions {
            min_file_age_secs: Some(settings.watch_stability_secs),
        };

        for folder in targets {
            cycle.folders_checked += 1;
            let path = PathBuf::from(folder.path.trim());
            let tx_clone = progress_tx.clone();

            match scanner::scan_folder_with_options(
                &path,
                &self.db,
                &self.nas_lock,
                &settings,
                options,
                move |progress| {
                    if let Some(tx) = &tx_clone {
                        let _ = tx.send(progress);
                    }
                },
            )
            .await
            {
                Ok(report) => {
                    cycle.total_enqueued += report.enqueued_count;
                    cycle.total_skipped_processed += report.skipped_processed_count;
                    cycle.total_skipped_unstable += report.skipped_unstable_count;
                    let folder_id = folder.id.clone();
                    let enq = report.enqueued_count as i64;
                    let total = report.scanned_files as i64;
                    let _ = run_db(&self.db, move |db| {
                        db.update_watched_folder_scan_result(&folder_id, enq, total, None)
                    })
                    .await;
                }
                Err(err) => {
                    let msg = err.to_string();
                    cycle.folders_failed += 1;
                    cycle.errors.push(format!("{}: {msg}", folder.path));
                    let folder_id = folder.id.clone();
                    let msg_db = msg.clone();
                    let _ = run_db(&self.db, move |db| {
                        db.update_watched_folder_scan_result(&folder_id, 0, 0, Some(&msg_db))
                    })
                    .await;
                }
            }
        }

        if cycle.total_enqueued > 0
            && settings.watch_auto_start
            && self.scheduler.snapshot().state == SchedulerState::Idle
            && self.scheduler.start().is_ok()
        {
            cycle.auto_started = true;
        }

        Ok(cycle)
    }

    pub async fn check_tools(&self) -> Result<ToolsStatus, AppError> {
        let settings = run_db(&self.db, |db| db.get_settings()).await?;
        Ok(tools::check_tools(&settings).await)
    }

    pub async fn check_tools_online(&self) -> Result<ToolsStatus, AppError> {
        let settings = run_db(&self.db, |db| db.get_settings()).await?;
        Ok(tools::check_tools_with_online(&settings, true).await)
    }

    pub async fn detect_encoders(
        &self,
        force_refresh: bool,
    ) -> Result<EncoderCapabilities, AppError> {
        let settings = run_db(&self.db, |db| db.get_settings()).await?;
        let resolved_tools = tools::resolve_tools(&settings)?;
        Ok(
            encoders::detect_capabilities(&resolved_tools.ffmpeg, &settings, force_refresh).await,
        )
    }

    pub async fn download_tool(&self, tool_name: String) -> Result<ToolDownloadResult, AppError> {
        tools::download_official_tool(&tool_name).await
    }

    pub async fn scan_folder(
        &self,
        folder_path: String,
        progress_tx: Option<mpsc::UnboundedSender<ScanProgress>>,
    ) -> Result<ScanReport, AppError> {
        let settings = run_db(&self.db, |db| db.get_settings()).await?;
        let path = PathBuf::from(folder_path.trim());
        scanner::scan_folder_with_progress(
            &path,
            &self.db,
            &self.nas_lock,
            &settings,
            move |progress| {
                if let Some(tx) = &progress_tx {
                    let _ = tx.send(progress);
                }
            },
        )
        .await
    }

    pub async fn probe_video_file(&self, file_path: String) -> Result<ProbeResult, AppError> {
        let settings = run_db(&self.db, |db| db.get_settings()).await?;
        let ffprobe_bin = tools::resolve_binary(&settings.ffprobe_path, "ffprobe")
            .ok_or_else(|| AppError::InvalidConfig("ffprobe.exe wurde nicht gefunden".to_string()))?;
        let path = PathBuf::from(file_path.trim());
        let _guard = self.nas_lock.acquire().await;
        ffprobe::probe_file(&ffprobe_bin, &path).await
    }

    pub async fn remove_queue_job(&self, job_id: String) -> Result<bool, AppError> {
        run_db(&self.db, move |db| db.remove_queue_job(&job_id)).await
    }

    pub async fn remove_queue_jobs(&self, job_ids: Vec<String>) -> Result<usize, AppError> {
        run_db(&self.db, move |db| db.remove_queue_jobs(&job_ids)).await
    }

    pub async fn clear_queue(&self) -> Result<usize, AppError> {
        run_db(&self.db, |db| db.clear_queue()).await
    }

    pub async fn move_queue_job(&self, job_id: String, direction: String) -> Result<bool, AppError> {
        run_db(&self.db, move |db| db.move_queue_job(&job_id, &direction)).await
    }

    pub async fn move_queue_jobs_to_edge(
        &self,
        job_ids: Vec<String>,
        to_front: bool,
    ) -> Result<usize, AppError> {
        run_db(&self.db, move |db| {
            db.move_queue_jobs_to_edge(&job_ids, to_front)
        })
        .await
    }

    pub async fn set_queue_job_priority(
        &self,
        job_id: String,
        priority: i32,
    ) -> Result<bool, AppError> {
        run_db(&self.db, move |db| db.update_job_priority(&job_id, priority)).await
    }

    pub async fn skip_queue_job(&self, job_id: String) -> Result<bool, AppError> {
        run_db(&self.db, move |db| db.skip_queue_job(&job_id)).await
    }

    pub async fn retry_queue_job(&self, job_id: String) -> Result<bool, AppError> {
        run_db(&self.db, move |db| db.retry_queue_job(&job_id)).await
    }

    pub async fn retry_queue_jobs(&self, job_ids: Vec<String>) -> Result<usize, AppError> {
        run_db(&self.db, move |db| db.retry_queue_jobs(&job_ids)).await
    }

    pub async fn retry_failed_jobs(&self) -> Result<usize, AppError> {
        run_db(&self.db, |db| db.retry_failed_jobs()).await
    }

    pub async fn retry_history_entry(&self, history_id: String) -> Result<bool, AppError> {
        run_db(&self.db, move |db| db.retry_history_entry(&history_id)).await
    }

    pub async fn retry_failed_history_entries(&self) -> Result<usize, AppError> {
        run_db(&self.db, |db| db.retry_failed_history_entries()).await
    }

    pub async fn remove_skip_entry(&self, source_path: String) -> Result<bool, AppError> {
        run_db(&self.db, move |db| db.remove_skip_entry(&source_path)).await
    }

    pub async fn clear_skip_list(&self) -> Result<usize, AppError> {
        run_db(&self.db, |db| db.clear_skip_list()).await
    }

    pub async fn clear_history(&self) -> Result<usize, AppError> {
        run_db(&self.db, |db| db.clear_history()).await
    }

    pub async fn reset_stats(&self) -> Result<(), AppError> {
        run_db(&self.db, |db| db.reset_stats()).await
    }

    pub async fn cleanup_temp_files(&self) -> Result<CleanupReport, AppError> {
        let settings = run_db(&self.db, |db| db.get_settings()).await?;
        let staging = Arc::clone(&self.staging);
        tokio::task::spawn_blocking(move || {
            staging.cleanup_orphaned_temp_dirs(
                &settings.ramdisk_path,
                &settings.ssd_fallback_path,
            )
        })
        .await
        .map_err(|e| AppError::Internal(format!("Temp-Bereinigung fehlgeschlagen: {e}")))
    }

    pub fn start_scheduler(&self) -> Result<SchedulerSnapshot, AppError> {
        self.scheduler.start()
    }

    pub fn pause_scheduler(&self) -> SchedulerSnapshot {
        self.scheduler.pause()
    }

    pub fn stop_after_current(&self) -> SchedulerSnapshot {
        self.scheduler.stop_after_current()
    }

    pub async fn abort_and_cleanup(&self) -> CleanupReport {
        self.scheduler.graceful_shutdown().await
    }

    pub fn get_scheduler_snapshot(&self) -> SchedulerSnapshot {
        self.scheduler.snapshot()
    }

    pub fn get_hardware_snapshot(&self) -> HardwareSnapshot {
        self.scheduler.sample_hardware()
    }

    pub async fn reveal_in_explorer(&self, path: String) -> Result<(), AppError> {
        let clean = normalize_windows_explorer_path(&path)?;
        tokio::task::spawn_blocking(move || {
            let target = Path::new(&clean);

            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;

                if target.is_file() {
                    Command::new("explorer.exe")
                        .raw_arg(format!("/select,\"{clean}\""))
                        .spawn()?;
                    return Ok(());
                }
                if target.is_dir() {
                    Command::new("explorer.exe").arg(&clean).spawn()?;
                    return Ok(());
                }
                if let Some(parent) = target.parent().filter(|p| p.is_dir()) {
                    Command::new("explorer.exe").arg(parent).spawn()?;
                    return Ok(());
                }
            }

            #[cfg(not(target_os = "windows"))]
            {
                let open_target = if target.is_dir() {
                    Some(target)
                } else {
                    target.parent().filter(|p| p.is_dir())
                };
                if let Some(dir) = open_target {
                    let cmd = if cfg!(target_os = "macos") {
                        "open"
                    } else {
                        "xdg-open"
                    };
                    Command::new(cmd).arg(dir).spawn()?;
                    return Ok(());
                }
            }

            Err(AppError::NotFound(format!(
                "Zielordner oder Datei nicht erreichbar: {clean}"
            )))
        })
        .await
        .map_err(|e| AppError::Internal(format!("Explorer-Start fehlgeschlagen: {e}")))?
    }
}

/// Normalisiert Einstellungen, sodass Testmodus und Ersetzen-Modus konsistent bleiben.
pub fn normalize_settings(mut settings: AppSettings) -> AppSettings {
    if settings.dry_run {
        settings.replace_originals = false;
    } else if !settings.replace_originals {
        settings.dry_run = true;
    }

    settings.max_workers_4k = settings.max_workers_4k.clamp(1, 8);
    settings.max_workers_hd = settings.max_workers_hd.clamp(1, 12);
    settings.aq_strength = settings.aq_strength.clamp(1, 15);
    settings.vmaf_target = settings.vmaf_target.clamp(70.0, 99.9);
    settings.xpsnr_target = settings.xpsnr_target.clamp(25.0, 60.0);
    settings.min_savings_percent = settings.min_savings_percent.clamp(0.0, 90.0);
    settings.ramdisk_reserve_mb = settings.ramdisk_reserve_mb.clamp(256, 65536);
    settings.watch_interval_mins = settings.watch_interval_mins.clamp(1, 1440);
    settings.watch_stability_secs = settings.watch_stability_secs.clamp(0, 3600);

    settings
}

/// Bereinigt einen Datei- oder Ordnerpfad für den Windows Explorer (entfernt `\\?\`-Präfixe
/// und prüft auf ungültige Steuer- oder Anführungszeichen).
pub fn normalize_windows_explorer_path(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidConfig("Pfad darf nicht leer sein".to_string()));
    }
    if trimmed.chars().any(|c| matches!(c, '\0' | '\r' | '\n' | '"')) {
        return Err(AppError::InvalidConfig(
            "Pfad enthält ungültige Zeichen für den Windows Explorer".to_string(),
        ));
    }

    let normalized_slashes = trimmed.replace('/', "\\");
    let clean = if let Some(rest) = normalized_slashes.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = normalized_slashes.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        normalized_slashes
    };

    if clean.is_empty() {
        return Err(AppError::InvalidConfig("Pfad darf nicht leer sein".to_string()));
    }
    Ok(clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_paths_for_windows_explorer() {
        assert_eq!(
            normalize_windows_explorer_path(r"  Z:\Filme\Black Cravings\clip.av1.mkv  ").unwrap(),
            r"Z:\Filme\Black Cravings\clip.av1.mkv"
        );
        assert_eq!(
            normalize_windows_explorer_path(r"\\?\Z:\Filme\test.mkv").unwrap(),
            r"Z:\Filme\test.mkv"
        );
        assert_eq!(
            normalize_windows_explorer_path(r"\\?\UNC\NAS\Media\Film 4K\movie.mkv").unwrap(),
            r"\\NAS\Media\Film 4K\movie.mkv"
        );
        assert_eq!(
            normalize_windows_explorer_path("Z:/Filme/subdir/video.mkv").unwrap(),
            r"Z:\Filme\subdir\video.mkv"
        );
        assert!(normalize_windows_explorer_path("").is_err());
        assert!(normalize_windows_explorer_path("   ").is_err());
        assert!(normalize_windows_explorer_path("C:\\bad\"path.mkv").is_err());
        assert!(normalize_windows_explorer_path("C:\\bad\npath.mkv").is_err());
    }

    #[test]
    fn normalize_settings_enforces_dry_run_and_bounds() {
        let mut s = AppSettings::default();
        s.dry_run = false;
        s.replace_originals = false;
        s.max_workers_4k = 99;
        s.vmaf_target = 10.0;
        let norm = normalize_settings(s);
        assert!(norm.dry_run);
        assert!(!norm.replace_originals);
        assert_eq!(norm.max_workers_4k, 8);
        assert!((norm.vmaf_target - 70.0).abs() < 1e-6);
    }
}
