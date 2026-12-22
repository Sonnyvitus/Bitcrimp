use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::error::AppError;
use crate::models::{
    AppSettings, DashboardSummary, HistoryStatus, JobHistoryEntry, QueueJob, QueueStatus,
    SkipListEntry, SkipReason, StagingLocation, WatchedFolder,
};

const SCHEMA_SQL: &str = include_str!("schema.sql");
const CURRENT_SCHEMA_VERSION: i64 = 2;

/// Normalisiert Dateipfade für einen robusten Abgleich (Groß-/Kleinschreibung, Slashes, `\\?\`-Präfix).
pub(crate) fn normalize_path_key(path: &str) -> String {
    let trimmed = path.trim().replace('/', "\\");
    let without_verbatim = if let Some(rest) = trimmed.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = trimmed.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        trimmed
    };

    let is_unc = without_verbatim.starts_with(r"\\");
    let body = if is_unc {
        &without_verbatim[2..]
    } else {
        without_verbatim.as_str()
    };

    let mut collapsed = String::with_capacity(without_verbatim.len());
    if is_unc {
        collapsed.push_str(r"\\");
    }
    let mut prev_slash = false;
    for ch in body.chars() {
        if ch == '\\' {
            if !prev_slash {
                collapsed.push('\\');
                prev_slash = true;
            }
        } else {
            collapsed.push(ch);
            prev_slash = false;
        }
    }

    collapsed.to_lowercase()
}

/// Index bereits verarbeiteter Dateien aus `job_history` für blitzschnellen O(1)-Scan-Abgleich.
/// Verhindert, dass bereits transkodierte Originale (z. B. im Testmodus), erzeugte Ausgabedateien
/// oder unveränderte fehlgeschlagene Dateien von der Ordner-Überwachung endlos neu eingereiht werden.
#[derive(Debug, Default)]
pub struct ProcessedHistoryIndex {
    /// Normalisierter `source_path` -> bekannte `old_size_bytes` aus `job_history`.
    pub source_sizes: HashMap<String, HashSet<i64>>,
    /// Normalisierter `output_path` -> bekannte `new_size_bytes` (`None` = Größe unbekannt).
    pub output_sizes: HashMap<String, Option<i64>>,
}

impl ProcessedHistoryIndex {
    /// Prüft, ob die Datei unter `path` mit `file_size` bereits verarbeitet wurde.
    /// Ändert sich die Dateigröße (z. B. neu heruntergeladene Version), gibt die Prüfung `false` zurück.
    pub fn is_already_processed(&self, path: &str, file_size: i64) -> bool {
        let key = normalize_path_key(path);
        if let Some(sizes) = self.source_sizes.get(&key)
            && sizes.contains(&file_size)
        {
            return true;
        }
        if let Some(expected_out_size) = self.output_sizes.get(&key) {
            return match expected_out_size {
                Some(sz) => *sz == file_size,
                None => true,
            };
        }
        false
    }
}

/// Bereinigt einen Ordnerpfad für die Speicherung (trimmt Leerzeichen und unnötige abschließende Slashes).
fn clean_folder_path(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.len() <= 3 && trimmed.ends_with(":\\") {
        return trimmed.to_string();
    }
    trimmed.trim_end_matches(['\\', '/']).to_string()
}

/// Thread-sichere SQLite-Verwaltung für Warteschlange, Verlauf, Merkliste und Einstellungen.
pub struct Database {
    conn: Mutex<Connection>,
    db_path: PathBuf,
    settings_cache: RwLock<Option<AppSettings>>,
}

