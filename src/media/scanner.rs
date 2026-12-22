use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use walkdir::WalkDir;

use crate::db::{Database, normalize_path_key};
use crate::error::AppError;
use crate::media::safe_replace;
use crate::media::nas_lock::NasIoLock;
use crate::models::{AppSettings, QueueJob, QueueStatus, SkipListEntry, SkipReason};

const VIDEO_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "mov", "avi", "m4v", "wmv", "ts", "m2ts", "webm", "flv", "mpg", "mpeg", "vob",
];

/// Minimale Dateigröße für reguläre Videodateien (1 MiB); kleinere Dateien sind meist Torrent-Dummies oder defekt.
pub const MIN_VIDEO_FILE_SIZE_BYTES: u64 = 1_024 * 1_024;

/// Prüft, ob eine Datei zu klein für ein reguläres Video ist (< 1 MiB).
pub fn is_tiny_dummy_file(size_bytes: u64) -> bool {
    size_bytes < MIN_VIDEO_FILE_SIZE_BYTES
}

/// Aktuelle Phase eines laufenden SMB-/UNC-Ordnerscans.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ScanPhase {
    Discovering,
    Probing,
    Done,
}

/// Live-Fortschritt eines laufenden SMB-/UNC-Ordnerscans.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub folder_path: String,
    pub phase: ScanPhase,
    pub discovered_files: usize,
    pub processed_files: usize,
    pub total_files: usize,
    pub enqueued_count: usize,
    pub skipped_count: usize,
    pub error_count: usize,
    pub current_file: Option<String>,
}

/// Optionale Filter für automatische Überwachungs-Scans.
#[derive(Debug, Clone, Copy, Default)]
pub struct ScanOptions {
    /// Mindestalter seit letzter Dateiänderung in Sekunden (`None` = keine Altersprüfung).
    /// Schützt bei der automatischen Ordner-Überwachung vor laufenden Downloads/Kopiervorgängen.
    pub min_file_age_secs: Option<u64>,
}

/// Prüft, ob eine Datei erst vor sehr kurzer Zeit geändert wurde (z. B. laufender Kopiervorgang).
pub fn is_recently_modified(file_mtime: Option<i64>, now_unix: i64, min_age_secs: u64) -> bool {
    if min_age_secs == 0 {
        return false;
    }
    let Some(mtime) = file_mtime else {
        return false;
    };
    let delta = now_unix - mtime;
    // Leichte NAS-Uhrabweichungen bis 10 s als „gerade geschrieben“ behandeln; größere Abweichungen nicht blockieren.
    delta >= -10 && delta < min_age_secs as i64
}

/// Zusammenfassung eines SMB-/UNC-Ordnerscans.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub folder_path: String,
    pub scanned_files: usize,
    pub enqueued_count: usize,
    pub already_queued_count: usize,
    pub skipped_codec_count: usize,
    pub skipped_collision_count: usize,
    pub skipped_disc_count: usize,
    pub skipped_cached_count: usize,
    pub skipped_tiny_count: usize,
    #[serde(default)]
    pub skipped_processed_count: usize,
    #[serde(default)]
    pub skipped_unstable_count: usize,
    pub error_count: usize,
    pub errors: Vec<String>,
}

impl ScanReport {
    /// Zählt einen früheren Bericht dazu, wenn mehrere Pfade nacheinander durchsucht werden.
    pub fn add_earlier(&mut self, earlier: ScanReport) {
        self.scanned_files += earlier.scanned_files;
        self.enqueued_count += earlier.enqueued_count;
        self.already_queued_count += earlier.already_queued_count;
        self.skipped_codec_count += earlier.skipped_codec_count;
        self.skipped_collision_count += earlier.skipped_collision_count;
        self.skipped_disc_count += earlier.skipped_disc_count;
        self.skipped_cached_count += earlier.skipped_cached_count;
        self.skipped_tiny_count += earlier.skipped_tiny_count;
        self.skipped_processed_count += earlier.skipped_processed_count;
        self.skipped_unstable_count += earlier.skipped_unstable_count;
        self.error_count += earlier.error_count;
        self.errors.splice(0..0, earlier.errors);
    }
}

