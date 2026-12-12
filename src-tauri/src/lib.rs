pub mod commands;
pub mod db;
pub mod error;
pub mod media;
pub mod models;
pub mod scheduler;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use directories::ProjectDirs;
use tracing_subscriber::EnvFilter;

use crate::commands::AppState;
use crate::db::Database;
use crate::media::nas_lock::NasIoLock;
use crate::media::staging::StagingManager;
use crate::scheduler::SchedulerEngine;

fn resolve_db_path() -> PathBuf {
    if let Some(proj_dirs) = ProjectDirs::from("de", "Sonnyvitus", "Bitcrimp") {
        return proj_dirs.data_local_dir().join("bitcrimp.db");
    }
    PathBuf::from("data").join("bitcrimp.db")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();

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

    let db = Arc::new(
        Database::open(&db_path).expect("SQLite-Datenbank konnte nicht initialisiert werden"),
    );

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

    if let Ok(settings) = db.get_settings() {
        let report = StagingManager::cleanup_orphaned_temp_dirs(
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
    let staging = Arc::new(StagingManager::new());
    let scheduler = SchedulerEngine::new(
        Arc::clone(&db),
        Arc::clone(&nas_lock),
        Arc::clone(&staging),
    );
    let scheduler_for_setup = Arc::clone(&scheduler);
    let scheduler_for_exit = Arc::clone(&scheduler);

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState {
            db,
            nas_lock,
            staging,
            scheduler,
        })
        .setup(move |app| {
            scheduler_for_setup.set_app_handle(app.handle().clone());
            let ticker_scheduler = Arc::clone(&scheduler_for_setup);
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    ticker_scheduler.emit_current_snapshot();
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::get_settings,
            commands::update_settings,
            commands::get_dashboard_summary,
            commands::get_queue_jobs,
            commands::get_history,
            commands::get_skip_list,
            commands::check_tools,
            commands::detect_encoders,
            commands::download_tool,
            commands::scan_folder,
            commands::probe_video_file,
            commands::remove_queue_job,
            commands::remove_queue_jobs,
            commands::clear_queue,
            commands::move_queue_job,
            commands::set_queue_job_priority,
            commands::skip_queue_job,
            commands::retry_queue_job,
            commands::retry_queue_jobs,
            commands::retry_failed_jobs,
            commands::retry_history_entry,
            commands::retry_failed_history_entries,
            commands::remove_skip_entry,
            commands::clear_skip_list,
            commands::clear_history,
            commands::cleanup_temp_files,
            commands::start_scheduler,
            commands::pause_scheduler,
            commands::stop_after_current,
            commands::abort_and_cleanup,
            commands::get_scheduler_snapshot,
            commands::get_hardware_snapshot,
            commands::reveal_in_explorer,
        ])
        .build(tauri::generate_context!())
        .expect("Fehler beim Initialisieren von Bitcrimp");

    app.run(move |_app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            tauri::async_runtime::block_on(scheduler_for_exit.graceful_shutdown());
        }
    });
}
