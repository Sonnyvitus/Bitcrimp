PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    json_data TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS queue_jobs (
    id TEXT PRIMARY KEY,
    source_path TEXT NOT NULL UNIQUE,
    file_name TEXT NOT NULL,
    folder_group TEXT NOT NULL DEFAULT '',
    source_size_bytes INTEGER NOT NULL DEFAULT 0,
    priority INTEGER NOT NULL DEFAULT 0,
    sort_order INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'pending',
    width INTEGER,
    height INTEGER,
    codec TEXT,
    bitrate INTEGER,
    duration_secs REAL,
    fps REAL,
    interlaced INTEGER,
    determined_cq INTEGER,
    predicted_vmaf REAL,
    predicted_savings_pct REAL,
    staging_location TEXT,
    progress_pct REAL NOT NULL DEFAULT 0.0,
    current_fps REAL,
    eta_secs INTEGER,
    error_message TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS job_history (
    id TEXT PRIMARY KEY,
    source_path TEXT NOT NULL,
    output_path TEXT,
    file_name TEXT NOT NULL,
    old_size_bytes INTEGER NOT NULL,
    new_size_bytes INTEGER,
    savings_bytes INTEGER NOT NULL DEFAULT 0,
    savings_pct REAL,
    determined_cq INTEGER,
    quality_metric TEXT,
    quality_score REAL,
    encoder_profile TEXT,
    duration_secs REAL NOT NULL DEFAULT 0.0,
    status TEXT NOT NULL,
    error_log TEXT,
    finished_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS skip_list (
    source_path TEXT PRIMARY KEY,
    file_name TEXT NOT NULL,
    file_size_bytes INTEGER NOT NULL DEFAULT 0,
    file_mtime INTEGER,
    reason TEXT NOT NULL,
    predicted_savings_pct REAL,
    details TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS app_stats (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    total_processed INTEGER NOT NULL DEFAULT 0,
    total_replaced INTEGER NOT NULL DEFAULT 0,
    total_dry_run_saved INTEGER NOT NULL DEFAULT 0,
    total_skipped INTEGER NOT NULL DEFAULT 0,
    total_failed INTEGER NOT NULL DEFAULT 0,
    total_saved_bytes INTEGER NOT NULL DEFAULT 0,
    total_old_bytes INTEGER NOT NULL DEFAULT 0,
    total_encode_secs REAL NOT NULL DEFAULT 0.0,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_queue_jobs_status_order
    ON queue_jobs(status, priority DESC, sort_order ASC);

CREATE INDEX IF NOT EXISTS idx_job_history_finished
    ON job_history(finished_at DESC);

CREATE INDEX IF NOT EXISTS idx_job_history_status
    ON job_history(status);

CREATE INDEX IF NOT EXISTS idx_job_history_source_status
    ON job_history(source_path, status, finished_at);

CREATE INDEX IF NOT EXISTS idx_skip_list_reason
    ON skip_list(reason);

CREATE TABLE IF NOT EXISTS watched_folders (
    id TEXT PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    enabled INTEGER NOT NULL DEFAULT 1,
    last_scanned_at TEXT,
    last_new_count INTEGER NOT NULL DEFAULT 0,
    last_total_files INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_watched_folders_enabled
    ON watched_folders(enabled, created_at ASC);