impl Database {
    /// Öffnet eine persistente SQLite-Datenbank unter `path` und initialisiert das Schema.
    pub fn open(path: &Path) -> Result<Self, AppError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -65536;
             PRAGMA mmap_size = 268435456;
             PRAGMA busy_timeout = 5000;
             PRAGMA foreign_keys = ON;",
        )?;

        let db = Self {
            conn: Mutex::new(conn),
            db_path: path.to_path_buf(),
            settings_cache: RwLock::new(None),
        };
        db.initialize_schema()?;
        Ok(db)
    }

    /// Öffnet eine In-Memory-Datenbank für isolierte Unit-Tests.
    pub fn open_in_memory() -> Result<Self, AppError> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(
            "PRAGMA temp_store = MEMORY;
             PRAGMA foreign_keys = ON;",
        )?;

        let db = Self {
            conn: Mutex::new(conn),
            db_path: PathBuf::from(":memory:"),
            settings_cache: RwLock::new(None),
        };
        db.initialize_schema()?;
        Ok(db)
    }

    pub fn path(&self) -> &Path {
        &self.db_path
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>, AppError> {
        self.conn
            .lock()
            .map_err(|_| AppError::Internal("Datenbank-Lock ist beschädigt".to_string()))
    }

    fn initialize_schema(&self) -> Result<(), AppError> {
        let conn = self.lock()?;
        conn.execute_batch(SCHEMA_SQL)?;

        let existing_cols: HashSet<String> = {
            let mut stmt = conn.prepare("PRAGMA table_info(app_stats)")?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<HashSet<String>, _>>()?;
            rows
        };

        if !existing_cols.contains("total_dry_run_saved") {
            conn.execute(
                "ALTER TABLE app_stats ADD COLUMN total_dry_run_saved INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
        if !existing_cols.contains("total_old_bytes") {
            conn.execute(
                "ALTER TABLE app_stats ADD COLUMN total_old_bytes INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
        if !existing_cols.contains("stats_reset_at") {
            conn.execute("ALTER TABLE app_stats ADD COLUMN stats_reset_at TEXT", [])?;
        }

        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (1, ?1)",
            params![&now],
        )?;

        let default_json = serde_json::to_string(&AppSettings::default())?;
        conn.execute(
            "INSERT OR IGNORE INTO settings (id, json_data, updated_at) VALUES (1, ?1, ?2)",
            params![&default_json, &now],
        )?;

        conn.execute(
            "INSERT OR IGNORE INTO app_stats (id, updated_at) VALUES (1, ?1)",
            params![&now],
        )?;

        let has_v2: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = ?1)",
                params![CURRENT_SCHEMA_VERSION],
                |row| row.get(0),
            )?;

        if !has_v2 {
            let (hist_dry_run, hist_old_bytes): (i64, i64) = conn
                .query_row(
                    "SELECT
                        COALESCE(SUM(CASE WHEN status = 'dryRunSaved' THEN 1 ELSE 0 END), 0),
                        COALESCE(SUM(CASE WHEN status IN ('replaced', 'dryRunSaved') THEN MAX(0, old_size_bytes) ELSE 0 END), 0)
                     FROM job_history",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?
                .unwrap_or((0, 0));

            conn.execute(
                "UPDATE app_stats SET
                    total_dry_run_saved = CASE WHEN total_dry_run_saved = 0 THEN ?1 ELSE total_dry_run_saved END,
                    total_old_bytes = CASE WHEN total_old_bytes = 0 THEN ?2 ELSE total_old_bytes END,
                    updated_at = ?3
                 WHERE id = 1",
                params![hist_dry_run, hist_old_bytes, &now],
            )?;

            conn.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
                params![CURRENT_SCHEMA_VERSION, &now],
            )?;
        }

        Ok(())
    }

    pub fn get_settings(&self) -> Result<AppSettings, AppError> {
        if let Ok(guard) = self.settings_cache.read()
            && let Some(cached) = guard.as_ref()
        {
            return Ok(cached.clone());
        }

        let conn = self.lock()?;
        let json_opt: Option<String> = conn
            .query_row("SELECT json_data FROM settings WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()?;

        let settings = match json_opt {
            Some(json) => serde_json::from_str(&json)?,
            None => AppSettings::default(),
        };
        if let Ok(mut guard) = self.settings_cache.write() {
            *guard = Some(settings.clone());
        }
        Ok(settings)
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), AppError> {
        let conn = self.lock()?;
        let json = serde_json::to_string(settings)?;
        let now = Utc::now().to_rfc3339();

        conn.execute(
            "INSERT INTO settings (id, json_data, updated_at)
             VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET json_data = excluded.json_data, updated_at = excluded.updated_at",
            params![json, now],
        )?;
        if let Ok(mut guard) = self.settings_cache.write() {
            *guard = Some(settings.clone());
        }
        Ok(())
    }

    pub fn get_dashboard_summary(&self) -> Result<DashboardSummary, AppError> {
        let settings = self.get_settings()?;
        let conn = self.lock()?;

        let mut pending_count = 0_i64;
        let mut active_count = 0_i64;

        let mut stmt = conn.prepare("SELECT status, COUNT(*) FROM queue_jobs GROUP BY status")?;
        let rows = stmt.query_map([], |row| {
            let status: String = row.get(0)?;
            let count: i64 = row.get(1)?;
            Ok((status, count))
        })?;

        for row in rows {
            let (status, count) = row?;
            match QueueStatus::from_db(&status) {
                QueueStatus::Pending | QueueStatus::Paused => pending_count += count,
                QueueStatus::Analyzing
                | QueueStatus::Staging
                | QueueStatus::Encoding
                | QueueStatus::Verifying
                | QueueStatus::CopyingBack => active_count += count,
                QueueStatus::Failed | QueueStatus::Completed | QueueStatus::Skipped => {}
            }
        }

        let (completed_count, skipped_count, failed_count): (i64, i64, i64) = conn
            .query_row(
                "SELECT
                    COALESCE(SUM(CASE WHEN status IN ('replaced', 'dryRunSaved') THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN status = 'skipped' THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN status = 'failed' THEN 1 ELSE 0 END), 0)
                 FROM job_history",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?
            .unwrap_or((0, 0, 0));

        let (
            total_saved_bytes,
            total_old_bytes,
            total_encode_secs,
            lifetime_replaced_count,
            lifetime_dry_run_count,
            lifetime_skipped_count,
            lifetime_failed_count,
            stats_reset_at,
        ): (i64, i64, f64, i64, i64, i64, i64, Option<String>) = conn
            .query_row(
                "SELECT total_saved_bytes, total_old_bytes, total_encode_secs,
                        total_replaced, total_dry_run_saved, total_skipped, total_failed,
                        stats_reset_at
                 FROM app_stats WHERE id = 1",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                    ))
                },
            )
            .optional()?
            .unwrap_or((0, 0, 0.0, 0, 0, 0, 0, None));

        let pending_bytes: i64 = conn.query_row(
            "SELECT COALESCE(SUM(source_size_bytes), 0) FROM queue_jobs
             WHERE status IN ('pending', 'paused')",
            [],
            |row| row.get(0),
        )?;
        let mut stmt = conn.prepare(
            "SELECT file_name, source_size_bytes FROM queue_jobs
             WHERE status IN ('pending', 'paused')
             ORDER BY priority DESC, sort_order ASC, created_at ASC LIMIT 3",
        )?;
        let next_files = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(DashboardSummary {
            pending_count,
            active_count,
            completed_count,
            skipped_count,
            failed_count,
            total_saved_bytes,
            total_encode_secs,
            dry_run: settings.dry_run,
            total_old_bytes,
            lifetime_replaced_count,
            lifetime_dry_run_count,
            lifetime_skipped_count,
            lifetime_failed_count,
            stats_reset_at,
            pending_bytes,
            next_files,
        })
    }

    /// Zählt wartende/pausierte Jobs indexgestützt für schnelle 1s-Telemetrie.
    pub fn count_pending_jobs(&self) -> Result<i64, AppError> {
        let conn = self.lock()?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM queue_jobs WHERE status IN ('pending', 'paused')",
            [],
            |row| row.get(0),
        )?;
        Ok(count.max(0))
    }

    pub fn list_queue_jobs(&self) -> Result<Vec<QueueJob>, AppError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, source_path, file_name, folder_group, source_size_bytes,
                    priority, sort_order, status, width, height, codec, bitrate,
                    duration_secs, fps, interlaced, determined_cq, predicted_vmaf,
                    predicted_savings_pct, staging_location, progress_pct, current_fps,
                    eta_secs, error_message, created_at, updated_at
             FROM queue_jobs
             ORDER BY priority DESC, sort_order ASC, created_at ASC",
        )?;

        let rows = stmt.query_map([], row_to_queue_job)?;

        rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
    }

    /// Liest den Verlauf, neueste zuerst. `limit` begrenzt die Anzahl (`u32::MAX` = alles).
    pub fn list_history(&self, limit: u32) -> Result<Vec<JobHistoryEntry>, AppError> {
        let conn = self.lock()?;
        let capped = i64::from(limit.max(1));
        let mut stmt = conn.prepare(
            "SELECT id, source_path, output_path, file_name, old_size_bytes,
                    new_size_bytes, savings_bytes, savings_pct, determined_cq,
                    quality_metric, quality_score, encoder_profile, duration_secs,
                    status, error_log, finished_at
             FROM job_history
             ORDER BY finished_at DESC
             LIMIT ?1",
        )?;

        let rows = stmt.query_map(params![capped], |row| {
            let status_raw: String = row.get(13)?;
            Ok(JobHistoryEntry {
                id: row.get(0)?,
                source_path: row.get(1)?,
                output_path: row.get(2)?,
                file_name: row.get(3)?,
                old_size_bytes: row.get(4)?,
                new_size_bytes: row.get(5)?,
                savings_bytes: row.get(6)?,
                savings_pct: row.get(7)?,
                determined_cq: row.get(8)?,
                quality_metric: row.get(9)?,
                quality_score: row.get(10)?,
                encoder_profile: row.get(11)?,
                duration_secs: row.get(12)?,
                status: HistoryStatus::from_db(&status_raw),
                error_log: row.get(14)?,
                finished_at: row.get(15)?,
            })
        })?;

        rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
    }

    pub fn list_skip_entries(&self) -> Result<Vec<SkipListEntry>, AppError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT source_path, file_name, file_size_bytes, file_mtime,
                    reason, predicted_savings_pct, details, created_at
             FROM skip_list
             ORDER BY created_at DESC",
        )?;

        let rows = stmt.query_map([], |row| {
            let reason_raw: String = row.get(4)?;
            Ok(SkipListEntry {
                source_path: row.get(0)?,
                file_name: row.get(1)?,
                file_size_bytes: row.get(2)?,
                file_mtime: row.get(3)?,
                reason: SkipReason::from_db(&reason_raw),
                predicted_savings_pct: row.get(5)?,
                details: row.get(6)?,
                created_at: row.get(7)?,
            })
        })?;

        rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
    }

    /// Fügt einen neuen Job in die Warteschlange ein (gibt `false` zurück, wenn `source_path` bereits existiert).
    pub fn enqueue_job(&self, job: &QueueJob) -> Result<bool, AppError> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;

        let sort_order = if job.sort_order > 0 {
            job.sort_order
        } else {
            let max_order: i64 = tx.query_row(
                "SELECT COALESCE(MAX(sort_order), 0) FROM queue_jobs",
                [],
                |row| row.get(0),
            )?;
            max_order + 1
        };

        let inserted = tx.execute(
            "INSERT OR IGNORE INTO queue_jobs (
                id, source_path, file_name, folder_group, source_size_bytes,
                priority, sort_order, status, width, height, codec, bitrate,
                duration_secs, fps, interlaced, determined_cq, predicted_vmaf,
                predicted_savings_pct, staging_location, progress_pct, current_fps,
                eta_secs, error_message, created_at, updated_at
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5,
                ?6, ?7, ?8, ?9, ?10, ?11, ?12,
                ?13, ?14, ?15, ?16, ?17,
                ?18, ?19, ?20, ?21,
                ?22, ?23, ?24, ?25
             )",
            params![
                job.id,
                job.source_path,
                job.file_name,
                job.folder_group,
                job.source_size_bytes,
                job.priority,
                sort_order,
                job.status.as_str(),
                job.width,
                job.height,
                job.codec,
                job.bitrate,
                job.duration_secs,
                job.fps,
                job.interlaced.map(i64::from),
                job.determined_cq,
                job.predicted_vmaf,
                job.predicted_savings_pct,
                job.staging_location.map(StagingLocation::as_str),
                job.progress_pct,
                job.current_fps,
                job.eta_secs,
                job.error_message,
                job.created_at,
                job.updated_at,
            ],
        )?;

        tx.commit()?;
        Ok(inserted > 0)
    }

    /// Fügt viele Jobs in einer einzigen SQLite-Transaktion ein (`(eingereiht, bereits_vorhanden)`).
    pub fn enqueue_jobs_batch(&self, jobs: &[QueueJob]) -> Result<(usize, usize), AppError> {
        if jobs.is_empty() {
            return Ok((0, 0));
        }

        let mut conn = self.lock()?;
        let tx = conn.transaction()?;

        let mut next_sort_order: i64 = tx.query_row(
            "SELECT COALESCE(MAX(sort_order), 0) FROM queue_jobs",
            [],
            |row| row.get::<_, i64>(0),
        )? + 1;

        let mut enqueued = 0usize;
        let mut already_queued = 0usize;

        {
            let mut stmt = tx.prepare(
                "INSERT OR IGNORE INTO queue_jobs (
                    id, source_path, file_name, folder_group, source_size_bytes,
                    priority, sort_order, status, width, height, codec, bitrate,
                    duration_secs, fps, interlaced, determined_cq, predicted_vmaf,
                    predicted_savings_pct, staging_location, progress_pct, current_fps,
                    eta_secs, error_message, created_at, updated_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5,
                    ?6, ?7, ?8, ?9, ?10, ?11, ?12,
                    ?13, ?14, ?15, ?16, ?17,
                    ?18, ?19, ?20, ?21,
                    ?22, ?23, ?24, ?25
                 )",
            )?;

            for job in jobs {
                let effective_order = if job.sort_order > 0 {
                    job.sort_order
                } else {
                    next_sort_order
                };

                let inserted = stmt.execute(params![
                    job.id,
                    job.source_path,
                    job.file_name,
                    job.folder_group,
                    job.source_size_bytes,
                    job.priority,
                    effective_order,
                    job.status.as_str(),
                    job.width,
                    job.height,
                    job.codec,
                    job.bitrate,
                    job.duration_secs,
                    job.fps,
                    job.interlaced.map(i64::from),
                    job.determined_cq,
                    job.predicted_vmaf,
                    job.predicted_savings_pct,
                    job.staging_location.map(StagingLocation::as_str),
                    job.progress_pct,
                    job.current_fps,
                    job.eta_secs,
                    job.error_message,
                    job.created_at,
                    job.updated_at,
                ])?;

                if inserted > 0 {
                    enqueued += 1;
                    if job.sort_order <= 0 {
                        next_sort_order += 1;
                    } else if job.sort_order >= next_sort_order {
                        next_sort_order = job.sort_order + 1;
                    }
                } else {
                    already_queued += 1;
                }
            }
        }

        tx.commit()?;
        Ok((enqueued, already_queued))
    }

    pub fn update_job_probe(
        &self,
        job_id: &str,
        width: i32,
        height: i32,
        codec: &str,
        bitrate: Option<i64>,
        duration_secs: f64,
        fps: Option<f64>,
        interlaced: Option<bool>,
    ) -> Result<(), AppError> {
        let conn = self.lock()?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE queue_jobs
             SET width = ?2, height = ?3, codec = ?4, bitrate = ?5,
                 duration_secs = ?6, fps = ?7, interlaced = ?8, updated_at = ?9
             WHERE id = ?1",
            params![
                job_id,
                width,
                height,
                codec,
                bitrate,
                duration_secs,
                fps,
                interlaced.map(i64::from),
                now,
            ],
        )?;
        Ok(())
    }

    pub fn update_job_analysis(
        &self,
        job_id: &str,
        cq: f64,
        predicted_vmaf: Option<f64>,
        predicted_savings_pct: Option<f64>,
    ) -> Result<(), AppError> {
        let conn = self.lock()?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE queue_jobs
             SET determined_cq = ?2, predicted_vmaf = ?3,
                 predicted_savings_pct = ?4, updated_at = ?5
             WHERE id = ?1",
            params![job_id, cq, predicted_vmaf, predicted_savings_pct, now],
        )?;
        Ok(())
    }

    pub fn update_job_status(
        &self,
        job_id: &str,
        status: QueueStatus,
        progress_pct: f64,
        staging: Option<StagingLocation>,
        error: Option<&str>,
    ) -> Result<(), AppError> {
        let conn = self.lock()?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE queue_jobs
             SET status = ?2, progress_pct = ?3, staging_location = COALESCE(?4, staging_location),
                 error_message = ?5, updated_at = ?6
             WHERE id = ?1",
            params![
                job_id,
                status.as_str(),
                progress_pct,
                staging.map(StagingLocation::as_str),
                error,
                now,
            ],
        )?;
        Ok(())
    }

    pub fn remove_queue_job(&self, job_id: &str) -> Result<bool, AppError> {
        let conn = self.lock()?;
        let deleted = conn.execute(
            "DELETE FROM queue_jobs
             WHERE id = ?1
               AND status NOT IN ('analyzing', 'staging', 'encoding', 'verifying', 'copyingBack')",
            params![job_id],
        )?;
        Ok(deleted > 0)
    }

    /// Entfernt einen Job nach Worker-Abschluss unabhängig vom aktiven Zwischenstatus.
    /// Darf nur verwendet werden, nachdem das Ergebnis bereits in `job_history`/`skip_list` liegt.
    pub fn complete_and_remove_queue_job(&self, job_id: &str) -> Result<bool, AppError> {
        let conn = self.lock()?;
        let deleted = conn.execute("DELETE FROM queue_jobs WHERE id = ?1", params![job_id])?;
        Ok(deleted > 0)
    }

    /// Entfernt mehrere ausgewählte Jobs, schützt aber aktiv laufende Jobs.
    pub fn remove_queue_jobs(&self, job_ids: &[String]) -> Result<usize, AppError> {
        if job_ids.is_empty() {
            return Ok(0);
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let mut total_deleted = 0usize;
        {
            let mut stmt = tx.prepare(
                "DELETE FROM queue_jobs
                 WHERE id = ?1
                   AND status NOT IN ('analyzing', 'staging', 'encoding', 'verifying', 'copyingBack')",
            )?;
            for id in job_ids {
                total_deleted += stmt.execute(params![id])?;
            }
        }
        tx.commit()?;
        Ok(total_deleted)
    }

    /// Leert die gesamte Warteschlange bis auf aktiv laufende Jobs.
    pub fn clear_queue(&self) -> Result<usize, AppError> {
        let conn = self.lock()?;
        let deleted = conn.execute(
            "DELETE FROM queue_jobs
             WHERE status NOT IN ('analyzing', 'staging', 'encoding', 'verifying', 'copyingBack')",
            [],
        )?;
        Ok(deleted)
    }

    pub fn add_skip_entry(&self, entry: &SkipListEntry) -> Result<(), AppError> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO skip_list (
                source_path, file_name, file_size_bytes, file_mtime,
                reason, predicted_savings_pct, details, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(source_path) DO UPDATE SET
                file_name = excluded.file_name,
                file_size_bytes = excluded.file_size_bytes,
                file_mtime = excluded.file_mtime,
                reason = excluded.reason,
                predicted_savings_pct = excluded.predicted_savings_pct,
                details = excluded.details,
                created_at = excluded.created_at",
            params![
                entry.source_path,
                entry.file_name,
                entry.file_size_bytes,
                entry.file_mtime,
                entry.reason.as_str(),
                entry.predicted_savings_pct,
                entry.details,
                entry.created_at,
            ],
        )?;
        Ok(())
    }

    /// Fügt viele Merklisten-Einträge gebündelt in einer einzigen SQLite-Transaktion ein.
    pub fn add_skip_entries_batch(&self, entries: &[SkipListEntry]) -> Result<usize, AppError> {
        if entries.is_empty() {
            return Ok(0);
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let mut count = 0usize;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO skip_list (
                    source_path, file_name, file_size_bytes, file_mtime,
                    reason, predicted_savings_pct, details, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(source_path) DO UPDATE SET
                    file_name = excluded.file_name,
                    file_size_bytes = excluded.file_size_bytes,
                    file_mtime = excluded.file_mtime,
                    reason = excluded.reason,
                    predicted_savings_pct = excluded.predicted_savings_pct,
                    details = excluded.details,
                    created_at = excluded.created_at",
            )?;
            for entry in entries {
                count += stmt.execute(params![
                    entry.source_path,
                    entry.file_name,
                    entry.file_size_bytes,
                    entry.file_mtime,
                    entry.reason.as_str(),
                    entry.predicted_savings_pct,
                    entry.details,
                    entry.created_at,
                ])?;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    /// Lädt die gesamte Merkliste in einer SQL-Abfrage für schnellen O(1)-Scan-Abgleich (normalisierte Pfad-Keys).
    pub fn load_skip_list_index(&self) -> Result<HashMap<String, (i64, Option<i64>)>, AppError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT source_path, file_size_bytes, file_mtime FROM skip_list")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                (row.get::<_, i64>(1)?, row.get::<_, Option<i64>>(2)?),
            ))
        })?;
        let mut map = HashMap::new();
        for row in rows {
            let (path, meta) = row?;
            map.insert(normalize_path_key(&path), meta);
        }
        Ok(map)
    }

    /// Lädt bereits verarbeitete Quell- und Ausgabedateien aus `job_history` für den intelligenten Scan-Abgleich.
    pub fn load_processed_history_index(&self) -> Result<ProcessedHistoryIndex, AppError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT source_path, output_path, old_size_bytes, new_size_bytes, status
             FROM job_history
             WHERE status IN ('replaced', 'dryRunSaved', 'failed')",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?;

        let mut index = ProcessedHistoryIndex::default();
        for row in rows {
            let (source_path, output_path, old_size, new_size, status) = row?;
            index
                .source_sizes
                .entry(normalize_path_key(&source_path))
                .or_default()
                .insert(old_size);
            if matches!(status.as_str(), "replaced" | "dryRunSaved")
                && let Some(out) = output_path
                && !out.trim().is_empty()
            {
                index
                    .output_sizes
                    .insert(normalize_path_key(&out), new_size);
            }
        }
        Ok(index)
    }

    /// Prüft, ob eine Datei unverändert (gleiche Größe & Änderungszeit) auf der Merkliste steht.
    pub fn is_in_skip_list(
        &self,
        source_path: &str,
        file_size_bytes: i64,
        file_mtime: Option<i64>,
    ) -> Result<Option<SkipListEntry>, AppError> {
        let conn = self.lock()?;
        let row: Option<SkipListEntry> = conn
            .query_row(
                "SELECT source_path, file_name, file_size_bytes, file_mtime,
                        reason, predicted_savings_pct, details, created_at
                 FROM skip_list
                 WHERE source_path = ?1",
                params![source_path],
                |row| {
                    let reason_raw: String = row.get(4)?;
                    Ok(SkipListEntry {
                        source_path: row.get(0)?,
                        file_name: row.get(1)?,
                        file_size_bytes: row.get(2)?,
                        file_mtime: row.get(3)?,
                        reason: SkipReason::from_db(&reason_raw),
                        predicted_savings_pct: row.get(5)?,
                        details: row.get(6)?,
                        created_at: row.get(7)?,
                    })
                },
            )
            .optional()?;

        Ok(row.filter(|entry| {
            let same_size = entry.file_size_bytes == file_size_bytes;
            let same_mtime = match (entry.file_mtime, file_mtime) {
                (Some(a), Some(b)) => a == b,
                _ => true,
            };
            same_size && same_mtime
        }))
    }

    pub fn remove_skip_entry(&self, source_path: &str) -> Result<bool, AppError> {
        let conn = self.lock()?;
        let deleted = conn.execute(
            "DELETE FROM skip_list WHERE source_path = ?1",
            params![source_path],
        )?;
        Ok(deleted > 0)
    }

    pub fn clear_skip_list(&self) -> Result<usize, AppError> {
        let conn = self.lock()?;
        let deleted = conn.execute("DELETE FROM skip_list", [])?;
        Ok(deleted)
    }

    fn record_job_history_in_tx(
        tx: &rusqlite::Transaction<'_>,
        entry: &JobHistoryEntry,
    ) -> Result<(), AppError> {
        let target_key = normalize_path_key(&entry.source_path);
        let failed_ids: Vec<String> = {
            let mut stmt = tx.prepare(
                "SELECT id, source_path FROM job_history
                 WHERE status = 'failed'
                 ORDER BY finished_at DESC, id DESC",
            )?;
            let rows = stmt
                .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
                .collect::<Result<Vec<(String, String)>, _>>()?;
            rows.into_iter()
                .filter(|(_, src)| normalize_path_key(src) == target_key)
                .map(|(id, _)| id)
                .collect()
        };

        let replaced_inc = i64::from(entry.status == HistoryStatus::Replaced);
        let dry_run_inc = i64::from(entry.status == HistoryStatus::DryRunSaved);
        let skipped_inc = i64::from(entry.status == HistoryStatus::Skipped);
        let failed_inc = i64::from(entry.status == HistoryStatus::Failed);
        let saved_inc = entry.savings_bytes.max(0);
        let old_bytes_inc = if matches!(
            entry.status,
            HistoryStatus::Replaced | HistoryStatus::DryRunSaved
        ) {
            entry.old_size_bytes.max(0)
        } else {
            0
        };
        let now = Utc::now().to_rfc3339();

        let (processed_delta, failed_delta) = if let Some(latest_failed_id) = failed_ids.first() {
            tx.execute(
                "UPDATE job_history
                 SET source_path = ?16,
                     output_path = ?2,
                     file_name = ?3,
                     old_size_bytes = ?4,
                     new_size_bytes = ?5,
                     savings_bytes = ?6,
                     savings_pct = ?7,
                     determined_cq = ?8,
                     quality_metric = ?9,
                     quality_score = ?10,
                     encoder_profile = ?11,
                     duration_secs = ?12,
                     status = ?13,
                     error_log = ?14,
                     finished_at = ?15
                 WHERE id = ?1",
                params![
                    latest_failed_id,
                    entry.output_path,
                    entry.file_name,
                    entry.old_size_bytes,
                    entry.new_size_bytes,
                    entry.savings_bytes,
                    entry.savings_pct,
                    entry.determined_cq,
                    entry.quality_metric,
                    entry.quality_score,
                    entry.encoder_profile,
                    entry.duration_secs,
                    entry.status.as_str(),
                    entry.error_log,
                    entry.finished_at,
                    entry.source_path,
                ],
            )?;

            for extra_id in failed_ids.iter().skip(1) {
                tx.execute("DELETE FROM job_history WHERE id = ?1", params![extra_id])?;
            }

            let resolved_failed = failed_ids.len() as i64;
            (1 - resolved_failed, failed_inc - resolved_failed)
        } else {
            tx.execute(
                "INSERT OR REPLACE INTO job_history (
                    id, source_path, output_path, file_name, old_size_bytes,
                    new_size_bytes, savings_bytes, savings_pct, determined_cq,
                    quality_metric, quality_score, encoder_profile, duration_secs,
                    status, error_log, finished_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5,
                    ?6, ?7, ?8, ?9,
                    ?10, ?11, ?12, ?13,
                    ?14, ?15, ?16
                 )",
                params![
                    entry.id,
                    entry.source_path,
                    entry.output_path,
                    entry.file_name,
                    entry.old_size_bytes,
                    entry.new_size_bytes,
                    entry.savings_bytes,
                    entry.savings_pct,
                    entry.determined_cq,
                    entry.quality_metric,
                    entry.quality_score,
                    entry.encoder_profile,
                    entry.duration_secs,
                    entry.status.as_str(),
                    entry.error_log,
                    entry.finished_at,
                ],
            )?;

            (1, failed_inc)
        };

        tx.execute(
            "UPDATE app_stats SET
                total_processed = MAX(0, total_processed + ?1),
                total_replaced = total_replaced + ?2,
                total_dry_run_saved = total_dry_run_saved + ?3,
                total_skipped = total_skipped + ?4,
                total_failed = MAX(0, total_failed + ?5),
                total_saved_bytes = total_saved_bytes + ?6,
                total_old_bytes = total_old_bytes + ?7,
                total_encode_secs = total_encode_secs + ?8,
                updated_at = ?9
             WHERE id = 1",
            params![
                processed_delta,
                replaced_inc,
                dry_run_inc,
                skipped_inc,
                failed_delta,
                saved_inc,
                old_bytes_inc,
                entry.duration_secs.max(0.0),
                now,
            ],
        )?;

        Ok(())
    }

    /// Speichert einen Verlaufseintrag und aktualisiert `app_stats` atomar in einer Transaktion.
    /// Existiert für denselben Quellpfad bereits ein `failed`-Eintrag, wird dieser aktualisiert.
    pub fn record_job_history(&self, entry: &JobHistoryEntry) -> Result<(), AppError> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        Self::record_job_history_in_tx(&tx, entry)?;
        tx.commit()?;
        Ok(())
    }

    /// Setzt unterbrochene Jobs (nach Absturz oder Abbruch) sauber auf `pending` zurück.
    pub fn reset_interrupted_jobs(&self) -> Result<usize, AppError> {
        let conn = self.lock()?;
        let now = Utc::now().to_rfc3339();
        let affected = conn.execute(
            "UPDATE queue_jobs
             SET status = 'pending', progress_pct = 0.0, current_fps = NULL,
                 eta_secs = NULL, staging_location = NULL, updated_at = ?1
             WHERE status IN ('analyzing', 'staging', 'encoding', 'verifying', 'copyingBack')",
            params![now],
        )?;
        Ok(affected)
    }

    /// Setzt alle fehlgeschlagenen Jobs auf `pending` zurück.
    pub fn retry_failed_jobs(&self) -> Result<usize, AppError> {
        let conn = self.lock()?;
        let now = Utc::now().to_rfc3339();
        let updated = conn.execute(
            "UPDATE queue_jobs
             SET status = 'pending', progress_pct = 0.0, error_message = NULL,
                 current_fps = NULL, eta_secs = NULL, updated_at = ?1
             WHERE status = 'failed'",
            params![now],
        )?;
        Ok(updated)
    }

    /// Liefert den nächsten ausstehenden Job, der nicht in `exclude_ids` liegt.
    pub fn get_next_pending_job(&self, exclude_ids: &[String]) -> Result<Option<QueueJob>, AppError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, source_path, file_name, folder_group, source_size_bytes,
                    priority, sort_order, status, width, height, codec, bitrate,
                    duration_secs, fps, interlaced, determined_cq, predicted_vmaf,
                    predicted_savings_pct, staging_location, progress_pct, current_fps,
                    eta_secs, error_message, created_at, updated_at
             FROM queue_jobs
             WHERE status = 'pending'
             ORDER BY priority DESC, sort_order ASC, created_at ASC",
        )?;

        let mut rows = stmt.query_map([], row_to_queue_job)?;
        while let Some(res) = rows.next() {
            let job = res?;
            if !exclude_ids.iter().any(|id| id == &job.id) {
                return Ok(Some(job));
            }
        }
        Ok(None)
    }

    pub fn update_job_priority(&self, job_id: &str, priority: i32) -> Result<bool, AppError> {
        let conn = self.lock()?;
        let now = Utc::now().to_rfc3339();
        let updated = conn.execute(
            "UPDATE queue_jobs SET priority = ?2, updated_at = ?3 WHERE id = ?1",
            params![job_id, priority, now],
        )?;
        Ok(updated > 0)
    }

    /// Verschiebt einen `pending`-Job innerhalb seiner Prioritätsgruppe nach oben (`up`) oder unten (`down`).
    pub fn move_queue_job(&self, job_id: &str, direction: &str) -> Result<bool, AppError> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;

        let mut stmt = tx.prepare(
            "SELECT id, sort_order
             FROM queue_jobs
             WHERE status = 'pending'
             ORDER BY priority DESC, sort_order ASC, created_at ASC",
        )?;
        let items: Vec<(String, i64)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);

        let Some(pos) = items.iter().position(|(id, _)| id == job_id) else {
            return Ok(false);
        };

        let swap_idx = match direction {
            "up" if pos > 0 => pos - 1,
            "down" if pos + 1 < items.len() => pos + 1,
            _ => return Ok(false),
        };

        let (id_a, order_a) = (&items[pos].0, items[pos].1);
        let (id_b, order_b) = (&items[swap_idx].0, items[swap_idx].1);
        let (new_a, new_b) = if order_a == order_b {
            if pos < swap_idx {
                (order_a + 1, order_b)
            } else {
                (order_a.saturating_sub(1), order_b + 1)
            }
        } else {
            (order_b, order_a)
        };

        let now = Utc::now().to_rfc3339();
        tx.execute(
            "UPDATE queue_jobs SET sort_order = ?2, updated_at = ?3 WHERE id = ?1",
            params![id_a, new_a, now],
        )?;
        tx.execute(
            "UPDATE queue_jobs SET sort_order = ?2, updated_at = ?3 WHERE id = ?1",
            params![id_b, new_b, now],
        )?;

        tx.commit()?;
        Ok(true)
    }

    /// Verschiebt mehrere ausgewählte `pending`/`paused`-Jobs gemeinsam ganz an den Anfang
    /// (`to_front = true`) oder ganz ans Ende (`to_front = false`) der Warteschlange.
    pub fn move_queue_jobs_to_edge(
        &self,
        job_ids: &[String],
        to_front: bool,
    ) -> Result<usize, AppError> {
        if job_ids.is_empty() {
            return Ok(0);
        }
        let target_ids: HashSet<&str> = job_ids.iter().map(String::as_str).collect();
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;

        let items: Vec<(String, i32)> = {
            let mut stmt = tx.prepare(
                "SELECT id, priority
                 FROM queue_jobs
                 WHERE status IN ('pending', 'paused')
                 ORDER BY priority DESC, sort_order ASC, created_at ASC",
            )?;
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };

        let mut selected: Vec<(String, i32)> = Vec::new();
        let mut unselected: Vec<(String, i32)> = Vec::new();
        for item in items {
            if target_ids.contains(item.0.as_str()) {
                selected.push(item);
            } else {
                unselected.push(item);
            }
        }

        if selected.is_empty() || unselected.is_empty() {
            return Ok(0);
        }

        let moved_count = selected.len();
        let now = Utc::now().to_rfc3339();
        let mut ordered: Vec<(String, i32)> = Vec::with_capacity(moved_count + unselected.len());

        if to_front {
            let max_unselected_prio = unselected.iter().map(|(_, p)| *p).max().unwrap_or(0);
            for (id, prio) in selected {
                ordered.push((id, prio.max(max_unselected_prio)));
            }
            ordered.extend(unselected);
        } else {
            let min_unselected_prio = unselected.iter().map(|(_, p)| *p).min().unwrap_or(0);
            ordered.extend(unselected);
            for (id, prio) in selected {
                ordered.push((id, prio.min(min_unselected_prio)));
            }
        }

        {
            let mut stmt = tx.prepare(
                "UPDATE queue_jobs SET priority = ?2, sort_order = ?3, updated_at = ?4 WHERE id = ?1",
            )?;
            for (idx, (id, prio)) in ordered.into_iter().enumerate() {
                let order = (idx + 1) as i64;
                stmt.execute(params![id, prio, order, &now])?;
            }
        }

        tx.commit()?;
        Ok(moved_count)
    }

    /// Entfernt abgeschlossene, übersprungene und fehlgeschlagene sowie verwaiste Geister-Jobs aus
    /// `queue_jobs`. Noch nicht im Verlauf gesicherte Alt-Fehler werden vorher in `job_history` übernommen.
    pub fn prune_finished_queue_jobs(&self) -> Result<usize, AppError> {
        let settings = self.get_settings().unwrap_or_default();
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;

        let unrecorded_failed: Vec<(String, String, i64, Option<f64>, Option<String>, String)> = {
            let mut stmt = tx.prepare(
                "SELECT q.source_path, q.file_name, q.source_size_bytes,
                        q.determined_cq, q.error_message, q.updated_at
                 FROM queue_jobs q
                 WHERE q.status = 'failed'
                   AND NOT EXISTS (
                       SELECT 1 FROM job_history h
                       WHERE h.source_path = q.source_path
                         AND h.status = 'failed'
                   )",
            )?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };

        for (source_path, file_name, old_size_bytes, determined_cq, error_log, finished_at) in
            unrecorded_failed
        {
            Self::record_job_history_in_tx(
                &tx,
                &JobHistoryEntry {
                    id: Uuid::new_v4().to_string(),
                    source_path,
                    output_path: None,
                    file_name,
                    old_size_bytes,
                    new_size_bytes: None,
                    savings_bytes: 0,
                    savings_pct: None,
                    determined_cq,
                    quality_metric: Some(settings.quality_metric.as_str().to_string()),
                    quality_score: None,
                    encoder_profile: Some(settings.encoder_profile.as_str().to_string()),
                    duration_secs: 0.0,
                    status: HistoryStatus::Failed,
                    error_log,
                    finished_at,
                },
            )?;
        }

        let deleted = tx.execute(
            "DELETE FROM queue_jobs
             WHERE status IN ('completed', 'skipped', 'failed')
                OR (
                    status IN ('analyzing', 'staging', 'encoding', 'verifying', 'copyingBack')
                    AND (
                        EXISTS (
                            SELECT 1 FROM skip_list s
                            WHERE s.source_path = queue_jobs.source_path
                        )
                        OR EXISTS (
                            SELECT 1 FROM job_history h
                            WHERE h.source_path = queue_jobs.source_path
                              AND h.status IN ('replaced', 'dryRunSaved', 'skipped', 'failed')
                              AND h.finished_at >= queue_jobs.created_at
                        )
                    )
                )",
            [],
        )?;

        tx.commit()?;
        Ok(deleted)
    }

    /// Markiert einen Job manuell als übersprungen, trägt ihn in Verlauf & Merkliste ein und
    /// entfernt ihn aus der verbleibenden Warteschlange.
    pub fn skip_queue_job(&self, job_id: &str) -> Result<bool, AppError> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let row: Option<(String, String, i64)> = tx
            .query_row(
                "SELECT source_path, file_name, source_size_bytes FROM queue_jobs WHERE id = ?1",
                params![job_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;

        let Some((source_path, file_name, size)) = row else {
            return Ok(false);
        };

        let now = Utc::now().to_rfc3339();
        let history_id = Uuid::new_v4().to_string();
        tx.execute("DELETE FROM queue_jobs WHERE id = ?1", params![job_id])?;
        tx.execute(
            "INSERT INTO skip_list (source_path, file_name, file_size_bytes, file_mtime, reason, predicted_savings_pct, details, created_at)
             VALUES (?1, ?2, ?3, NULL, 'manualSkip', NULL, 'Manuell übersprungen', ?4)
             ON CONFLICT(source_path) DO UPDATE SET reason = 'manualSkip', created_at = excluded.created_at",
            params![source_path, file_name, size, now],
        )?;
        Self::record_job_history_in_tx(
            &tx,
            &JobHistoryEntry {
                id: history_id,
                source_path,
                output_path: None,
                file_name,
                old_size_bytes: size,
                new_size_bytes: None,
                savings_bytes: 0,
                savings_pct: None,
                determined_cq: None,
                quality_metric: None,
                quality_score: None,
                encoder_profile: None,
                duration_secs: 0.0,
                status: HistoryStatus::Skipped,
                error_log: Some("Manuell in der Warteschlange übersprungen".to_string()),
                finished_at: now,
            },
        )?;

        tx.commit()?;
        Ok(true)
    }

    /// Setzt einen fehlgeschlagenen oder übersprungenen Job erneut auf `pending`.
    pub fn retry_queue_job(&self, job_id: &str) -> Result<bool, AppError> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let source_path: Option<String> = tx
            .query_row(
                "SELECT source_path FROM queue_jobs WHERE id = ?1",
                params![job_id],
                |r| r.get(0),
            )
            .optional()?;

        let Some(src) = source_path else {
            return Ok(false);
        };

        let now = Utc::now().to_rfc3339();
        tx.execute(
            "UPDATE queue_jobs
             SET status = 'pending', progress_pct = 0.0, error_message = NULL,
                 current_fps = NULL, eta_secs = NULL, updated_at = ?2
             WHERE id = ?1",
            params![job_id, now],
        )?;
        tx.execute("DELETE FROM skip_list WHERE source_path = ?1", params![src])?;
        tx.commit()?;
        Ok(true)
    }

    /// Setzt mehrere ausgewählte fehlgeschlagene/übersprungene Jobs zurück auf `pending`.
    pub fn retry_queue_jobs(&self, job_ids: &[String]) -> Result<usize, AppError> {
        if job_ids.is_empty() {
            return Ok(0);
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let now = Utc::now().to_rfc3339();
        let mut reset_count = 0usize;

        for job_id in job_ids {
            let row: Option<(String, String)> = tx
                .query_row(
                    "SELECT source_path, status FROM queue_jobs WHERE id = ?1",
                    params![job_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;

            if let Some((src, status)) = row
                && (status == "failed" || status == "skipped")
            {
                let updated = tx.execute(
                    "UPDATE queue_jobs
                     SET status = 'pending', progress_pct = 0.0, error_message = NULL,
                         current_fps = NULL, eta_secs = NULL, updated_at = ?2
                     WHERE id = ?1",
                    params![job_id, now],
                )?;
                tx.execute("DELETE FROM skip_list WHERE source_path = ?1", params![src])?;
                reset_count += updated;
            }
        }

        tx.commit()?;
        Ok(reset_count)
    }

    fn enqueue_or_reactivate_source_in_tx(
        tx: &rusqlite::Transaction<'_>,
        source_path: &str,
        file_name: &str,
        size_bytes: i64,
        now: &str,
    ) -> Result<bool, AppError> {
        tx.execute("DELETE FROM skip_list WHERE source_path = ?1", params![source_path])?;

        let existing: Option<(String, String)> = tx
            .query_row(
                "SELECT id, status FROM queue_jobs WHERE source_path = ?1",
                params![source_path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;

        if let Some((job_id, status)) = existing {
            if matches!(status.as_str(), "failed" | "skipped" | "completed" | "paused") {
                tx.execute(
                    "UPDATE queue_jobs
                     SET status = 'pending', progress_pct = 0.0, error_message = NULL,
                         current_fps = NULL, eta_secs = NULL, staging_location = NULL,
                         updated_at = ?2
                     WHERE id = ?1",
                    params![job_id, now],
                )?;
                return Ok(true);
            }
            return Ok(false);
        }

        let folder_group = Path::new(source_path)
            .parent()
            .and_then(|p| p.to_str())
            .unwrap_or("")
            .to_string();
        let max_order: i64 = tx.query_row(
            "SELECT COALESCE(MAX(sort_order), 0) FROM queue_jobs",
            [],
            |row| row.get(0),
        )?;
        let job_id = Uuid::new_v4().to_string();
        let inserted = tx.execute(
            "INSERT INTO queue_jobs (
                id, source_path, file_name, folder_group, source_size_bytes,
                priority, sort_order, status, progress_pct, created_at, updated_at
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5,
                0, ?6, 'pending', 0.0, ?7, ?7
             )",
            params![
                job_id,
                source_path,
                file_name,
                folder_group,
                size_bytes.max(0),
                max_order + 1,
                now,
            ],
        )?;
        Ok(inserted > 0)
    }

    /// Reiht einen fehlgeschlagenen Verlaufseintrag wieder in die Warteschlange ein (oder reaktiviert ihn).
    pub fn retry_history_entry(&self, history_id: &str) -> Result<bool, AppError> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;

        let row: Option<(String, String, i64)> = tx
            .query_row(
                "SELECT source_path, file_name, old_size_bytes
                 FROM job_history
                 WHERE id = ?1 AND status = 'failed'",
                params![history_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;

        let Some((source_path, file_name, old_size_bytes)) = row else {
            return Ok(false);
        };

        let effective_size = std::fs::metadata(&source_path)
            .map(|m| m.len() as i64)
            .unwrap_or(old_size_bytes);
        let now = Utc::now().to_rfc3339();
        let queued = Self::enqueue_or_reactivate_source_in_tx(
            &tx,
            &source_path,
            &file_name,
            effective_size,
            &now,
        )?;
        tx.commit()?;
        Ok(queued)
    }

    /// Reiht alle im neuesten Verlauf fehlgeschlagenen Dateien erneut in die Warteschlange ein.
    pub fn retry_failed_history_entries(&self) -> Result<usize, AppError> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;

        let all_rows: Vec<(String, String, i64, String)> = {
            let mut stmt = tx.prepare(
                "SELECT source_path, file_name, old_size_bytes, status
                 FROM job_history
                 ORDER BY finished_at DESC, id DESC",
            )?;
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };

        let mut seen_paths = HashSet::new();
        let mut entries: Vec<(String, String, i64)> = Vec::new();
        for (source_path, file_name, old_size_bytes, status) in all_rows {
            let key = normalize_path_key(&source_path);
            if seen_paths.insert(key) && status == "failed" {
                entries.push((source_path, file_name, old_size_bytes));
            }
        }

        let now = Utc::now().to_rfc3339();
        let mut count = 0usize;
        for (source_path, file_name, old_size_bytes) in entries {
            let effective_size = std::fs::metadata(&source_path)
                .map(|m| m.len() as i64)
                .unwrap_or(old_size_bytes);
            if Self::enqueue_or_reactivate_source_in_tx(
                &tx,
                &source_path,
                &file_name,
                effective_size,
                &now,
            )? {
                count += 1;
            }
        }

        tx.commit()?;
        Ok(count)
    }

    /// Bereinigt veraltete `failed`-Einträge im Verlauf, wenn für denselben normalisierten
    /// Quellpfad bereits ein späterer erfolgreicher Eintrag (`replaced`/`dryRunSaved`) vorliegt.
    pub fn reconcile_resolved_failed_history(&self) -> Result<usize, AppError> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;

        let rows: Vec<(String, String, String, String)> = {
            let mut stmt = tx.prepare(
                "SELECT id, source_path, status, finished_at
                 FROM job_history",
            )?;
            let mapped = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            mapped
        };

        let mut latest_success_by_key: HashMap<String, String> = HashMap::new();
        for (_, source_path, status, finished_at) in &rows {
            if matches!(status.as_str(), "replaced" | "dryRunSaved") {
                let key = normalize_path_key(source_path);
                match latest_success_by_key.get_mut(&key) {
                    Some(existing) if *existing < *finished_at => {
                        *existing = finished_at.clone();
                    }
                    None => {
                        latest_success_by_key.insert(key, finished_at.clone());
                    }
                    _ => {}
                }
            }
        }

        let stale_failed_ids: Vec<String> = rows
            .into_iter()
            .filter_map(|(id, source_path, status, finished_at)| {
                if status != "failed" {
                    return None;
                }
                let key = normalize_path_key(&source_path);
                latest_success_by_key
                    .get(&key)
                    .filter(|succ_ts| *succ_ts >= &finished_at)
                    .map(|_| id)
            })
            .collect();

        if stale_failed_ids.is_empty() {
            return Ok(0);
        }

        {
            let mut del_stmt = tx.prepare("DELETE FROM job_history WHERE id = ?1")?;
            for id in &stale_failed_ids {
                del_stmt.execute(params![id])?;
            }
        }

        let removed = stale_failed_ids.len() as i64;
        let now = Utc::now().to_rfc3339();
        tx.execute(
            "UPDATE app_stats SET
                total_processed = MAX(0, total_processed - ?1),
                total_failed = MAX(0, total_failed - ?1),
                updated_at = ?2
             WHERE id = 1",
            params![removed, now],
        )?;

        tx.commit()?;
        Ok(stale_failed_ids.len())
    }

    /// Leert ausschließlich die Verlaufstabelle (`job_history`).
    /// Die kumulierten Lebenszeit-Statistiken in `app_stats` bleiben bewusst erhalten.
    pub fn clear_history(&self) -> Result<usize, AppError> {
        let conn = self.lock()?;
        let deleted = conn.execute("DELETE FROM job_history", [])?;
        Ok(deleted)
    }

    /// Setzt ausschließlich die kumulierten Lebenszeit-Statistiken (`app_stats`) zurück.
    /// Der Verlauf (`job_history`) bleibt davon unberührt.
    pub fn reset_stats(&self) -> Result<(), AppError> {
        let conn = self.lock()?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE app_stats SET
                total_processed = 0,
                total_replaced = 0,
                total_dry_run_saved = 0,
                total_skipped = 0,
                total_failed = 0,
                total_saved_bytes = 0,
                total_old_bytes = 0,
                total_encode_secs = 0.0,
                stats_reset_at = ?1,
                updated_at = ?1
             WHERE id = 1",
            params![now],
        )?;
        Ok(())
    }

    /// Listet alle dauerhaft eingetragenen überwachten Ordner (älteste zuerst).
    pub fn list_watched_folders(&self) -> Result<Vec<WatchedFolder>, AppError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, path, enabled, last_scanned_at, last_new_count,
                    last_total_files, last_error, created_at
             FROM watched_folders
             ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(WatchedFolder {
                id: row.get(0)?,
                path: row.get(1)?,
                enabled: row.get::<_, i64>(2)? != 0,
                last_scanned_at: row.get(3)?,
                last_new_count: row.get(4)?,
                last_total_files: row.get(5)?,
                last_error: row.get(6)?,
                created_at: row.get(7)?,
            })
        })?;

        let mut folders = Vec::new();
        for row in rows {
            folders.push(row?);
        }
        Ok(folders)
    }

    /// Fügt einen überwachten Ordner hinzu (dedupliziert anhand des normalisierten Pfads).
    pub fn add_watched_folder(&self, raw_path: &str) -> Result<WatchedFolder, AppError> {
        let cleaned = clean_folder_path(raw_path);
        if cleaned.is_empty() {
            return Err(AppError::InvalidConfig(
                "Bitte einen gültigen Ordnerpfad angeben".to_string(),
            ));
        }

        let target_key = normalize_path_key(&cleaned);
        let existing = self.list_watched_folders()?;
        if let Some(found) = existing
            .into_iter()
            .find(|f| normalize_path_key(&f.path) == target_key)
        {
            return Ok(found);
        }

        let folder = WatchedFolder {
            id: Uuid::new_v4().to_string(),
            path: cleaned,
            enabled: true,
            last_scanned_at: None,
            last_new_count: 0,
            last_total_files: 0,
            last_error: None,
            created_at: Utc::now().to_rfc3339(),
        };

        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO watched_folders (
                id, path, enabled, last_scanned_at, last_new_count,
                last_total_files, last_error, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                folder.id,
                folder.path,
                i64::from(folder.enabled),
                folder.last_scanned_at,
                folder.last_new_count,
                folder.last_total_files,
                folder.last_error,
                folder.created_at,
            ],
        )?;
        Ok(folder)
    }

    /// Entfernt einen überwachten Ordner anhand seiner ID.
    pub fn remove_watched_folder(&self, id: &str) -> Result<bool, AppError> {
        let conn = self.lock()?;
        let affected = conn.execute("DELETE FROM watched_folders WHERE id = ?1", params![id])?;
        Ok(affected > 0)
    }

    /// Aktiviert oder pausiert die Überwachung für einen einzelnen Ordner.
    pub fn set_watched_folder_enabled(&self, id: &str, enabled: bool) -> Result<bool, AppError> {
        let conn = self.lock()?;
        let affected = conn.execute(
            "UPDATE watched_folders SET enabled = ?1 WHERE id = ?2",
            params![i64::from(enabled), id],
        )?;
        Ok(affected > 0)
    }

    /// Speichert das Ergebnis des letzten Prüflaufs für einen überwachten Ordner.
    pub fn update_watched_folder_scan_result(
        &self,
        id: &str,
        new_count: i64,
        total_files: i64,
        last_error: Option<&str>,
    ) -> Result<(), AppError> {
        let conn = self.lock()?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE watched_folders
             SET last_scanned_at = ?1,
                 last_new_count = ?2,
                 last_total_files = ?3,
                 last_error = ?4
             WHERE id = ?5",
            params![now, new_count, total_files, last_error, id],
        )?;
        Ok(())
    }
}

