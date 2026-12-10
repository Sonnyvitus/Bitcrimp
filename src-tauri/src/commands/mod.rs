use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use tauri::{Emitter, State};

use crate::db::Database;
use crate::error::AppError;
use crate::media::encoders;
use crate::media::ffprobe::{self, ProbeResult};
use crate::media::nas_lock::NasIoLock;
use crate::media::scanner::{self, ScanReport};
use crate::media::staging::{CleanupReport, StagingManager};
use crate::media::tools::{self, ToolDownloadResult, ToolsStatus};
use crate::models::{
    AppInfo, AppSettings, DashboardSummary, EncoderCapabilities, HardwareSnapshot, JobHistoryEntry,
    QueueJob, SchedulerSnapshot, SkipListEntry,
};
use crate::scheduler::SchedulerEngine;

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

/// Geteilter Anwendungszustand für Tauri-Commands.
pub struct AppState {
    pub db: Arc<Database>,
    pub nas_lock: Arc<NasIoLock>,
    pub staging: Arc<StagingManager>,
    pub scheduler: Arc<SchedulerEngine>,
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

    settings
}

#[tauri::command]
pub async fn get_app_info(state: State<'_, AppState>) -> Result<AppInfo, AppError> {
    run_db(&state.db, |db| {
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

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, AppError> {
    run_db(&state.db, |db| db.get_settings()).await
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, AppError> {
    let normalized = normalize_settings(settings);
    run_db(&state.db, move |db| {
        db.save_settings(&normalized)?;
        Ok(normalized)
    })
    .await
}

#[tauri::command]
pub async fn get_dashboard_summary(state: State<'_, AppState>) -> Result<DashboardSummary, AppError> {
    run_db(&state.db, |db| db.get_dashboard_summary()).await
}

#[tauri::command]
pub async fn get_queue_jobs(state: State<'_, AppState>) -> Result<Vec<QueueJob>, AppError> {
    run_db(&state.db, |db| db.list_queue_jobs()).await
}

#[tauri::command]
pub async fn get_history(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> Result<Vec<JobHistoryEntry>, AppError> {
    let effective_limit = limit.unwrap_or(200);
    run_db(&state.db, move |db| db.list_history(effective_limit)).await
}

#[tauri::command]
pub async fn get_skip_list(state: State<'_, AppState>) -> Result<Vec<SkipListEntry>, AppError> {
    run_db(&state.db, |db| db.list_skip_entries()).await
}

#[tauri::command]
pub async fn check_tools(state: State<'_, AppState>) -> Result<ToolsStatus, AppError> {
    let settings = run_db(&state.db, |db| db.get_settings()).await?;
    Ok(tools::check_tools(&settings).await)
}

#[tauri::command]
pub async fn detect_encoders(
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<EncoderCapabilities, AppError> {
    let settings = run_db(&state.db, |db| db.get_settings()).await?;
    let resolved_tools = tools::resolve_tools(&settings)?;
    Ok(encoders::detect_capabilities(
        &resolved_tools.ffmpeg,
        &settings,
        force_refresh.unwrap_or(false),
    )
    .await)
}

#[tauri::command]
pub async fn download_tool(tool_name: String) -> Result<ToolDownloadResult, AppError> {
    tools::download_official_tool(&tool_name).await
}

#[tauri::command]
pub async fn scan_folder(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    folder_path: String,
) -> Result<ScanReport, AppError> {
    let settings = run_db(&state.db, |db| db.get_settings()).await?;
    let path = PathBuf::from(folder_path.trim());
    scanner::scan_folder_with_progress(
        &path,
        &state.db,
        &state.nas_lock,
        &settings,
        move |progress| {
            let _ = app.emit("bitcrimp://scan-progress", &progress);
        },
    )
    .await
}

#[tauri::command]
pub async fn probe_video_file(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<ProbeResult, AppError> {
    let settings = run_db(&state.db, |db| db.get_settings()).await?;
    let ffprobe_bin = tools::resolve_binary(&settings.ffprobe_path, "ffprobe")
        .ok_or_else(|| AppError::InvalidConfig("ffprobe.exe wurde nicht gefunden".to_string()))?;
    let path = PathBuf::from(file_path.trim());
    let _guard = state.nas_lock.acquire().await;
    ffprobe::probe_file(&ffprobe_bin, &path).await
}

#[tauri::command]
pub async fn remove_queue_job(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<bool, AppError> {
    run_db(&state.db, move |db| db.remove_queue_job(&job_id)).await
}

#[tauri::command]
pub async fn remove_queue_jobs(
    state: State<'_, AppState>,
    job_ids: Vec<String>,
) -> Result<usize, AppError> {
    run_db(&state.db, move |db| db.remove_queue_jobs(&job_ids)).await
}

#[tauri::command]
pub async fn clear_queue(state: State<'_, AppState>) -> Result<usize, AppError> {
    run_db(&state.db, |db| db.clear_queue()).await
}

#[tauri::command]
pub async fn move_queue_job(
    state: State<'_, AppState>,
    job_id: String,
    direction: String,
) -> Result<bool, AppError> {
    run_db(&state.db, move |db| db.move_queue_job(&job_id, &direction)).await
}

#[tauri::command]
pub async fn set_queue_job_priority(
    state: State<'_, AppState>,
    job_id: String,
    priority: i32,
) -> Result<bool, AppError> {
    run_db(&state.db, move |db| db.update_job_priority(&job_id, priority)).await
}

#[tauri::command]
pub async fn skip_queue_job(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<bool, AppError> {
    run_db(&state.db, move |db| db.skip_queue_job(&job_id)).await
}

#[tauri::command]
pub async fn retry_queue_job(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<bool, AppError> {
    run_db(&state.db, move |db| db.retry_queue_job(&job_id)).await
}

#[tauri::command]
pub async fn retry_queue_jobs(
    state: State<'_, AppState>,
    job_ids: Vec<String>,
) -> Result<usize, AppError> {
    run_db(&state.db, move |db| db.retry_queue_jobs(&job_ids)).await
}

#[tauri::command]
pub async fn retry_failed_jobs(state: State<'_, AppState>) -> Result<usize, AppError> {
    run_db(&state.db, |db| db.retry_failed_jobs()).await
}

#[tauri::command]
pub async fn retry_history_entry(
    state: State<'_, AppState>,
    history_id: String,
) -> Result<bool, AppError> {
    run_db(&state.db, move |db| db.retry_history_entry(&history_id)).await
}

#[tauri::command]
pub async fn retry_failed_history_entries(state: State<'_, AppState>) -> Result<usize, AppError> {
    run_db(&state.db, |db| db.retry_failed_history_entries()).await
}

#[tauri::command]
pub async fn remove_skip_entry(
    state: State<'_, AppState>,
    source_path: String,
) -> Result<bool, AppError> {
    run_db(&state.db, move |db| db.remove_skip_entry(&source_path)).await
}

#[tauri::command]
pub async fn clear_skip_list(state: State<'_, AppState>) -> Result<usize, AppError> {
    run_db(&state.db, |db| db.clear_skip_list()).await
}

#[tauri::command]
pub async fn clear_history(state: State<'_, AppState>) -> Result<usize, AppError> {
    run_db(&state.db, |db| db.clear_history()).await
}

#[tauri::command]
pub async fn cleanup_temp_files(state: State<'_, AppState>) -> Result<CleanupReport, AppError> {
    let settings = run_db(&state.db, |db| db.get_settings()).await?;
    tokio::task::spawn_blocking(move || {
        StagingManager::cleanup_orphaned_temp_dirs(
            &settings.ramdisk_path,
            &settings.ssd_fallback_path,
        )
    })
    .await
    .map_err(|e| AppError::Internal(format!("Temp-Bereinigung fehlgeschlagen: {e}")))
}

#[tauri::command]
pub async fn start_scheduler(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<SchedulerSnapshot, AppError> {
    state.scheduler.start(Some(app))
}

#[tauri::command]
pub fn pause_scheduler(state: State<'_, AppState>) -> Result<SchedulerSnapshot, AppError> {
    Ok(state.scheduler.pause())
}

#[tauri::command]
pub fn stop_after_current(state: State<'_, AppState>) -> Result<SchedulerSnapshot, AppError> {
    Ok(state.scheduler.stop_after_current())
}

#[tauri::command]
pub async fn abort_and_cleanup(state: State<'_, AppState>) -> Result<CleanupReport, AppError> {
    Ok(state.scheduler.graceful_shutdown().await)
}

#[tauri::command]
pub fn get_scheduler_snapshot(state: State<'_, AppState>) -> Result<SchedulerSnapshot, AppError> {
    Ok(state.scheduler.snapshot())
}

#[tauri::command]
pub fn get_hardware_snapshot(state: State<'_, AppState>) -> Result<HardwareSnapshot, AppError> {
    Ok(state.scheduler.sample_hardware())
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

#[tauri::command]
pub async fn reveal_in_explorer(path: String) -> Result<(), AppError> {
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
}