/// Prüft, ob die Dateiendung zu den unterstützten Video-Formaten gehört.
pub fn is_video_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            let lower = ext.to_ascii_lowercase();
            VIDEO_EXTENSIONS.contains(&lower.as_str())
        })
        .unwrap_or(false)
}

/// Schließt temporäre Bitcrimp-Dateien (`*_tmp_*.mkv`, `*_tmp_*.mp4`, `.tmp`, `.part`) vom Scan aus.
pub fn is_bitcrimp_temp_file(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    lower.contains("_tmp_") && (lower.ends_with(".mkv") || lower.ends_with(".mp4"))
        || lower.ends_with(".tmp")
        || lower.ends_with(".part")
}

/// Prüft, ob ein Ordner eine DVD-/Blu-ray-Struktur (`VIDEO_TS` oder `BDMV`) ist oder enthält.
pub fn contains_disc_marker(dir: &Path) -> bool {
    if let Some(name) = dir.file_name().and_then(|n| n.to_str()) {
        if name.eq_ignore_ascii_case("VIDEO_TS") || name.eq_ignore_ascii_case("BDMV") {
            return true;
        }
    }

    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if let Ok(ft) = entry.file_type()
                && ft.is_dir()
            {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if name_str.eq_ignore_ascii_case("VIDEO_TS")
                    || name_str.eq_ignore_ascii_case("BDMV")
                {
                    return true;
                }
            }
        }
    }

    false
}

/// Liegt der Pfad irgendwo in einer DVD-/Blu-ray-Struktur? Gilt auch für Unterordner wie
/// `BDMV\STREAM` und für einzelne Dateien daraus: Ersetzen würde die Disc zerstören.
fn belongs_to_disc(path: &Path, is_file: bool) -> bool {
    let inside = path.ancestors().skip(usize::from(is_file)).any(|dir| {
        dir.file_name().and_then(|n| n.to_str()).is_some_and(|name| {
            name.eq_ignore_ascii_case("VIDEO_TS") || name.eq_ignore_ascii_case("BDMV")
        })
    });
    inside || (is_file && path.parent().is_some_and(contains_disc_marker))
}

/// Andere Videos im selben Ordner mit gleichem Namen, aber anderer Endung.
fn same_name_neighbours(file: &Path) -> Vec<PathBuf> {
    let (Some(parent), Some(stem)) = (file.parent(), file.file_stem()) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let path = Path::new(&name);
            path.file_stem().is_some_and(|s| s.eq_ignore_ascii_case(stem))
                && !file.file_name().is_some_and(|f| f.eq_ignore_ascii_case(&name))
                && is_video_extension(path)
                && !is_bitcrimp_temp_file(&name.to_string_lossy())
                && e.metadata().is_ok_and(|m| m.is_file() && !is_tiny_dummy_file(m.len()))
        })
        .map(|e| e.path())
        .collect()
}

fn detect_name_collisions_iter<'a>(paths: impl Iterator<Item = &'a Path>) -> HashSet<PathBuf> {
    let mut grouped: HashMap<(PathBuf, String), Vec<PathBuf>> = HashMap::new();

    for path in paths {
        let Some(parent) = path.parent() else {
            continue;
        };
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        grouped
            .entry((parent.to_path_buf(), stem.to_ascii_lowercase()))
            .or_default()
            .push(path.to_path_buf());
    }

    let mut collisions = HashSet::new();
    for (_key, group) in grouped {
        if group.len() > 1 {
            for p in group {
                collisions.insert(p);
            }
        }
    }
    collisions
}

/// Erkennt Namenskollisionen im selben Ordner (z. B. `film.mkv` neben `film.mp4`).
pub fn detect_name_collisions(files: &[PathBuf]) -> HashSet<PathBuf> {
    detect_name_collisions_iter(files.iter().map(PathBuf::as_path))
}

fn normalize_codec(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "h265" => "hevc".to_string(),
        "h264" => "avc".to_string(),
        _ => lower,
    }
}