fn row_to_queue_job(row: &rusqlite::Row<'_>) -> rusqlite::Result<QueueJob> {
    let status_raw: String = row.get(7)?;
    let interlaced_raw: Option<i64> = row.get(14)?;
    let staging_raw: Option<String> = row.get(18)?;

    Ok(QueueJob {
        id: row.get(0)?,
        source_path: row.get(1)?,
        file_name: row.get(2)?,
        folder_group: row.get(3)?,
        source_size_bytes: row.get(4)?,
        priority: row.get(5)?,
        sort_order: row.get(6)?,
        status: QueueStatus::from_db(&status_raw),
        width: row.get(8)?,
        height: row.get(9)?,
        codec: row.get(10)?,
        bitrate: row.get(11)?,
        duration_secs: row.get(12)?,
        fps: row.get(13)?,
        interlaced: interlaced_raw.map(|v| v != 0),
        determined_cq: row.get(15)?,
        predicted_vmaf: row.get(16)?,
        predicted_savings_pct: row.get(17)?,
        staging_location: staging_raw.as_deref().and_then(StagingLocation::from_db),
        progress_pct: row.get(19)?,
        current_fps: row.get(20)?,
        eta_secs: row.get(21)?,
        error_message: row.get(22)?,
        created_at: row.get(23)?,
        updated_at: row.get(24)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{EncoderProfile, QualityMetric};

    #[test]
    fn init_schema_and_default_settings() {
        let db = Database::open_in_memory().expect("In-Memory-DB sollte starten");
        let settings = db.get_settings().expect("Standard-Einstellungen lesbar");

        assert!(settings.dry_run, "Testmodus muss ab Werk aktiv sein");
        assert!(!settings.replace_originals);
        assert_eq!(settings.max_workers_4k, 2);
        assert_eq!(settings.max_workers_hd, 4);
        assert!((settings.vmaf_target - 95.0).abs() < f64::EPSILON);
        assert_eq!(settings.aq_strength, 8);
        assert_eq!(settings.encoder_profile, EncoderProfile::Uhq);
        assert_eq!(settings.quality_metric, QualityMetric::Vmaf);
    }

    #[test]
    fn settings_roundtrip() {
        let db = Database::open_in_memory().expect("In-Memory-DB sollte starten");
        let mut updated = db.get_settings().expect("Settings lesen");
        updated.dry_run = false;
        updated.replace_originals = true;
        updated.vmaf_target = 96.0;
        updated.min_savings_percent = 15.0;
        updated.encoder_profile = EncoderProfile::Hq;
        updated.max_workers_hd = 3;

        db.save_settings(&updated).expect("Settings speichern");
        let reloaded = db.get_settings().expect("Settings erneut lesen");
        assert_eq!(reloaded, updated);
    }

    #[test]
    fn dashboard_summary_empty() {
        let db = Database::open_in_memory().expect("In-Memory-DB sollte starten");
        let summary = db
            .get_dashboard_summary()
            .expect("Dashboard-Zusammenfassung lesbar");

        assert_eq!(summary.pending_count, 0);
        assert_eq!(summary.active_count, 0);
        assert_eq!(summary.completed_count, 0);
        assert_eq!(summary.skipped_count, 0);
        assert_eq!(summary.failed_count, 0);
        assert_eq!(summary.total_saved_bytes, 0);
        assert!(summary.dry_run);
        assert!(db.list_queue_jobs().expect("Queue lesbar").is_empty());
        assert!(db.list_history(100).expect("History lesbar").is_empty());
        assert!(db.list_skip_entries().expect("Skip-Liste lesbar").is_empty());
    }

    #[test]
    fn enqueue_and_deduplicate_job() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        let now = Utc::now().to_rfc3339();
        let job = QueueJob {
            id: "job-1".to_string(),
            source_path: r"\\NAS\Filme\Test.mkv".to_string(),
            file_name: "Test.mkv".to_string(),
            folder_group: r"\\NAS\Filme".to_string(),
            source_size_bytes: 2_000_000_000,
            priority: 0,
            sort_order: 0,
            status: QueueStatus::Pending,
            width: Some(1920),
            height: Some(1080),
            codec: Some("h264".to_string()),
            bitrate: Some(8_000_000),
            duration_secs: Some(3600.0),
            fps: Some(24.0),
            interlaced: Some(false),
            determined_cq: None,
            predicted_vmaf: None,
            predicted_savings_pct: None,
            staging_location: None,
            progress_pct: 0.0,
            current_fps: None,
            eta_secs: None,
            error_message: None,
            created_at: now.clone(),
            updated_at: now,
        };

        assert!(db.enqueue_job(&job).expect("Erstes Einfügen"));
        let mut dup = job.clone();
        dup.id = "job-2".to_string();
        assert!(!db.enqueue_job(&dup).expect("Duplikat wird ignoriert"));

        let list = db.list_queue_jobs().expect("Liste");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].sort_order, 1);
    }

    #[test]
    fn skip_list_cache_invalidation_on_size_change() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        let path = r"\\NAS\Filme\Kurz.mkv";
        db.add_skip_entry(&SkipListEntry {
            source_path: path.to_string(),
            file_name: "Kurz.mkv".to_string(),
            file_size_bytes: 500_000,
            file_mtime: Some(1_700_000_000),
            reason: SkipReason::LowSavings,
            predicted_savings_pct: Some(5.0),
            details: None,
            created_at: Utc::now().to_rfc3339(),
        })
        .expect("Skip-Eintrag speichern");

        assert!(
            db.is_in_skip_list(path, 500_000, Some(1_700_000_000))
                .expect("Query")
                .is_some()
        );
        assert!(
            db.is_in_skip_list(path, 600_000, Some(1_700_000_000))
                .expect("Query nach Größenänderung")
                .is_none()
        );
    }

    #[test]
    fn record_job_history_updates_app_stats() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        db.record_job_history(&JobHistoryEntry {
            id: "hist-1".to_string(),
            source_path: r"\\NAS\Filme\A.mp4".to_string(),
            output_path: Some(r"\\NAS\Filme\A.mkv".to_string()),
            file_name: "A.mp4".to_string(),
            old_size_bytes: 1_000_000,
            new_size_bytes: Some(400_000),
            savings_bytes: 600_000,
            savings_pct: Some(60.0),
            determined_cq: Some(28.0),
            quality_metric: Some("vmaf".to_string()),
            quality_score: Some(95.8),
            encoder_profile: Some("uhq".to_string()),
            duration_secs: 42.5,
            status: HistoryStatus::Replaced,
            error_log: None,
            finished_at: Utc::now().to_rfc3339(),
        })
        .expect("History speichern");

        let summary = db.get_dashboard_summary().expect("Summary");
        assert_eq!(summary.total_saved_bytes, 600_000);
        assert!((summary.total_encode_secs - 42.5).abs() < 0.001);
        let read_cq = || db.list_history(10).expect("History lesen")[0].determined_cq;
        assert_eq!(read_cq(), Some(28.0));
        // Alte Datenbanken: Die Spalte ist als INTEGER angelegt. SQLite nimmt trotzdem beides.
        db.lock().unwrap().execute("UPDATE job_history SET determined_cq = 28.25", []).unwrap();
        assert_eq!(read_cq(), Some(28.25));
        db.lock().unwrap().execute("UPDATE job_history SET determined_cq = 31", []).unwrap();
        assert_eq!(read_cq(), Some(31.0));
        assert_eq!(db.list_history(10).expect("History lesen").len(), 1);
    }

    fn make_test_job(id: &str, path: &str, status: QueueStatus) -> QueueJob {
        let now = Utc::now().to_rfc3339();
        QueueJob {
            id: id.to_string(),
            source_path: path.to_string(),
            file_name: path.rsplit('\\').next().unwrap_or(path).to_string(),
            folder_group: r"\\NAS\Filme".to_string(),
            source_size_bytes: 1_000_000,
            priority: 0,
            sort_order: 0,
            status,
            width: Some(1920),
            height: Some(1080),
            codec: Some("h264".to_string()),
            bitrate: None,
            duration_secs: Some(120.0),
            fps: Some(24.0),
            interlaced: Some(false),
            determined_cq: None,
            predicted_vmaf: None,
            predicted_savings_pct: None,
            staging_location: None,
            progress_pct: 50.0,
            current_fps: Some(110.0),
            eta_secs: Some(30),
            error_message: None,
            created_at: now.clone(),
            updated_at: now,
        }
    }

    #[test]
    fn reset_interrupted_jobs_restores_pending() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        db.enqueue_job(&make_test_job(
            "j1",
            r"\\NAS\Filme\1.mkv",
            QueueStatus::Encoding,
        ))
        .unwrap();
        db.enqueue_job(&make_test_job(
            "j2",
            r"\\NAS\Filme\2.mkv",
            QueueStatus::Completed,
        ))
        .unwrap();

        let reset = db.reset_interrupted_jobs().expect("Reset");
        assert_eq!(reset, 1);

        let next = db
            .get_next_pending_job(&[])
            .expect("Next pending")
            .expect("j1 muss wieder pending sein");
        assert_eq!(next.id, "j1");
        assert!((next.progress_pct - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn move_and_prioritize_queue_jobs() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        db.enqueue_job(&make_test_job("j1", r"\\NAS\Filme\a.mkv", QueueStatus::Pending))
            .unwrap();
        db.enqueue_job(&make_test_job("j2", r"\\NAS\Filme\b.mkv", QueueStatus::Pending))
            .unwrap();

        assert!(db.move_queue_job("j2", "up").unwrap());
        let first = db.get_next_pending_job(&[]).unwrap().unwrap();
        assert_eq!(first.id, "j2");

        assert!(db.update_job_priority("j1", 10).unwrap());
        let prioritized = db.get_next_pending_job(&[]).unwrap().unwrap();
        assert_eq!(prioritized.id, "j1");
    }

    #[test]
    fn skip_and_retry_queue_job() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        db.enqueue_job(&make_test_job("j1", r"\\NAS\Filme\x.mkv", QueueStatus::Pending))
            .unwrap();

        assert!(db.skip_queue_job("j1").unwrap());
        assert!(db.get_next_pending_job(&[]).unwrap().is_none());
        assert!(db.list_queue_jobs().unwrap().is_empty());
        assert_eq!(db.list_skip_entries().unwrap().len(), 1);
        assert_eq!(db.list_history(10).unwrap().len(), 1);

        db.enqueue_job(&make_test_job("j2", r"\\NAS\Filme\fail.mkv", QueueStatus::Failed))
            .unwrap();
        assert!(db.retry_queue_job("j2").unwrap());
        assert_eq!(db.get_next_pending_job(&[]).unwrap().unwrap().id, "j2");
    }

    #[test]
    fn complete_and_remove_queue_job_deletes_active_status_while_remove_protects_it() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        db.enqueue_job(&make_test_job("j1", r"\\NAS\Filme\a.mkv", QueueStatus::Analyzing))
            .unwrap();
        db.enqueue_job(&make_test_job("j2", r"\\NAS\Filme\b.mkv", QueueStatus::CopyingBack))
            .unwrap();

        // Manuelles Entfernen über die UI schützt aktive Jobs weiterhin:
        assert!(!db.remove_queue_job("j1").unwrap());
        assert!(!db.remove_queue_job("j2").unwrap());
        assert_eq!(db.list_queue_jobs().unwrap().len(), 2);

        // Worker-Abschluss löscht sie zuverlässig aus queue_jobs:
        assert!(db.complete_and_remove_queue_job("j1").unwrap());
        assert!(db.complete_and_remove_queue_job("j2").unwrap());
        assert!(db.list_queue_jobs().unwrap().is_empty());
    }

    #[test]
    fn prune_finished_and_dashboard_counts_from_history() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        db.enqueue_job(&make_test_job("j1", r"\\NAS\Filme\p.mkv", QueueStatus::Pending))
            .unwrap();
        db.enqueue_job(&make_test_job("j2", r"\\NAS\Filme\f.mkv", QueueStatus::Failed))
            .unwrap();
        db.enqueue_job(&make_test_job("j3", r"\\NAS\Filme\c.mkv", QueueStatus::Completed))
            .unwrap();
        db.enqueue_job(&make_test_job("j4", r"\\NAS\Filme\s.mkv", QueueStatus::Skipped))
            .unwrap();
        // Simulierter Alt-Geistereintrag: noch auf `analyzing`, obwohl Ergebnis bereits verbucht ist
        db.enqueue_job(&make_test_job("j5", r"\\NAS\Filme\ghost.mkv", QueueStatus::Analyzing))
            .unwrap();

        db.record_job_history(&JobHistoryEntry {
            id: "h-ok".to_string(),
            source_path: r"\\NAS\Filme\c.mkv".to_string(),
            output_path: Some(r"\\NAS\Filme\c.av1.mkv".to_string()),
            file_name: "c.mkv".to_string(),
            old_size_bytes: 2_000_000,
            new_size_bytes: Some(900_000),
            savings_bytes: 1_100_000,
            savings_pct: Some(55.0),
            determined_cq: Some(30.0),
            quality_metric: Some("vmaf".to_string()),
            quality_score: Some(95.6),
            encoder_profile: Some("uhq".to_string()),
            duration_secs: 15.0,
            status: HistoryStatus::Replaced,
            error_log: None,
            finished_at: Utc::now().to_rfc3339(),
        })
        .unwrap();
        db.record_job_history(&JobHistoryEntry {
            id: "h-skip".to_string(),
            source_path: r"\\NAS\Filme\s.mkv".to_string(),
            output_path: None,
            file_name: "s.mkv".to_string(),
            old_size_bytes: 500_000,
            new_size_bytes: None,
            savings_bytes: 0,
            savings_pct: Some(-4.0),
            determined_cq: None,
            quality_metric: Some("vmaf".to_string()),
            quality_score: None,
            encoder_profile: Some("uhq".to_string()),
            duration_secs: 4.0,
            status: HistoryStatus::Skipped,
            error_log: Some("Übersprungen".to_string()),
            finished_at: Utc::now().to_rfc3339(),
        })
        .unwrap();
        db.add_skip_entry(&SkipListEntry {
            source_path: r"\\NAS\Filme\ghost.mkv".to_string(),
            file_name: "ghost.mkv".to_string(),
            file_size_bytes: 1_000_000,
            file_mtime: None,
            reason: SkipReason::LowSavings,
            predicted_savings_pct: Some(-5.0),
            details: Some("Übersprungen".to_string()),
            created_at: Utc::now().to_rfc3339(),
        })
        .unwrap();

        assert_eq!(db.prune_finished_queue_jobs().expect("Prune"), 4);
        let remaining = db.list_queue_jobs().expect("Remaining");
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, "j1");

        let history = db.list_history(10).expect("History");
        assert!(
            history
                .iter()
                .any(|h| h.source_path == r"\\NAS\Filme\f.mkv" && h.status == HistoryStatus::Failed)
        );

        let summary = db.get_dashboard_summary().expect("Summary");
        assert_eq!(summary.pending_count, 1);
        assert_eq!(summary.failed_count, 1);
        assert_eq!(summary.completed_count, 1);
        assert_eq!(summary.skipped_count, 1);
    }

    #[test]
    fn remove_selected_and_clear_queue_protects_active_jobs() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        db.enqueue_job(&make_test_job("j1", r"\\NAS\Filme\1.mkv", QueueStatus::Pending))
            .unwrap();
        db.enqueue_job(&make_test_job("j2", r"\\NAS\Filme\2.mkv", QueueStatus::Failed))
            .unwrap();
        db.enqueue_job(&make_test_job("j3", r"\\NAS\Filme\3.mkv", QueueStatus::Encoding))
            .unwrap();

        let removed = db
            .remove_queue_jobs(&["j1".to_string(), "j3".to_string()])
            .expect("Bulk-Delete");
        assert_eq!(removed, 1);

        let cleared = db.clear_queue().expect("Clear-Queue");
        assert_eq!(cleared, 1);

        let remaining = db.list_queue_jobs().expect("Liste");
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, "j3");

        db.enqueue_job(&make_test_job("j4", r"\\NAS\Filme\4.mkv", QueueStatus::Failed))
            .unwrap();
        assert_eq!(db.retry_failed_jobs().unwrap(), 1);
        assert_eq!(
            db.get_next_pending_job(&[]).unwrap().unwrap().id,
            "j4"
        );
    }

    #[test]
    fn retry_selected_jobs_and_clear_history() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        db.enqueue_job(&make_test_job("j1", r"\\NAS\Filme\1.mkv", QueueStatus::Failed))
            .unwrap();
        db.enqueue_job(&make_test_job("j2", r"\\NAS\Filme\2.mkv", QueueStatus::Skipped))
            .unwrap();
        db.enqueue_job(&make_test_job("j3", r"\\NAS\Filme\3.mkv", QueueStatus::Encoding))
            .unwrap();

        let retried = db
            .retry_queue_jobs(&["j1".to_string(), "j2".to_string(), "j3".to_string()])
            .expect("Bulk-Retry");
        assert_eq!(retried, 2);

        db.record_job_history(&JobHistoryEntry {
            id: "h1".to_string(),
            source_path: r"\\NAS\Filme\1.mkv".to_string(),
            output_path: Some(r"\\NAS\Filme\1.av1.mkv".to_string()),
            file_name: "1.mkv".to_string(),
            old_size_bytes: 2_000_000,
            new_size_bytes: Some(800_000),
            savings_bytes: 1_200_000,
            savings_pct: Some(60.0),
            determined_cq: Some(30.0),
            quality_metric: Some("vmaf".to_string()),
            quality_score: Some(95.6),
            encoder_profile: Some("uhq".to_string()),
            duration_secs: 20.0,
            status: HistoryStatus::DryRunSaved,
            error_log: None,
            finished_at: Utc::now().to_rfc3339(),
        })
        .unwrap();

        assert_eq!(db.clear_history().expect("Clear-History"), 1);
        assert!(db.list_history(50).unwrap().is_empty());

        // Verlauf leeren lässt die Langzeitstatistik unberührt
        let summary_after_clear = db.get_dashboard_summary().unwrap();
        assert_eq!(summary_after_clear.total_saved_bytes, 1_200_000);
        assert_eq!(summary_after_clear.total_old_bytes, 2_000_000);
        assert_eq!(summary_after_clear.lifetime_dry_run_count, 1);
        assert!(summary_after_clear.stats_reset_at.is_none());

        // Statistik zurücksetzen lässt den Verlauf unberührt
        db.record_job_history(&JobHistoryEntry {
            id: "h2".to_string(),
            source_path: r"\\NAS\Filme\2.mkv".to_string(),
            output_path: Some(r"\\NAS\Filme\2.av1.mkv".to_string()),
            file_name: "2.mkv".to_string(),
            old_size_bytes: 3_000_000,
            new_size_bytes: Some(1_000_000),
            savings_bytes: 2_000_000,
            savings_pct: Some(66.7),
            determined_cq: Some(29.0),
            quality_metric: Some("vmaf".to_string()),
            quality_score: Some(96.0),
            encoder_profile: Some("uhq".to_string()),
            duration_secs: 30.0,
            status: HistoryStatus::Replaced,
            error_log: None,
            finished_at: Utc::now().to_rfc3339(),
        })
        .unwrap();

        db.reset_stats().expect("Reset-Stats");
        assert_eq!(db.list_history(50).unwrap().len(), 1);
        let summary_after_reset = db.get_dashboard_summary().unwrap();
        assert_eq!(summary_after_reset.total_saved_bytes, 0);
        assert_eq!(summary_after_reset.total_old_bytes, 0);
        assert_eq!(summary_after_reset.lifetime_replaced_count, 0);
        assert_eq!(summary_after_reset.lifetime_dry_run_count, 0);
        assert!(summary_after_reset.stats_reset_at.is_some());
    }

    #[test]
    fn list_history_loads_more_than_old_cap() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        for i in 0..2105 {
            db.record_job_history(&JobHistoryEntry {
                id: format!("h{i}"),
                source_path: format!(r"\\NAS\Filme\{i}.mkv"),
                output_path: None,
                file_name: format!("{i}.mkv"),
                old_size_bytes: 1_000,
                new_size_bytes: None,
                savings_bytes: 0,
                savings_pct: None,
                determined_cq: None,
                quality_metric: None,
                quality_score: None,
                encoder_profile: None,
                duration_secs: 0.0,
                status: HistoryStatus::Skipped,
                error_log: None,
                finished_at: format!("2026-12-20T10:{:02}:{:02}+00:00", i / 60 % 60, i % 60),
            })
            .unwrap();
        }
        assert_eq!(db.list_history(u32::MAX).unwrap().len(), 2105);
        assert_eq!(db.list_history(10).unwrap().len(), 10);
    }

    #[test]
    fn enqueue_jobs_batch_deduplicates_and_orders() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        let jobs = vec![
            make_test_job("b1", r"\\NAS\Filme\a.mkv", QueueStatus::Pending),
            make_test_job("b2", r"\\NAS\Filme\b.mkv", QueueStatus::Pending),
            make_test_job("b3", r"\\NAS\Filme\a.mkv", QueueStatus::Pending), // Duplikat
            make_test_job("b4", r"\\NAS\Filme\c.mkv", QueueStatus::Pending),
        ];

        let (enqueued, already) = db.enqueue_jobs_batch(&jobs).expect("Batch-Insert");
        assert_eq!(enqueued, 3);
        assert_eq!(already, 1);

        let listed = db.list_queue_jobs().expect("Liste");
        assert_eq!(listed.len(), 3);
        assert_eq!(listed[0].sort_order, 1);
        assert_eq!(listed[1].sort_order, 2);
        assert_eq!(listed[2].sort_order, 3);
    }

    #[test]
    fn skip_list_index_and_batch_insert() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        let now = Utc::now().to_rfc3339();
        let entries = vec![
            SkipListEntry {
                source_path: r"\\NAS\Filme\a.mkv".to_string(),
                file_name: "a.mkv".to_string(),
                file_size_bytes: 1234,
                file_mtime: Some(500),
                reason: SkipReason::NameCollision,
                predicted_savings_pct: None,
                details: None,
                created_at: now.clone(),
            },
            SkipListEntry {
                source_path: r"\\NAS\Filme\b.mkv".to_string(),
                file_name: "b.mkv".to_string(),
                file_size_bytes: 5678,
                file_mtime: None,
                reason: SkipReason::LowSavings,
                predicted_savings_pct: Some(2.0),
                details: Some("zu gering".to_string()),
                created_at: now,
            },
        ];

        assert_eq!(db.add_skip_entries_batch(&entries).unwrap(), 2);
        let index = db.load_skip_list_index().unwrap();
        assert_eq!(index.len(), 2);
        assert_eq!(
            index.get(&normalize_path_key(r"\\NAS\Filme\a.mkv")),
            Some(&(1234, Some(500)))
        );
        assert_eq!(
            index.get(&normalize_path_key(r"\\NAS\Filme\b.mkv")),
            Some(&(5678, None))
        );

        db.enqueue_job(&make_test_job("p1", r"\\NAS\Filme\p1.mkv", QueueStatus::Pending))
            .unwrap();
        assert_eq!(db.count_pending_jobs().unwrap(), 1);
    }

    #[test]
    fn retry_history_entry_enqueues_new_or_reactivates_existing_job() {
        let db = Database::open_in_memory().expect("In-Memory-DB");

        // 1. Fehlgeschlagener Verlaufseintrag ohne existierenden Warteschlangen-Job -> neu einreihen
        db.record_job_history(&JobHistoryEntry {
            id: "h-fail-1".to_string(),
            source_path: r"\\NAS\Filme\broken.wmv".to_string(),
            output_path: None,
            file_name: "broken.wmv".to_string(),
            old_size_bytes: 5_000_000,
            new_size_bytes: None,
            savings_bytes: 0,
            savings_pct: None,
            determined_cq: None,
            quality_metric: Some("vmaf".to_string()),
            quality_score: None,
            encoder_profile: Some("uhq".to_string()),
            duration_secs: 4.0,
            status: HistoryStatus::Failed,
            error_log: Some("exit code -22".to_string()),
            finished_at: "2026-12-10T21:00:00Z".to_string(),
        })
        .unwrap();

        db.add_skip_entry(&SkipListEntry {
            source_path: r"\\NAS\Filme\broken.wmv".to_string(),
            file_name: "broken.wmv".to_string(),
            file_size_bytes: 5_000_000,
            file_mtime: None,
            reason: SkipReason::LowSavings,
            predicted_savings_pct: None,
            details: None,
            created_at: "2026-12-10T21:00:00Z".to_string(),
        })
        .unwrap();

        assert!(db.retry_history_entry("h-fail-1").unwrap());
        assert!(db.list_skip_entries().unwrap().is_empty());
        let jobs = db.list_queue_jobs().unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].source_path, r"\\NAS\Filme\broken.wmv");
        assert_eq!(jobs[0].status, QueueStatus::Pending);

        // Erneuter Aufruf solange Job bereits pending ist -> false
        assert!(!db.retry_history_entry("h-fail-1").unwrap());

        // 2. Existierender failed-Job in Warteschlange -> reaktivieren
        db.enqueue_job(&make_test_job("q-fail", r"\\NAS\Filme\existing.wmv", QueueStatus::Failed))
            .unwrap();
        db.record_job_history(&JobHistoryEntry {
            id: "h-fail-2".to_string(),
            source_path: r"\\NAS\Filme\existing.wmv".to_string(),
            output_path: None,
            file_name: "existing.wmv".to_string(),
            old_size_bytes: 2_000_000,
            new_size_bytes: None,
            savings_bytes: 0,
            savings_pct: None,
            determined_cq: None,
            quality_metric: None,
            quality_score: None,
            encoder_profile: None,
            duration_secs: 1.0,
            status: HistoryStatus::Failed,
            error_log: Some("err".to_string()),
            finished_at: "2026-12-10T21:05:00Z".to_string(),
        })
        .unwrap();
        assert!(db.retry_history_entry("h-fail-2").unwrap());
        let job2 = db
            .list_queue_jobs()
            .unwrap()
            .into_iter()
            .find(|j| j.id == "q-fail")
            .unwrap();
        assert_eq!(job2.status, QueueStatus::Pending);

        // 3. Erfolgreicher Verlaufseintrag wird nicht neu eingereiht
        db.record_job_history(&JobHistoryEntry {
            id: "h-ok".to_string(),
            source_path: r"\\NAS\Filme\ok.mkv".to_string(),
            output_path: Some(r"\\NAS\Filme\ok.mkv".to_string()),
            file_name: "ok.mkv".to_string(),
            old_size_bytes: 4_000_000,
            new_size_bytes: Some(2_000_000),
            savings_bytes: 2_000_000,
            savings_pct: Some(50.0),
            determined_cq: Some(28.0),
            quality_metric: Some("vmaf".to_string()),
            quality_score: Some(96.0),
            encoder_profile: Some("uhq".to_string()),
            duration_secs: 15.0,
            status: HistoryStatus::Replaced,
            error_log: None,
            finished_at: "2026-12-10T21:10:00Z".to_string(),
        })
        .unwrap();
        assert!(!db.retry_history_entry("h-ok").unwrap());
    }

    #[test]
    fn retry_failed_history_entries_skips_later_succeeded_files() {
        let db = Database::open_in_memory().expect("In-Memory-DB");

        // Datei 1: erst fehlgeschlagen, später erfolgreich ersetzt -> nicht erneut einreihen
        db.record_job_history(&JobHistoryEntry {
            id: "a1".to_string(),
            source_path: r"\\NAS\Filme\recovered.wmv".to_string(),
            output_path: None,
            file_name: "recovered.wmv".to_string(),
            old_size_bytes: 1_000_000,
            new_size_bytes: None,
            savings_bytes: 0,
            savings_pct: None,
            determined_cq: None,
            quality_metric: None,
            quality_score: None,
            encoder_profile: None,
            duration_secs: 2.0,
            status: HistoryStatus::Failed,
            error_log: Some("old err".to_string()),
            finished_at: "2026-12-10T20:00:00Z".to_string(),
        })
        .unwrap();
        db.record_job_history(&JobHistoryEntry {
            id: "a2".to_string(),
            source_path: r"\\NAS\Filme\recovered.wmv".to_string(),
            output_path: Some(r"\\NAS\Filme\recovered.mkv".to_string()),
            file_name: "recovered.wmv".to_string(),
            old_size_bytes: 1_000_000,
            new_size_bytes: Some(500_000),
            savings_bytes: 500_000,
            savings_pct: Some(50.0),
            determined_cq: Some(29.0),
            quality_metric: Some("vmaf".to_string()),
            quality_score: Some(95.8),
            encoder_profile: Some("uhq".to_string()),
            duration_secs: 10.0,
            status: HistoryStatus::Replaced,
            error_log: None,
            finished_at: "2026-12-10T20:10:00Z".to_string(),
        })
        .unwrap();

        // Datei 2: nur fehlgeschlagen -> soll eingereiht werden
        db.record_job_history(&JobHistoryEntry {
            id: "b1".to_string(),
            source_path: r"\\NAS\Filme\still_failed.wmv".to_string(),
            output_path: None,
            file_name: "still_failed.wmv".to_string(),
            old_size_bytes: 3_000_000,
            new_size_bytes: None,
            savings_bytes: 0,
            savings_pct: None,
            determined_cq: None,
            quality_metric: None,
            quality_score: None,
            encoder_profile: None,
            duration_secs: 3.0,
            status: HistoryStatus::Failed,
            error_log: Some("err".to_string()),
            finished_at: "2026-12-10T20:05:00Z".to_string(),
        })
        .unwrap();

        let count = db.retry_failed_history_entries().unwrap();
        assert_eq!(count, 1);
        let jobs = db.list_queue_jobs().unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].source_path, r"\\NAS\Filme\still_failed.wmv");
    }

    #[test]
    fn record_job_history_updates_existing_failed_entry_on_success() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        db.record_job_history(&JobHistoryEntry {
            id: "h-fail".to_string(),
            source_path: r"D:\Videos\clip.mkv".to_string(),
            output_path: None,
            file_name: "clip.mkv".to_string(),
            old_size_bytes: 10_000_000,
            new_size_bytes: None,
            savings_bytes: 0,
            savings_pct: None,
            determined_cq: None,
            quality_metric: Some("vmaf".to_string()),
            quality_score: None,
            encoder_profile: Some("uhq".to_string()),
            duration_secs: 2.0,
            status: HistoryStatus::Failed,
            error_log: Some("First error".to_string()),
            finished_at: "2026-12-10T20:00:00Z".to_string(),
        })
        .unwrap();

        db.record_job_history(&JobHistoryEntry {
            id: "h-ok".to_string(),
            source_path: r"D:\Videos\clip.mkv".to_string(),
            output_path: Some(r"D:\Videos\clip.mkv".to_string()),
            file_name: "clip.mkv".to_string(),
            old_size_bytes: 10_000_000,
            new_size_bytes: Some(4_000_000),
            savings_bytes: 6_000_000,
            savings_pct: Some(60.0),
            determined_cq: Some(28.0),
            quality_metric: Some("vmaf".to_string()),
            quality_score: Some(95.8),
            encoder_profile: Some("uhq".to_string()),
            duration_secs: 25.0,
            status: HistoryStatus::Replaced,
            error_log: None,
            finished_at: "2026-12-10T20:10:00Z".to_string(),
        })
        .unwrap();

        let history = db.list_history(10).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].status, HistoryStatus::Replaced);
        assert_eq!(history[0].error_log, None);
        assert_eq!(history[0].output_path.as_deref(), Some(r"D:\Videos\clip.mkv"));
        assert_eq!(history[0].finished_at, "2026-12-10T20:10:00Z");

        let conn = db.lock().unwrap();
        let (processed, replaced, failed, saved): (i64, i64, i64, i64) = conn
            .query_row(
                "SELECT total_processed, total_replaced, total_failed, total_saved_bytes FROM app_stats WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(processed, 1);
        assert_eq!(replaced, 1);
        assert_eq!(failed, 0);
        assert_eq!(saved, 6_000_000);
    }

    #[test]
    fn record_job_history_updates_existing_failed_entry_on_second_failure() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        db.record_job_history(&JobHistoryEntry {
            id: "h-fail-1".to_string(),
            source_path: r"D:\Videos\broken.mkv".to_string(),
            output_path: None,
            file_name: "broken.mkv".to_string(),
            old_size_bytes: 8_000_000,
            new_size_bytes: None,
            savings_bytes: 0,
            savings_pct: None,
            determined_cq: None,
            quality_metric: Some("vmaf".to_string()),
            quality_score: None,
            encoder_profile: Some("uhq".to_string()),
            duration_secs: 1.0,
            status: HistoryStatus::Failed,
            error_log: Some("Error 1".to_string()),
            finished_at: "2026-12-10T20:00:00Z".to_string(),
        })
        .unwrap();

        db.record_job_history(&JobHistoryEntry {
            id: "h-fail-2".to_string(),
            source_path: r"D:\Videos\broken.mkv".to_string(),
            output_path: None,
            file_name: "broken.mkv".to_string(),
            old_size_bytes: 8_000_000,
            new_size_bytes: None,
            savings_bytes: 0,
            savings_pct: None,
            determined_cq: None,
            quality_metric: Some("vmaf".to_string()),
            quality_score: None,
            encoder_profile: Some("uhq".to_string()),
            duration_secs: 3.0,
            status: HistoryStatus::Failed,
            error_log: Some("Error 2".to_string()),
            finished_at: "2026-12-10T20:15:00Z".to_string(),
        })
        .unwrap();

        let history = db.list_history(10).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].status, HistoryStatus::Failed);
        assert_eq!(history[0].error_log.as_deref(), Some("Error 2"));
        assert_eq!(history[0].finished_at, "2026-12-10T20:15:00Z");

        let conn = db.lock().unwrap();
        let (processed, failed): (i64, i64) = conn
            .query_row(
                "SELECT total_processed, total_failed FROM app_stats WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(processed, 1);
        assert_eq!(failed, 1);
    }

    #[test]
    fn move_queue_jobs_to_front_and_back_preserves_order_and_handles_priority() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        let mut j1 = make_test_job("j1", r"\\NAS\Filme\1.mkv", QueueStatus::Pending);
        j1.priority = 10; // bereits priorisiert
        let j2 = make_test_job("j2", r"\\NAS\Filme\2.mkv", QueueStatus::Pending);
        let j3 = make_test_job("j3", r"\\NAS\Filme\3.mkv", QueueStatus::Pending);
        let j4 = make_test_job("j4", r"\\NAS\Filme\4.mkv", QueueStatus::Paused);
        let j5 = make_test_job("j5", r"\\NAS\Filme\5.mkv", QueueStatus::Encoding);

        db.enqueue_job(&j1).unwrap();
        db.enqueue_job(&j2).unwrap();
        db.enqueue_job(&j3).unwrap();
        db.enqueue_job(&j4).unwrap();
        db.enqueue_job(&j5).unwrap();

        // j3 und j4 ganz nach vorne verschieben (müssen sogar vor priorisiertem j1 stehen)
        let moved_front = db
            .move_queue_jobs_to_edge(&["j3".to_string(), "j4".to_string()], true)
            .unwrap();
        assert_eq!(moved_front, 2);

        let ordered_front: Vec<String> = db
            .list_queue_jobs()
            .unwrap()
            .into_iter()
            .filter(|j| j.status != QueueStatus::Encoding)
            .map(|j| j.id)
            .collect();
        assert_eq!(ordered_front, vec!["j3", "j4", "j1", "j2"]);

        // j1 und j3 ganz nach hinten verschieben
        let moved_back = db
            .move_queue_jobs_to_edge(&["j1".to_string(), "j3".to_string()], false)
            .unwrap();
        assert_eq!(moved_back, 2);

        let ordered_back: Vec<String> = db
            .list_queue_jobs()
            .unwrap()
            .into_iter()
            .filter(|j| j.status != QueueStatus::Encoding)
            .map(|j| j.id)
            .collect();
        assert_eq!(ordered_back, vec!["j4", "j2", "j3", "j1"]);
    }

    #[test]
    fn record_job_history_updates_failed_entry_across_path_variants() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        db.record_job_history(&JobHistoryEntry {
            id: "h-fail-variant".to_string(),
            source_path: r"\\?\d:\Videos\Clip.MKV".to_string(),
            output_path: None,
            file_name: "Clip.MKV".to_string(),
            old_size_bytes: 10_000_000,
            new_size_bytes: None,
            savings_bytes: 0,
            savings_pct: None,
            determined_cq: None,
            quality_metric: Some("vmaf".to_string()),
            quality_score: None,
            encoder_profile: Some("uhq".to_string()),
            duration_secs: 2.0,
            status: HistoryStatus::Failed,
            error_log: Some("Old error".to_string()),
            finished_at: "2026-12-10T20:00:00Z".to_string(),
        })
        .unwrap();

        db.record_job_history(&JobHistoryEntry {
            id: "h-ok-variant".to_string(),
            source_path: "D:/videos/clip.mkv".to_string(),
            output_path: Some(r"D:\videos\clip.mkv".to_string()),
            file_name: "clip.mkv".to_string(),
            old_size_bytes: 10_000_000,
            new_size_bytes: Some(4_500_000),
            savings_bytes: 5_500_000,
            savings_pct: Some(55.0),
            determined_cq: Some(29.0),
            quality_metric: Some("vmaf".to_string()),
            quality_score: Some(95.9),
            encoder_profile: Some("uhq".to_string()),
            duration_secs: 20.0,
            status: HistoryStatus::Replaced,
            error_log: None,
            finished_at: "2026-12-10T20:10:00Z".to_string(),
        })
        .unwrap();

        let history = db.list_history(10).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].status, HistoryStatus::Replaced);
        assert_eq!(history[0].source_path, "D:/videos/clip.mkv");
        assert_eq!(history[0].error_log, None);
        let summary = db.get_dashboard_summary().unwrap();
        assert_eq!(summary.failed_count, 0);
        assert_eq!(summary.lifetime_failed_count, 0);
        assert_eq!(summary.lifetime_replaced_count, 1);
    }

    #[test]
    fn reconcile_resolved_failed_history_removes_stale_failed_rows() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO job_history (id, source_path, file_name, old_size_bytes, savings_bytes, duration_secs, status, error_log, finished_at)
                 VALUES ('old-fail', 'Z:\\Filme\\Test.mkv', 'Test.mkv', 1000, 0, 1.0, 'failed', 'err', '2026-12-10T10:00:00Z')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO job_history (id, source_path, output_path, file_name, old_size_bytes, new_size_bytes, savings_bytes, savings_pct, duration_secs, status, finished_at)
                 VALUES ('new-ok', 'z:/filme/test.mkv', 'z:/filme/test.mkv', 'Test.mkv', 1000, 500, 500, 50.0, 5.0, 'replaced', '2026-12-10T11:00:00Z')",
                [],
            )
            .unwrap();
            conn.execute(
                "UPDATE app_stats SET total_processed = 2, total_replaced = 1, total_failed = 1 WHERE id = 1",
                [],
            )
            .unwrap();
        }

        let cleaned = db.reconcile_resolved_failed_history().unwrap();
        assert_eq!(cleaned, 1);
        let history = db.list_history(10).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].id, "new-ok");

        let summary = db.get_dashboard_summary().unwrap();
        assert_eq!(summary.failed_count, 0);
        assert_eq!(summary.lifetime_failed_count, 0);
        assert_eq!(summary.lifetime_replaced_count, 1);
    }

    #[test]
    fn watched_folders_crud_and_deduplication() {
        let db = Database::open_in_memory().expect("In-Memory-DB");

        let f1 = db.add_watched_folder(r"  \\NAS\Filme\Neu\  ").unwrap();
        assert_eq!(f1.path, r"\\NAS\Filme\Neu");
        assert!(f1.enabled);

        // Gleicher Pfad in anderer Schreibweise/Slashes muss dedupliziert werden
        let f1_dup = db.add_watched_folder(r"//nas/filme/neu").unwrap();
        assert_eq!(f1_dup.id, f1.id);
        assert_eq!(db.list_watched_folders().unwrap().len(), 1);

        let f2 = db.add_watched_folder(r"D:\Aufnahmen").unwrap();
        assert_eq!(db.list_watched_folders().unwrap().len(), 2);

        db.set_watched_folder_enabled(&f1.id, false).unwrap();
        db.update_watched_folder_scan_result(&f1.id, 3, 42, None)
            .unwrap();
        db.update_watched_folder_scan_result(&f2.id, 0, 0, Some("Nicht erreichbar"))
            .unwrap();

        let list = db.list_watched_folders().unwrap();
        let saved_f1 = list.iter().find(|f| f.id == f1.id).unwrap();
        assert!(!saved_f1.enabled);
        assert_eq!(saved_f1.last_new_count, 3);
        assert_eq!(saved_f1.last_total_files, 42);
        assert!(saved_f1.last_scanned_at.is_some());
        assert_eq!(saved_f1.last_error, None);

        let saved_f2 = list.iter().find(|f| f.id == f2.id).unwrap();
        assert_eq!(saved_f2.last_error.as_deref(), Some("Nicht erreichbar"));

        assert!(db.remove_watched_folder(&f1.id).unwrap());
        assert_eq!(db.list_watched_folders().unwrap().len(), 1);
    }

    #[test]
    fn processed_history_index_matches_sources_outputs_and_detects_size_change() {
        let db = Database::open_in_memory().expect("In-Memory-DB");
        db.record_job_history(&JobHistoryEntry {
            id: "h1".to_string(),
            source_path: r"Z:\Filme\Test.mp4".to_string(),
            output_path: Some(r"Z:\Filme\Test.mkv".to_string()),
            file_name: "Test.mp4".to_string(),
            old_size_bytes: 2_000_000,
            new_size_bytes: Some(1_100_000),
            savings_bytes: 900_000,
            savings_pct: Some(45.0),
            determined_cq: Some(36.0),
            quality_metric: Some("vmaf".to_string()),
            quality_score: Some(95.8),
            encoder_profile: Some("uhq".to_string()),
            duration_secs: 20.0,
            status: HistoryStatus::Replaced,
            error_log: None,
            finished_at: "2026-12-14T10:00:00Z".to_string(),
        })
        .unwrap();

        let index = db.load_processed_history_index().unwrap();
        // Original mit gleicher Größe wird erkannt (z. B. DryRun oder unverändert)
        assert!(index.is_already_processed(r"z:/filme/test.mp4", 2_000_000));
        // Erzeugte Ausgabedatei mit gleicher Größe wird erkannt
        assert!(index.is_already_processed(r"Z:\Filme\Test.mkv", 1_100_000));
        // Geänderte Datei (neue Größe) wird als neu erkannt
        assert!(!index.is_already_processed(r"Z:\Filme\Test.mp4", 2_500_000));
        assert!(!index.is_already_processed(r"Z:\Filme\Neu.mkv", 2_000_000));
    }
}