pub(crate) fn codec_matches_skip_list(detected_codec: &str, skip_codecs: &[String]) -> bool {
    let normalized = normalize_codec(detected_codec);
    skip_codecs.iter().any(|item| {
        normalize_codec(item) == normalized || item.trim().eq_ignore_ascii_case(detected_codec)
    })
}

fn modified_unix_secs(meta: &std::fs::Metadata) -> Option<i64> {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
}

struct DiscoveredVideoFile {
    path: PathBuf,
    file_size: i64,
    file_mtime: Option<i64>,
}

/// Scannt einen lokalen oder SMB-/UNC-Ordner rekursiv ohne Fortschritts-Callback.
pub async fn scan_folder(
    folder: &Path,
    db: &Arc<Database>,
    nas_lock: &NasIoLock,
    settings: &AppSettings,
) -> Result<ScanReport, AppError> {
    scan_folder_with_progress(folder, db, nas_lock, settings, |_| {}).await
}

/// Scannt einen lokalen oder SMB-/UNC-Ordner rekursiv, meldet Live-Fortschritt und reiht
/// gültige Videodateien ohne vorherigen `ffprobe`-Lauf blitzschnell ein (Lazy-Probe vor Transcode).
pub async fn scan_folder_with_progress<F>(
    folder: &Path,
    db: &Arc<Database>,
    nas_lock: &NasIoLock,
    settings: &AppSettings,
    on_progress: F,
) -> Result<ScanReport, AppError>
where
    F: Fn(ScanProgress) + Send + Sync + Clone + 'static,
{
    scan_folder_with_options(
        folder,
        db,
        nas_lock,
        settings,
        ScanOptions::default(),
        on_progress,
    )
    .await
}

/// Scannt einen Ordner mit optionaler Stabilitätsprüfung (z. B. für die automatische Ordner-Überwachung)
/// sowie intelligentem Abgleich gegen Merkliste, Verlauf (inkl. erzeugter Ausgaben) und Warteschlange.
pub async fn scan_folder_with_options<F>(
    folder: &Path,
    db: &Arc<Database>,
    _nas_lock: &NasIoLock,
    _settings: &AppSettings,
    options: ScanOptions,
    on_progress: F,
) -> Result<ScanReport, AppError>
where
    F: Fn(ScanProgress) + Send + Sync + Clone + 'static,
{
    let folder_check = folder.to_path_buf();
    let (is_dir, is_file) =
        tokio::task::spawn_blocking(move || (folder_check.is_dir(), folder_check.is_file()))
        .await
        .map_err(|e| AppError::Internal(format!("Ordnerprüfung fehlgeschlagen: {e}")))?;

    if !is_dir && !is_file {
        return Err(AppError::NotFound(format!(
            "Ordner '{}' existiert nicht oder ist nicht erreichbar",
            folder.display()
        )));
    }

    // Eine einzelne Datei (hineingezogen) gehört zu ihrem Ordner; der Durchlauf findet nur sie.
    let folder_str = match folder.parent() {
        Some(parent) if is_file => parent,
        _ => folder,
    }
    .to_string_lossy()
    .into_owned();

    on_progress(ScanProgress {
        folder_path: folder_str.clone(),
        phase: ScanPhase::Discovering,
        discovered_files: 0,
        processed_files: 0,
        total_files: 0,
        enqueued_count: 0,
        skipped_count: 0,
        error_count: 0,
        current_file: None,
    });

    let folder_owned = folder.to_path_buf();
    let folder_str_for_walk = folder_str.clone();
    let progress_for_walk = on_progress.clone();

    let (discovered_files, skipped_disc_count, skipped_tiny_count, walk_errors) =
        tokio::task::spawn_blocking(move || {
            let mut files: Vec<DiscoveredVideoFile> = Vec::new();
            let mut disc_skipped = 0usize;
            let mut tiny_skipped = 0usize;
            let mut errors = Vec::new();
            let mut last_emit = Instant::now();

            if belongs_to_disc(&folder_owned, is_file) {
                return (files, 1, tiny_skipped, errors);
            }

            let mut it = WalkDir::new(&folder_owned).follow_links(false).into_iter();
            while let Some(entry_res) = it.next() {
                let entry = match entry_res {
                    Ok(e) => e,
                    Err(err) => {
                        errors.push(format!("Scan-Fehler: {err}"));
                        continue;
                    }
                };

                let path = entry.path();
                if entry.file_type().is_dir() {
                    if contains_disc_marker(path) {
                        disc_skipped += 1;
                        it.skip_current_dir();
                        continue;
                    }
                    if last_emit.elapsed() >= Duration::from_millis(200) {
                        last_emit = Instant::now();
                        let dir_label = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned());
                        progress_for_walk(ScanProgress {
                            folder_path: folder_str_for_walk.clone(),
                            phase: ScanPhase::Discovering,
                            discovered_files: files.len(),
                            processed_files: 0,
                            total_files: 0,
                            enqueued_count: 0,
                            skipped_count: tiny_skipped,
                            error_count: errors.len(),
                            current_file: dir_label,
                        });
                    }
                    continue;
                }

                if !entry.file_type().is_file() {
                    continue;
                }

                let file_name = entry.file_name().to_string_lossy();
                // Original aus einem unterbrochenen Ersetzen: unter seinem richtigen Namen
                // einreihen, der Job benennt es vor dem Start zurück.
                let mut path = path.to_path_buf();
                if let Some(original) = safe_replace::original_path_of_backup(&path) {
                    if !matches!(original.try_exists(), Ok(false)) {
                        continue;
                    }
                    path = original;
                } else if is_bitcrimp_temp_file(&file_name) {
                    continue;
                }
                if !is_video_extension(&path) {
                    continue;
                }

                // Nutzt Metadaten direkt aus dem Verzeichnis-Eintrag (unter Windows ohne Extra-SMB-Roundtrip).
                let meta = match entry.metadata() {
                    Ok(m) => m,
                    Err(err) => {
                        errors.push(format!("Metadaten fehlgeschlagen ({file_name}): {err}"));
                        continue;
                    }
                };

                if is_tiny_dummy_file(meta.len()) {
                    tiny_skipped += 1;
                    continue;
                }

                files.push(DiscoveredVideoFile {
                    path,
                    file_size: meta.len() as i64,
                    file_mtime: modified_unix_secs(&meta),
                });

                if last_emit.elapsed() >= Duration::from_millis(180) {
                    last_emit = Instant::now();
                    progress_for_walk(ScanProgress {
                        folder_path: folder_str_for_walk.clone(),
                        phase: ScanPhase::Discovering,
                        discovered_files: files.len(),
                        processed_files: 0,
                        total_files: 0,
                        enqueued_count: 0,
                        skipped_count: tiny_skipped,
                        error_count: errors.len(),
                        current_file: Some(file_name.into_owned()),
                    });
                }
            }

            (files, disc_skipped, tiny_skipped, errors)
        })
        .await
        .map_err(|e| AppError::Internal(format!("Ordnerscan-Task abgebrochen: {e}")))?;

    let db_cloned = Arc::clone(db);
    let folder_str_for_db = folder_str.clone();
    let progress_for_db = on_progress.clone();

    let report = tokio::task::spawn_blocking(move || -> Result<ScanReport, AppError> {
        let mut report = ScanReport {
            folder_path: folder_str_for_db.clone(),
            skipped_disc_count,
            skipped_tiny_count,
            error_count: walk_errors.len(),
            errors: walk_errors,
            scanned_files: discovered_files.len(),
            ..Default::default()
        };

        let total_files = discovered_files.len();
        // Bei einer einzelnen Datei kennt der Durchlauf ihre Nachbarn nicht.
        let neighbours: Vec<PathBuf> = match discovered_files.first() {
            Some(only) if is_file => same_name_neighbours(&only.path),
            _ => Vec::new(),
        };
        let collisions = detect_name_collisions_iter(
            discovered_files
                .iter()
                .map(|f| f.path.as_path())
                .chain(neighbours.iter().map(PathBuf::as_path)),
        );
        let skip_index = db_cloned.load_skip_list_index()?;
        let history_index = db_cloned.load_processed_history_index()?;
        let now_dt = Utc::now();
        let now_unix = now_dt.timestamp();
        let now = now_dt.to_rfc3339();
        let folder_group = folder_str_for_db.clone();

        let count_skipped = |r: &ScanReport| -> usize {
            r.already_queued_count
                + r.skipped_codec_count
                + r.skipped_collision_count
                + r.skipped_cached_count
                + r.skipped_tiny_count
                + r.skipped_processed_count
                + r.skipped_unstable_count
        };

        progress_for_db(ScanProgress {
            folder_path: folder_str_for_db.clone(),
            phase: ScanPhase::Probing,
            discovered_files: total_files,
            processed_files: 0,
            total_files,
            enqueued_count: 0,
            skipped_count: count_skipped(&report),
            error_count: report.error_count,
            current_file: None,
        });

        let mut batch: Vec<QueueJob> = Vec::with_capacity(500);
        let mut collision_skips: Vec<SkipListEntry> = Vec::new();
        let mut last_progress = Instant::now();

        for (idx, item) in discovered_files.into_iter().enumerate() {
            let source_path = item.path.to_string_lossy().into_owned();
            let file_name = item
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| source_path.clone());

            let normalized_key = normalize_path_key(&source_path);

            if collisions.contains(&item.path) {
                report.skipped_collision_count += 1;
                collision_skips.push(SkipListEntry {
                    source_path,
                    file_name: file_name.clone(),
                    file_size_bytes: item.file_size,
                    file_mtime: item.file_mtime,
                    reason: SkipReason::NameCollision,
                    predicted_savings_pct: None,
                    details: Some(
                        "Mehrere Videodateien mit gleichem Dateinamen im selben Ordner".to_string(),
                    ),
                    created_at: now.clone(),
                });
            } else if let Some(min_age) = options.min_file_age_secs
                && is_recently_modified(item.file_mtime, now_unix, min_age)
            {
                report.skipped_unstable_count += 1;
            } else if let Some(&(cached_size, cached_mtime)) = skip_index.get(&normalized_key)
                && cached_size == item.file_size
                && match (cached_mtime, item.file_mtime) {
                    (Some(a), Some(b)) => a == b,
                    _ => true,
                }
            {
                report.skipped_cached_count += 1;
            } else if history_index.is_already_processed(&source_path, item.file_size) {
                report.skipped_processed_count += 1;
            } else {
                batch.push(QueueJob {
                    id: Uuid::new_v4().to_string(),
                    source_path,
                    file_name: file_name.clone(),
                    folder_group: folder_group.clone(),
                    source_size_bytes: item.file_size,
                    priority: 0,
                    sort_order: 0,
                    status: QueueStatus::Pending,
                    width: None,
                    height: None,
                    codec: None,
                    bitrate: None,
                    duration_secs: None,
                    fps: None,
                    interlaced: None,
                    determined_cq: None,
                    predicted_vmaf: None,
                    predicted_savings_pct: None,
                    staging_location: None,
                    progress_pct: 0.0,
                    current_fps: None,
                    eta_secs: None,
                    error_message: None,
                    created_at: now.clone(),
                    updated_at: now.clone(),
                });
            }

            if batch.len() >= 500 {
                match db_cloned.enqueue_jobs_batch(&batch) {
                    Ok((enq, dup)) => {
                        report.enqueued_count += enq;
                        report.already_queued_count += dup;
                    }
                    Err(err) => {
                        report.error_count += batch.len();
                        report.errors.push(format!("DB-Fehler: {err}"));
                    }
                }
                batch.clear();
            }

            if last_progress.elapsed() >= Duration::from_millis(180) {
                last_progress = Instant::now();
                progress_for_db(ScanProgress {
                    folder_path: folder_str_for_db.clone(),
                    phase: ScanPhase::Probing,
                    discovered_files: total_files,
                    processed_files: idx + 1,
                    total_files,
                    enqueued_count: report.enqueued_count,
                    skipped_count: count_skipped(&report),
                    error_count: report.error_count,
                    current_file: Some(file_name),
                });
            }
        }

        if !collision_skips.is_empty() {
            let _ = db_cloned.add_skip_entries_batch(&collision_skips);
        }

        if !batch.is_empty() {
            match db_cloned.enqueue_jobs_batch(&batch) {
                Ok((enq, dup)) => {
                    report.enqueued_count += enq;
                    report.already_queued_count += dup;
                }
                Err(err) => {
                    report.error_count += batch.len();
                    report.errors.push(format!("DB-Fehler: {err}"));
                }
            }
        }

        progress_for_db(ScanProgress {
            folder_path: folder_str_for_db,
            phase: ScanPhase::Done,
            discovered_files: total_files,
            processed_files: total_files,
            total_files,
            enqueued_count: report.enqueued_count,
            skipped_count: count_skipped(&report),
            error_count: report.error_count,
            current_file: None,
        });

        Ok(report)
    })
    .await
    .map_err(|e| AppError::Internal(format!("Datenbank-Import-Task abgebrochen: {e}")))??;

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn filters_video_extensions_and_temp_files() {
        assert!(is_video_extension(Path::new("movie.MKV")));
        assert!(is_video_extension(Path::new("clip.mp4")));
        assert!(!is_video_extension(Path::new("notes.txt")));
        assert!(!is_video_extension(Path::new("poster.jpg")));

        assert!(is_bitcrimp_temp_file("movie_tmp_1234abcd.mkv"));
        assert!(is_bitcrimp_temp_file("video.part"));
        assert!(!is_bitcrimp_temp_file("movie.mkv"));
    }

    #[test]
    fn detects_dvd_and_bluray_disc_folders() {
        let root = tempdir().expect("Tempdir");
        let dvd_dir = root.path().join("Konzert DVD");
        let video_ts = dvd_dir.join("VIDEO_TS");
        std::fs::create_dir_all(&video_ts).expect("VIDEO_TS anlegen");

        let bdmv_dir = root.path().join("Film Bluray");
        std::fs::create_dir_all(bdmv_dir.join("BDMV")).expect("BDMV anlegen");

        let normal_dir = root.path().join("Serien");
        std::fs::create_dir_all(&normal_dir).expect("Normaler Ordner");

        assert!(contains_disc_marker(&dvd_dir));
        assert!(contains_disc_marker(&video_ts));
        assert!(contains_disc_marker(&bdmv_dir));
        assert!(!contains_disc_marker(&normal_dir));
    }

    #[test]
    fn detects_name_collisions_in_same_folder() {
        let files = vec![
            PathBuf::from(r"\\NAS\Filme\A\film.mkv"),
            PathBuf::from(r"\\NAS\Filme\A\film.mp4"),
            PathBuf::from(r"\\NAS\Filme\B\film.mkv"),
            PathBuf::from(r"\\NAS\Filme\B\doku.mp4"),
        ];

        let collisions = detect_name_collisions(&files);
        assert!(collisions.contains(&PathBuf::from(r"\\NAS\Filme\A\film.mkv")));
        assert!(collisions.contains(&PathBuf::from(r"\\NAS\Filme\A\film.mp4")));
        assert!(!collisions.contains(&PathBuf::from(r"\\NAS\Filme\B\film.mkv")));
        assert!(!collisions.contains(&PathBuf::from(r"\\NAS\Filme\B\doku.mp4")));
    }

    #[test]
    fn classifies_tiny_dummy_files() {
        assert!(is_tiny_dummy_file(0));
        assert!(is_tiny_dummy_file(575));
        assert!(is_tiny_dummy_file(MIN_VIDEO_FILE_SIZE_BYTES - 1));
        assert!(!is_tiny_dummy_file(MIN_VIDEO_FILE_SIZE_BYTES));
    }

    #[tokio::test]
    async fn scan_folder_queues_lazily_without_ffprobe() {
        let root = tempdir().expect("Tempdir");
        for name in ["movie1.mkv", "movie2.mp4", "dup.mkv", "dup.mp4"] {
            std::fs::File::create(root.path().join(name))
                .unwrap()
                .set_len(MIN_VIDEO_FILE_SIZE_BYTES)
                .unwrap();
        }
        std::fs::write(root.path().join("JAV Torrent 掲示板.mkv"), vec![0_u8; 575]).unwrap();
        std::fs::create_dir_all(root.path().join("Concert/VIDEO_TS")).unwrap();
        std::fs::write(root.path().join("Concert/VIDEO_TS/VTS_01_1.VOB"), b"vob").unwrap();

        let db = Arc::new(Database::open_in_memory().expect("DB"));
        let nas_lock = NasIoLock::new();
        let mut settings = AppSettings::default();
        // Absichtlich ungültiger ffprobe-Pfad – der Schnellscan darf ffprobe gar nicht aufrufen!
        settings.ffprobe_path = r"Z:\nonexistent\ffprobe.exe".to_string();

        let report = scan_folder(root.path(), &db, &nas_lock, &settings)
            .await
            .expect("Schnellscan ohne ffprobe");

        assert_eq!(report.enqueued_count, 2);
        assert_eq!(report.skipped_collision_count, 2);
        assert_eq!(report.skipped_disc_count, 1);
        assert_eq!(report.skipped_tiny_count, 1);

        let jobs = db.list_queue_jobs().expect("Queue");
        assert_eq!(jobs.len(), 2);
        assert!(jobs.iter().all(|j| j.width.is_none() && j.codec.is_none()));
        assert!(
            !jobs
                .iter()
                .any(|j| j.file_name.contains("JAV Torrent"))
        );
    }

    #[tokio::test]
    async fn a_single_file_is_queued_without_its_neighbours() {
        let root = tempdir().expect("Tempdir");
        for name in ["movie1.mkv", "movie2.mkv"] {
            std::fs::File::create(root.path().join(name))
                .unwrap()
                .set_len(MIN_VIDEO_FILE_SIZE_BYTES)
                .unwrap();
        }
        let db = Arc::new(Database::open_in_memory().expect("DB"));
        let file = root.path().join("movie1.mkv");
        scan_folder(&file, &db, &NasIoLock::new(), &AppSettings::default())
            .await
            .expect("Einzelne Datei");

        let jobs = db.list_queue_jobs().expect("Queue");
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].file_name, "movie1.mkv");
        assert_eq!(jobs[0].folder_group, root.path().to_string_lossy());
    }

    #[tokio::test]
    async fn a_single_file_keeps_disc_and_same_name_protection() {
        let root = tempdir().expect("Tempdir");
        let make = |rel: &str| {
            let path = root.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::File::create(&path)
                .unwrap()
                .set_len(MIN_VIDEO_FILE_SIZE_BYTES)
                .unwrap();
            path
        };
        let dvd = make("Film/VIDEO_TS/VTS_01_1.VOB");
        let bluray = make("Film2/BDMV/STREAM/00001.m2ts");
        let mp4 = make("Serie/Folge.mp4");
        make("Serie/folge.mkv");

        let db = Arc::new(Database::open_in_memory().expect("DB"));
        let (lock, settings) = (NasIoLock::new(), AppSettings::default());
        for path in [&dvd, &bluray, &bluray.parent().unwrap().to_path_buf()] {
            let report = scan_folder(path, &db, &lock, &settings).await.expect("Scan");
            assert_eq!(report.skipped_disc_count, 1, "{}", path.display());
        }
        let report = scan_folder(&mp4, &db, &lock, &settings).await.expect("Scan");
        assert_eq!(report.skipped_collision_count, 1);
        assert!(db.list_queue_jobs().expect("Queue").is_empty());
    }

    #[test]
    fn recently_modified_stability_filter_behaves_correctly() {
        let now = 1_700_000_100_i64;
        assert!(is_recently_modified(Some(now - 5), now, 30));
        assert!(is_recently_modified(Some(now), now, 30));
        assert!(is_recently_modified(Some(now + 5), now, 30));
        assert!(!is_recently_modified(Some(now - 31), now, 30));
        assert!(!is_recently_modified(Some(now - 5), now, 0));
        assert!(!is_recently_modified(None, now, 30));
    }

    #[tokio::test]
    async fn scan_folder_skips_already_processed_history_and_unstable_files() {
        use crate::models::{HistoryStatus, JobHistoryEntry};

        let root = tempdir().expect("Tempdir");
        let processed_src = root.path().join("already_done.mp4");
        let processed_out = root.path().join("already_done_av1.mkv");
        let brand_new = root.path().join("brand_new.mkv");

        for p in [&processed_src, &processed_out, &brand_new] {
            std::fs::File::create(p)
                .unwrap()
                .set_len(MIN_VIDEO_FILE_SIZE_BYTES)
                .unwrap();
        }

        let db = Arc::new(Database::open_in_memory().expect("DB"));
        db.record_job_history(&JobHistoryEntry {
            id: "hist-1".to_string(),
            source_path: processed_src.to_string_lossy().into_owned(),
            output_path: Some(processed_out.to_string_lossy().into_owned()),
            file_name: "already_done.mp4".to_string(),
            old_size_bytes: MIN_VIDEO_FILE_SIZE_BYTES as i64,
            new_size_bytes: Some(MIN_VIDEO_FILE_SIZE_BYTES as i64),
            savings_bytes: 0,
            savings_pct: Some(0.0),
            determined_cq: Some(36.0),
            quality_metric: Some("vmaf".to_string()),
            quality_score: Some(96.0),
            encoder_profile: Some("uhq".to_string()),
            duration_secs: 10.0,
            status: HistoryStatus::DryRunSaved,
            error_log: None,
            finished_at: "2026-12-14T10:00:00Z".to_string(),
        })
        .unwrap();

        let nas_lock = NasIoLock::new();
        let settings = AppSettings::default();

        // 1) Mit Stabilitätsprüfung (30 s): alle 3 frisch angelegten Dateien werden zurückgestellt
        let unstable_report = scan_folder_with_options(
            root.path(),
            &db,
            &nas_lock,
            &settings,
            ScanOptions {
                min_file_age_secs: Some(30),
            },
            |_| {},
        )
        .await
        .expect("Watch-Scan");
        assert_eq!(unstable_report.enqueued_count, 0);
        assert_eq!(unstable_report.skipped_unstable_count, 3);

        // 2) Ohne Altersfilter: bereits verarbeitete Quelle + Ausgabe bleiben übersprungen, nur brand_new.mkv kommt rein
        let report = scan_folder_with_options(
            root.path(),
            &db,
            &nas_lock,
            &settings,
            ScanOptions {
                min_file_age_secs: None,
            },
            |_| {},
        )
        .await
        .expect("Normaler Scan");
        assert_eq!(report.enqueued_count, 1);
        assert_eq!(report.skipped_processed_count, 2);
        let jobs = db.list_queue_jobs().unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].file_name, "brand_new.mkv");
    }

    #[tokio::test]
    async fn finds_originals_left_behind_by_an_interrupted_replace() {
        let dir = tempdir().unwrap();
        let data = vec![1_u8; 2 * 1024 * 1024];
        std::fs::write(dir.path().join("alt_tmp_ab12cd34_orig.avi"), &data).unwrap();
        // Hier gibt es das richtige Video schon: Zwischendatei nicht anfassen.
        std::fs::write(dir.path().join("neu.mkv"), &data).unwrap();
        std::fs::write(dir.path().join("neu_tmp_ab12cd34_orig.mkv"), &data).unwrap();
        let db = Arc::new(Database::open_in_memory().unwrap());
        scan_folder(dir.path(), &db, &NasIoLock::new(), &AppSettings::default()).await.unwrap();
        let mut names: Vec<_> =
            db.list_queue_jobs().unwrap().into_iter().map(|j| j.file_name).collect();
        names.sort();
        assert_eq!(names, ["alt.avi", "neu.mkv"]);
    }
}
