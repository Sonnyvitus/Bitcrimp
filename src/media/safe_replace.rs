use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::media::completeness::ensure_reaches_source_end;
use crate::media::preprocess::{compute_stream_selection, filter_probe_for_selection};
use crate::media::ffprobe::{ProbeResult, probe_file};
use crate::media::nas_lock::NasIoLock;
use crate::models::{AppSettings, HistoryStatus, VideoCodec};

/// Maximale erlaubte Laufzeitabweichung: 3 % oder mindestens 5 Sekunden.
pub const MAX_DURATION_DRIFT_PCT: f64 = 0.03;
pub const MAX_DURATION_DRIFT_SECS: f64 = 5.0;

/// Größe und Änderungszeit der Quelle beim Start des Jobs. Vor dem Ersetzen wird verglichen:
/// Hat ein anderes Programm die Datei inzwischen ausgetauscht (z. B. Sonarr/Radarr ein Upgrade),
/// darf sie nicht mit dem Encode der alten Fassung überschrieben werden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceFingerprint {
    pub size: u64,
    modified: Option<std::time::SystemTime>,
}

impl SourceFingerprint {
    pub fn read(path: &Path) -> std::io::Result<Self> {
        let meta = std::fs::metadata(path)?;
        Ok(Self {
            size: meta.len(),
            modified: meta.modified().ok(),
        })
    }
}

/// Vergleicht zwei Pfade wie Windows: Groß- und Kleinschreibung zählt nicht
/// (`Film.MKV` und `Film.mkv` sind dieselbe Datei).
fn is_same_path(a: &Path, b: &Path) -> bool {
    a == b || a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

fn replaces_originals(settings: &AppSettings) -> bool {
    !settings.dry_run && settings.replace_originals
}

/// Endgültiger Name der neuen Datei im Ersetzen-Modus: gleicher Name, Endung des Zielformats.
fn replace_target_path(source_path: &Path, settings: &AppSettings) -> Result<PathBuf, AppError> {
    let stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| AppError::InvalidConfig("Ungültiger Dateiname".to_string()))?;
    let parent = source_path
        .parent()
        .ok_or_else(|| AppError::InvalidConfig("Kein Elternordner gefunden".to_string()))?;
    Ok(parent.join(format!("{stem}.{}", settings.output_format.extension())))
}

fn name_conflict_error(target: &Path) -> AppError {
    AppError::SourceProtected(format!(
        "Im Ordner liegt schon eine andere Datei mit dem Zielnamen '{}'. Sie wird nicht \
         überschrieben. Eine der beiden Dateien umbenennen, dann erneut versuchen.",
        target.display()
    ))
}

/// Prüft vor dem Kodieren, ob der Zielname schon einer anderen Datei gehört. Der Ordner-Scan
/// überspringt gleichnamige Videos bereits; hier geht es um Dateien, die später dazukamen.
pub fn ensure_no_name_conflict(source_path: &Path, settings: &AppSettings) -> Result<(), AppError> {
    if !replaces_originals(settings) {
        return Ok(());
    }
    let target = replace_target_path(source_path, settings)?;
    if !is_same_path(source_path, &target) && target.try_exists()? {
        return Err(name_conflict_error(&target));
    }
    Ok(())
}

/// Zahl der Tonspuren, die nach dem Sprachfilter in der Ausgabe stehen müssen.
fn expected_audio_streams(source_probe: &ProbeResult, settings: &AppSettings) -> usize {
    let selection = compute_stream_selection(source_probe, settings);
    filter_probe_for_selection(source_probe, &selection).audio_streams.len()
}

/// Kurzform der Job-ID für Temp-Namen neben der Quelle.
fn short_job_id(job_id: &str) -> String {
    let short: String = job_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect();
    if short.is_empty() { "tmp".to_string() } else { short }
}

const BACKUP_MARKER: &str = "_tmp_";
const BACKUP_SUFFIX: &str = "_orig";

/// Name, unter dem das Original für den kurzen Moment des Tauschs liegt.
fn backup_path(source_path: &Path, job_id: &str) -> Option<PathBuf> {
    let stem = source_path.file_stem()?.to_str()?;
    let ext = source_path.extension()?.to_str()?;
    Some(source_path.with_file_name(format!(
        "{stem}{BACKUP_MARKER}{}{BACKUP_SUFFIX}.{ext}",
        short_job_id(job_id)
    )))
}

/// Ist `path` ein von Bitcrimp beiseitegelegtes Original, liefert das seinen richtigen Pfad.
pub fn original_path_of_backup(path: &Path) -> Option<PathBuf> {
    let ext = path.extension()?.to_str()?;
    let stem = path.file_stem()?.to_str()?.strip_suffix(BACKUP_SUFFIX)?;
    let (name, id) = stem.rsplit_once(BACKUP_MARKER)?;
    let valid_id = (1..=8).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric());
    (valid_id && !name.is_empty()).then(|| path.with_file_name(format!("{name}.{ext}")))
}

/// Benennt um, ohne je eine vorhandene Datei zu überschreiben. `std::fs::rename` täte das unter
/// Windows, und eine Prüfung davor ließe eine Lücke, in der Sonarr/Radarr eine Datei anlegen kann.
#[cfg(windows)]
fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    }

    /// Nullterminiert und mit `\\\\?\\`, damit auch Pfade über 260 Zeichen gehen.
    fn wide(path: &Path) -> std::io::Result<Vec<u16>> {
        let abs = std::path::absolute(path)?;
        let text = abs.as_os_str();
        let plain: Vec<u16> = text.encode_wide().collect();
        let is = |prefix: &str| plain.starts_with(&prefix.encode_utf16().collect::<Vec<_>>());
        let (prefix, skip) = if is(r"\\?\") || is(r"\\.\") {
            ("", 0)
        } else if is(r"\\") {
            (r"\\?\UNC\", 2)
        } else {
            (r"\\?\", 0)
        };
        Ok(prefix.encode_utf16().chain(plain[skip..].iter().copied()).chain([0]).collect())
    }

    let (from, to) = (wide(from)?, wide(to)?);
    // Flags 0: weder überschreiben noch auf ein anderes Laufwerk kopieren.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(windows))]
fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    if to.try_exists()? {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    }
    std::fs::rename(from, to)
}

/// Räumt nach einem unterbrochenen Ersetzen auf: Liegt das Original noch unter seinem
/// Zwischennamen, bekommt es seinen alten Namen zurück. Gibt `true` zurück, wenn das nötig war.
pub fn recover_interrupted_replace(source_path: &Path, job_id: &str) -> Result<bool, AppError> {
    let still_there = |backup: &Path| {
        AppError::SourceProtected(format!(
            "Von einem unterbrochenen Ersetzen liegt noch das Original unter '{}'. Bitte prüfen, \
             welche der beiden Dateien bleiben soll.",
            backup.display()
        ))
    };
    if source_path.try_exists()? {
        return match backup_path(source_path, job_id) {
            Some(backup) if backup.try_exists()? => Err(still_there(&backup)),
            _ => Ok(false),
        };
    }

    // Quelle fehlt: im Ordner nach dem Zwischennamen suchen. Die Job-ID darin kann eine andere
    // sein, wenn die Datei inzwischen neu eingereiht wurde.
    let Some(dir) = source_path.parent() else {
        return Ok(false);
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(false);
    };
    let mut backups = entries.flatten().map(|e| e.path()).filter(|p| {
        original_path_of_backup(p).is_some_and(|original| is_same_path(&original, source_path))
    });
    let Some(backup) = backups.next() else {
        return Ok(false);
    };
    if backups.next().is_some() {
        return Err(still_there(&backup));
    }
    rename_no_replace(&backup, source_path)?;
    Ok(true)
}

/// Setzt die fertig kopierte Datei `tmp` an die Stelle des Originals.
///
/// Das Original wird erst beiseitegelegt, dann geprüft und ganz zum Schluss gelöscht. Bei jedem
/// Fehler gilt: Nur löschen, was nachweislich doppelt da ist. Auf einem Netzlaufwerk kann ein
/// Befehl gelingen und trotzdem einen Fehler melden, wenn die Verbindung genau dann abreißt.
fn swap_in_new_file(
    source: &Path,
    tmp: &Path,
    target: &Path,
    backup: &Path,
    expected_source: SourceFingerprint,
    new_size: u64,
) -> Result<(), AppError> {
    let restore = |err: AppError| {
        let restored = rename_no_replace(backup, source).is_ok()
            || (matches!(source.try_exists(), Ok(true)) && matches!(backup.try_exists(), Ok(false)));
        if restored {
            let _ = std::fs::remove_file(tmp);
            return err;
        }
        AppError::SourceProtected(format!(
            "Ersetzen fehlgeschlagen ({err}). Das Original liegt jetzt unter '{}'.",
            backup.display()
        ))
    };

    rename_no_replace(source, backup).map_err(|e| restore(AppError::Io(e)))?;

    // Erst jetzt kann kein anderes Programm die Datei mehr unter ihrem Namen austauschen.
    match SourceFingerprint::read(backup) {
        Ok(found) if found == expected_source => {}
        Ok(_) => return Err(restore(source_changed_error(source))),
        Err(err) => return Err(restore(AppError::Io(err))),
    }

    rename_no_replace(tmp, target).map_err(|e| {
        restore(if e.kind() == std::io::ErrorKind::AlreadyExists {
            name_conflict_error(target)
        } else {
            AppError::Io(e)
        })
    })?;
    match std::fs::metadata(target) {
        Ok(meta) if meta.len() == new_size => {}
        Ok(meta) => {
            return Err(restore(AppError::Internal(format!(
                "Neue Datei hat nach dem Umbenennen {} statt {new_size} Bytes",
                meta.len()
            ))));
        }
        Err(err) => return Err(restore(AppError::Io(err))),
    }

    let Err(err) = std::fs::remove_file(backup) else {
        return Ok(());
    };
    if matches!(backup.try_exists(), Ok(false)) {
        return Ok(());
    }
    // Original lässt sich nicht löschen (z. B. gesperrt). Die neue Datei darf nur weg, wenn das
    // Original nachweislich noch vollständig da ist.
    if SourceFingerprint::read(backup).is_ok_and(|found| found == expected_source) {
        let _ = std::fs::remove_file(target);
    }
    Err(restore(AppError::Io(err)))
}

fn source_changed_error(source: &Path) -> AppError {
    AppError::SourceProtected(format!(
        "'{}' wurde während des Kodierens geändert. Das Ergebnis der alten Fassung wird verworfen.",
        source.display()
    ))
}

/// Ergebnis der Verifizierung einer neu kodierten Datei vor dem NAS-Rückschreiben.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VerificationReport {
    pub output_size_bytes: u64,
    pub output_duration_secs: f64,
    pub duration_diff_secs: f64,
    pub savings_bytes: i64,
    pub savings_pct: f64,
}

/// Ergebnis der finalen Auslieferung (Dry-Run oder sicheres Ersetzen).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinalizeOutcome {
    pub status: HistoryStatus,
    pub final_path: PathBuf,
    pub old_size_bytes: u64,
    pub new_size_bytes: u64,
    pub savings_bytes: i64,
    pub savings_pct: f64,
}

/// Prüft, ob die Laufzeit der neuen Datei innerhalb der Toleranz (max. 3 % / 5 s) liegt.
pub fn validate_duration_tolerance(source_secs: f64, output_secs: f64) -> Result<f64, AppError> {
    if output_secs <= 0.0 {
        return Err(AppError::Internal(
            "Verifizierung fehlgeschlagen: Ausgabedatei hat keine gültige Laufzeit (0 s)"
                .to_string(),
        ));
    }

    if source_secs <= 0.0 {
        return Ok(0.0);
    }

    let diff = (source_secs - output_secs).abs();
    let max_allowed = (source_secs * MAX_DURATION_DRIFT_PCT).max(MAX_DURATION_DRIFT_SECS);
    if diff > max_allowed {
        return Err(AppError::Internal(format!(
            "Laufzeit-Abweichung zu groß: Quelle {source_secs:.1}s, Ausgabe {output_secs:.1}s (Diff {diff:.1}s > {max_allowed:.1}s)"
        )));
    }

    Ok(diff)
}

/// Prüft den Größenschutz: neue Datei muss kleiner als Original sein und Mindestersparnis erfüllen.
pub fn validate_size_guard(
    old_size: u64,
    new_size: u64,
    min_savings_pct: f64,
) -> Result<(i64, f64), AppError> {
    if new_size == 0 {
        return Err(AppError::Internal(
            "Größenschutz fehlgeschlagen: Ausgabedatei ist 0 Bytes groß".to_string(),
        ));
    }
    if old_size == 0 {
        return Err(AppError::Internal(
            "Größenschutz fehlgeschlagen: Quelldateigröße ist 0 Bytes".to_string(),
        ));
    }
    if new_size >= old_size {
        let actual_savings_pct = ((old_size as f64 - new_size as f64) / old_size as f64) * 100.0;
        return Err(AppError::InsufficientSavings {
            actual_savings_pct,
            min_savings_pct,
            output_size_bytes: new_size,
        });
    }

    let savings_bytes = (old_size - new_size) as i64;
    let savings_pct = (savings_bytes as f64 / old_size as f64) * 100.0;
    if savings_pct + 1e-6 < min_savings_pct {
        return Err(AppError::InsufficientSavings {
            actual_savings_pct: savings_pct,
            min_savings_pct,
            output_size_bytes: new_size,
        });
    }

    Ok((savings_bytes, savings_pct))
}

/// Argumente zum verlustfreien Kürzen aller Spuren auf `cut_secs` (Bild bleibt vollständig,
/// weil `cut_secs` die Länge der Videospur ist).
pub fn build_trim_args(input: &Path, output: &Path, cut_secs: f64) -> Vec<String> {
    let mut args = vec![
        "-hide_banner".to_string(),
        "-nostdin".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-y".to_string(),
        "-i".to_string(),
        input.to_string_lossy().into_owned(),
        "-map".to_string(),
        "0".to_string(),
        "-map_chapters".to_string(),
        "0".to_string(),
        "-c".to_string(),
        "copy".to_string(),
        "-t".to_string(),
        // Kleiner Zuschlag, damit das letzte Bild sicher drin bleibt.
        format!("{:.3}", cut_secs + 0.5),
    ];
    let is_mp4 = output
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("mp4"));
    if is_mp4 {
        args.extend(["-movflags".to_string(), "+faststart".to_string()]);
    }
    args.push(output.to_string_lossy().into_owned());
    args
}

/// Kürzt Ton- und Untertitelspuren, die weit über das Bild hinauslaufen, auf die Bildlänge.
/// Solche Spuren entstehen aus kaputten Zeitstempeln der Quelle (z. B. alte AVI mit mp3-Ton)
/// und würden die Laufzeitprüfung scheitern lassen oder Player eine falsche Länge zeigen.
async fn trim_overrun_streams(
    ffmpeg_bin: &Path,
    path: &Path,
    cut_secs: f64,
) -> Result<(), AppError> {
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".to_string());
    let tmp = path.with_file_name(format!("trim_{file_name}"));
    let output = crate::media::tools::silent_command(ffmpeg_bin)
        .args(build_trim_args(path, &tmp, cut_secs))
        .output()
        .await?;
    if !output.status.success() {
        let _ = std::fs::remove_file(&tmp);
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::Internal(format!(
            "Kürzen der überlangen Ton-/Untertitelspur fehlgeschlagen: {}",
            stderr.trim()
        )));
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Prüft die fertige lokale Datei per `ffprobe` (Videostream, Laufzeittoleranz, Größenschutz).
#[allow(clippy::too_many_arguments)]
pub async fn verify_encoded_file(
    ffmpeg_bin: &Path,
    ffprobe_bin: &Path,
    source_path: &Path,
    source_probe: &ProbeResult,
    encoded_path: &Path,
    target_codec: VideoCodec,
    settings: &AppSettings,
    nas_lock: &NasIoLock,
) -> Result<VerificationReport, AppError> {
    let mut out_probe = probe_file(ffprobe_bin, encoded_path).await?;
    if let Some(cut_secs) = out_probe.trim_to_secs {
        tracing::warn!(
            "'{}': Ton/Untertitel laufen weit über das Bild hinaus, kürze auf Bildlänge {:.1}s",
            encoded_path.display(),
            cut_secs
        );
        trim_overrun_streams(ffmpeg_bin, encoded_path, cut_secs).await?;
        out_probe = probe_file(ffprobe_bin, encoded_path).await?;
    }
    let expected_codec = target_codec.ffprobe_name();
    if out_probe.video_codec != expected_codec {
        return Err(AppError::Internal(format!(
            "Verifizierung fehlgeschlagen: Erwarteter Codec '{}', gefunden '{}'",
            expected_codec, out_probe.video_codec
        )));
    }

    let duration_diff_secs =
        validate_duration_tolerance(source_probe.duration_secs, out_probe.duration_secs)?;
    let (savings_bytes, savings_pct) = validate_size_guard(
        source_probe.file_size_bytes,
        out_probe.file_size_bytes,
        settings.min_savings_percent,
    )?;

    let expected_audio = expected_audio_streams(source_probe, settings);
    if out_probe.audio_streams.len() < expected_audio {
        return Err(AppError::SourceProtected(format!(
            "Das Ergebnis hat nur {} von {expected_audio} Tonspuren",
            out_probe.audio_streams.len()
        )));
    }
    ensure_reaches_source_end(
        ffprobe_bin,
        source_path,
        source_probe,
        encoded_path,
        &out_probe,
        nas_lock,
    )
    .await?;

    Ok(VerificationReport {
        output_size_bytes: out_probe.file_size_bytes,
        output_duration_secs: out_probe.duration_secs,
        duration_diff_secs,
        savings_bytes,
        savings_pct,
    })
}

/// Prüft vor dem Kodieren, ob Bitcrimp im Ordner der Quelldatei schreiben und löschen darf
/// (nur wenn Originale ersetzt werden). Sonst liefe das ganze Encoding umsonst und scheiterte
/// erst beim Ersetzen mit „Zugriff verweigert“, z. B. bei NAS-Ordnern mit Rechten 755.
pub fn ensure_source_dir_writable(source_path: &Path, settings: &AppSettings) -> Result<(), AppError> {
    if !replaces_originals(settings) {
        return Ok(());
    }
    let Some(dir) = source_path.parent() else {
        return Ok(());
    };
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let probe = dir.join(format!(".bitcrimp-schreibtest-{}-{nanos}.tmp", std::process::id()));
    let result = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .and_then(|file| {
            drop(file);
            std::fs::remove_file(&probe)
        });
    match result {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            let _ = std::fs::remove_file(&probe);
            Err(AppError::Internal(format!(
                "Kein Schreibrecht im Ordner '{}': Das Original kann dort nicht ersetzt werden. \
                 Ordnerrechte auf dem Server prüfen (die Freigabe-Benutzer brauchen Schreibrecht), \
                 dann „Fehlgeschlagene erneut versuchen“.",
                dir.display()
            )))
        }
        Err(e) => {
            let _ = std::fs::remove_file(&probe);
            Err(AppError::Io(e))
        }
    }
}

fn build_dry_run_target(source_path: &Path, settings: &AppSettings) -> Result<PathBuf, AppError> {
    let stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| AppError::InvalidConfig("Ungültiger Dateiname".to_string()))?;

    let target_dir = if !settings.dry_run_output_dir.trim().is_empty() {
        PathBuf::from(settings.dry_run_output_dir.trim())
    } else {
        source_path
            .parent()
            .ok_or_else(|| AppError::InvalidConfig("Kein Elternordner gefunden".to_string()))?
            .to_path_buf()
    };

    let codec_ext = settings.video_codec.as_str();
    let container_ext = settings.output_format.extension();
    let candidate = target_dir.join(format!("{stem}.{codec_ext}.{container_ext}"));
    // Vorhandene Dateien nie anfassen: Im Testmodus geht grundsätzlich nichts verloren.
    if !candidate.exists() {
        return Ok(candidate);
    }
    (2..1000)
        .map(|n| target_dir.join(format!("{stem}.{codec_ext} ({n}).{container_ext}")))
        .find(|p| !p.exists())
        .ok_or_else(|| name_conflict_error(&candidate))
}

/// Überträgt die verifizierte Datei sicher per NAS-I/O-Lock ans Ziel (Dry-Run oder Safe-Replace)
/// und meldet den Kopierfortschritt in Bytes.
///
/// Reihenfolge im Ersetzen-Modus:
/// 1. Kopie nach `<ordner>/<stem>_tmp_<id>.mkv` unter dem NAS-I/O-Lock.
/// 2. Vergleich der Dateigröße zwischen lokaler Ausgabe und NAS-Temp-Datei (kein Inhaltsvergleich:
///    Zurücklesen kostet Zeit und käme meist nur aus dem Windows-Zwischenspeicher).
/// 3. Quelle unverändert? Dann neue Datei auf ihren Namen setzen und erst danach das Original löschen.
pub async fn finalize_output_with_progress<F>(
    nas_lock: &NasIoLock,
    source_path: &Path,
    encoded_local_path: &Path,
    source_before: SourceFingerprint,
    job_id: &str,
    settings: &AppSettings,
    on_copy_progress: F,
) -> Result<FinalizeOutcome, AppError>
where
    F: Fn(u64, u64) + Send + 'static,
{
    let local_size = std::fs::metadata(encoded_local_path)?.len();
    let old_size_bytes = source_before.size;
    let short_id = short_job_id(job_id);

    let stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| AppError::InvalidConfig("Ungültiger Dateiname".to_string()))?;

    let container_ext = settings.output_format.extension();
    let is_dry_run = !replaces_originals(settings);
    let final_path = if is_dry_run {
        build_dry_run_target(source_path, settings)?
    } else {
        ensure_no_name_conflict(source_path, settings)?;
        replace_target_path(source_path, settings)?
    };

    let target_dir = final_path
        .parent()
        .ok_or_else(|| AppError::InvalidConfig("Kein Zielordner gefunden".to_string()))?
        .to_path_buf();
    let nas_tmp_path = target_dir.join(format!("{stem}_tmp_{short_id}.{container_ext}"));

    // 1. Sequenziell aufs NAS kopieren
    let copied_bytes = nas_lock
        .copy_to_nas_with_progress(
            encoded_local_path.to_path_buf(),
            nas_tmp_path.clone(),
            on_copy_progress,
        )
        .await?;

    if copied_bytes != local_size {
        let _ = std::fs::remove_file(&nas_tmp_path);
        return Err(AppError::Io(std::io::Error::other(format!(
            "NAS-Kopie unvollständig: erwartet {local_size} Bytes, kopiert {copied_bytes} Bytes"
        ))));
    }

    // 2. Größenvergleich & atomare Finalisierung unter NAS-Lock
    let source_owned = source_path.to_path_buf();
    let final_owned = final_path.clone();
    let tmp_owned = nas_tmp_path.clone();
    let backup_owned = backup_path(source_path, job_id)
        .ok_or_else(|| AppError::InvalidConfig("Ungültiger Dateiname".to_string()))?;

    nas_lock
        .run_exclusive(move || {
            let remote_size = match std::fs::metadata(&tmp_owned) {
                Ok(m) => m.len(),
                Err(err) => {
                    let _ = std::fs::remove_file(&tmp_owned);
                    return Err(AppError::Io(err));
                }
            };

            if remote_size != local_size {
                let _ = std::fs::remove_file(&tmp_owned);
                return Err(AppError::Internal(format!(
                    "Größenvergleich fehlgeschlagen: lokal {local_size} Bytes vs. NAS {remote_size} Bytes"
                )));
            }

            if is_dry_run {
                if let Err(err) = rename_no_replace(&tmp_owned, &final_owned) {
                    let _ = std::fs::remove_file(&tmp_owned);
                    return Err(AppError::Io(err));
                }
            } else {
                if !source_owned.exists() {
                    let _ = std::fs::remove_file(&tmp_owned);
                    return Err(AppError::NotFound(format!(
                        "Quelldatei '{}' verschwunden – Safe-Replace abgebrochen",
                        source_owned.display()
                    )));
                }

                if SourceFingerprint::read(&source_owned)? != source_before {
                    let _ = std::fs::remove_file(&tmp_owned);
                    return Err(source_changed_error(&source_owned));
                }

                swap_in_new_file(
                    &source_owned,
                    &tmp_owned,
                    &final_owned,
                    &backup_owned,
                    source_before,
                    local_size,
                )?;
            }

            Ok(())
        })
        .await?;

    let savings_bytes = old_size_bytes as i64 - local_size as i64;
    let savings_pct = if old_size_bytes > 0 {
        (savings_bytes as f64 / old_size_bytes as f64) * 100.0
    } else {
        0.0
    };

    Ok(FinalizeOutcome {
        status: if is_dry_run {
            HistoryStatus::DryRunSaved
        } else {
            HistoryStatus::Replaced
        },
        final_path,
        old_size_bytes,
        new_size_bytes: local_size,
        savings_bytes,
        savings_pct,
    })
}

/// Wrapper ohne Fortschritts-Callback für `finalize_output_with_progress`.
pub async fn finalize_output(
    nas_lock: &NasIoLock,
    source_path: &Path,
    encoded_local_path: &Path,
    source_before: SourceFingerprint,
    job_id: &str,
    settings: &AppSettings,
) -> Result<FinalizeOutcome, AppError> {
    finalize_output_with_progress(
        nas_lock,
        source_path,
        encoded_local_path,
        source_before,
        job_id,
        settings,
        |_, _| {},
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn fp(path: &Path) -> SourceFingerprint {
        SourceFingerprint::read(path).expect("Quelle lesbar")
    }

    fn replace_settings() -> AppSettings {
        AppSettings {
            dry_run: false,
            replace_originals: true,
            ..AppSettings::default()
        }
    }

    fn file_names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[tokio::test]
    async fn never_overwrites_another_file_with_the_target_name() {
        let nas = tempdir().unwrap();
        let local = tempdir().unwrap();
        let source = nas.path().join("Film.mp4");
        let other = nas.path().join("Film.mkv");
        let encoded = local.path().join("out.mkv");
        std::fs::write(&source, vec![1_u8; 4000]).unwrap();
        std::fs::write(&encoded, vec![2_u8; 1500]).unwrap();
        let settings = replace_settings();
        assert!(ensure_no_name_conflict(&source, &settings).is_ok());

        std::fs::write(&other, b"anderer Film").unwrap();
        assert!(matches!(
            ensure_no_name_conflict(&source, &settings),
            Err(AppError::SourceProtected(_))
        ));
        let res = finalize_output(&NasIoLock::new(), &source, &encoded, fp(&source), "job1", &settings).await;
        assert!(matches!(res, Err(AppError::SourceProtected(_))));
        // auch wenn die Datei erst während des Kopierens auftaucht
        let tmp = nas.path().join("Film_tmp_job1.mkv");
        std::fs::write(&tmp, b"neu").unwrap();
        let backup = backup_path(&source, "job1").unwrap();
        assert!(swap_in_new_file(&source, &tmp, &other, &backup, fp(&source), 3).is_err());

        assert_eq!(std::fs::read(&other).unwrap(), b"anderer Film");
        assert_eq!(file_names(nas.path()), ["Film.mkv", "Film.mp4"]);
    }

    #[tokio::test]
    async fn dry_run_never_overwrites_existing_files() {
        let nas = tempdir().unwrap();
        let local = tempdir().unwrap();
        let source = nas.path().join("film.mp4");
        let existing = nas.path().join("film.av1.mkv");
        let encoded = local.path().join("out.mkv");
        std::fs::write(&source, vec![1_u8; 4000]).unwrap();
        std::fs::write(&existing, b"echte Datei").unwrap();
        std::fs::write(&encoded, vec![2_u8; 1500]).unwrap();
        let out = finalize_output(&NasIoLock::new(), &source, &encoded, fp(&source), "job1", &AppSettings::default())
            .await
            .unwrap();
        assert_eq!(out.final_path, nas.path().join("film.av1 (2).mkv"));
        assert_eq!(std::fs::read(&existing).unwrap(), b"echte Datei");
    }

    #[tokio::test]
    async fn keeps_a_source_that_changed_during_encoding() {
        let nas = tempdir().unwrap();
        let local = tempdir().unwrap();
        let source = nas.path().join("folge.mkv");
        let encoded = local.path().join("out.mkv");
        std::fs::write(&source, vec![1_u8; 4000]).unwrap();
        std::fs::write(&encoded, vec![2_u8; 1500]).unwrap();
        let before = fp(&source);
        std::fs::write(&source, vec![9_u8; 6000]).unwrap();
        let res = finalize_output(&NasIoLock::new(), &source, &encoded, before, "job1", &replace_settings()).await;
        assert!(matches!(res, Err(AppError::SourceProtected(_))));
        assert_eq!(std::fs::read(&source).unwrap(), vec![9_u8; 6000]);
        assert_eq!(file_names(nas.path()), ["folge.mkv"]);
    }

    #[tokio::test]
    async fn treats_different_case_as_the_same_file() {
        let nas = tempdir().unwrap();
        let local = tempdir().unwrap();
        let source = nas.path().join("Film.MKV");
        let encoded = local.path().join("out.mkv");
        std::fs::write(&source, vec![1_u8; 4000]).unwrap();
        std::fs::write(&encoded, vec![2_u8; 1500]).unwrap();
        finalize_output(&NasIoLock::new(), &source, &encoded, fp(&source), "job1", &replace_settings())
            .await
            .unwrap();
        assert_eq!(file_names(nas.path()), ["Film.mkv"]);
        assert_eq!(std::fs::metadata(&source).unwrap().len(), 1500);
    }

    #[test]
    fn rolls_back_when_the_swap_fails() {
        let nas = tempdir().unwrap();
        let source = nas.path().join("film.mkv");
        std::fs::write(&source, b"original").unwrap();
        let backup = backup_path(&source, "job1").unwrap();
        // Temp-Datei fehlt: zweites Umbenennen scheitert, Original muss zurück an seinen Platz.
        let missing = nas.path().join("film_tmp_job1.mkv");
        assert!(swap_in_new_file(&source, &missing, &source, &backup, fp(&source), 3).is_err());
        assert_eq!(std::fs::read(&source).unwrap(), b"original");
        assert_eq!(file_names(nas.path()), ["film.mkv"]);

        // Original hat inzwischen eine andere Fassung: neue Datei weg, Original bleibt.
        let old = SourceFingerprint { size: 1, modified: None };
        std::fs::write(&missing, b"neu").unwrap();
        assert!(matches!(
            swap_in_new_file(&source, &missing, &source, &backup, old, 3),
            Err(AppError::SourceProtected(_))
        ));
        assert_eq!(std::fs::read(&source).unwrap(), b"original");
        assert_eq!(file_names(nas.path()), ["film.mkv"]);
    }

    /// Ein anderes Programm hält das Original offen, Umbenennen geht, Löschen nicht.
    #[cfg(windows)]
    #[test]
    fn keeps_the_original_when_it_cannot_be_deleted() {
        let nas = tempdir().unwrap();
        let source = nas.path().join("film.avi");
        let tmp = nas.path().join("film_tmp_job1.mkv");
        std::fs::write(&source, b"original").unwrap();
        std::fs::write(&tmp, b"neu").unwrap();
        let mut perm = std::fs::metadata(&source).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(&source, perm).unwrap();
        let before = fp(&source);
        // Neuere Rust-Versionen löschen auch schreibgeschützte Dateien: Beides ist in Ordnung,
        // solange genau eine vollständige Fassung übrig bleibt.
        let target = nas.path().join("film.mkv");
        let backup = backup_path(&source, "job1").unwrap();
        match swap_in_new_file(&source, &tmp, &target, &backup, before, 3) {
            Ok(()) => assert_eq!(file_names(nas.path()), ["film.mkv"]),
            Err(_) => assert_eq!(file_names(nas.path()), ["film.avi"]),
        }
    }

    #[test]
    fn rename_never_overwrites_even_with_long_paths() {
        let nas = tempdir().unwrap();
        let mut dir = nas.path().to_path_buf();
        for _ in 0..4 {
            dir.push("x".repeat(70));
        }
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.mkv"), dir.join("b.mkv"));
        std::fs::write(&a, b"a").unwrap();
        std::fs::write(&b, b"b").unwrap();
        let err = rename_no_replace(&a, &b).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&b).unwrap(), b"b");
        rename_no_replace(&a, &dir.join("c.mkv")).unwrap();
        assert!(!a.exists());
    }

    #[test]
    fn restores_the_original_after_a_crash() {
        let nas = tempdir().unwrap();
        let source = nas.path().join("film.mkv");
        let backup = backup_path(&source, "job1").unwrap();
        assert_eq!(original_path_of_backup(&backup), Some(source.clone()));
        assert_eq!(original_path_of_backup(Path::new("film_tmp_job1.mkv")), None);
        assert_eq!(original_path_of_backup(Path::new("Best_orig.mkv")), None);
        assert!(!recover_interrupted_replace(&source, "job1").unwrap());
        std::fs::write(&backup, b"original").unwrap();
        assert!(recover_interrupted_replace(&source, "job1").unwrap());
        assert_eq!(std::fs::read(&source).unwrap(), b"original");
        // Neu eingereiht, also andere Job-ID: trotzdem finden.
        std::fs::rename(&source, &backup).unwrap();
        assert!(recover_interrupted_replace(&source, "andere-id").unwrap());
        assert!(source.exists() && !backup.exists());
        // Beide vorhanden: nichts anfassen, melden.
        std::fs::write(&backup, b"original").unwrap();
        assert!(recover_interrupted_replace(&source, "job1").is_err());
        assert!(backup.exists() && source.exists());
    }

    #[test]
    fn duration_tolerance_rules() {
        assert!(validate_duration_tolerance(100.0, 96.0).is_ok()); // 4s <= 5s
        assert!(validate_duration_tolerance(1000.0, 975.0).is_ok()); // 25s <= 30s (3%)
        assert!(validate_duration_tolerance(100.0, 94.0).is_err()); // 6s > 5s
        assert!(validate_duration_tolerance(1000.0, 960.0).is_err()); // 40s > 30s
        assert!(validate_duration_tolerance(100.0, 0.0).is_err());
    }

    #[test]
    fn size_guard_rules() {
        let (saved, pct) = validate_size_guard(1000, 700, 12.0).expect("30% Ersparnis ok");
        assert_eq!(saved, 300);
        assert!((pct - 30.0).abs() < 0.001);

        assert!(matches!(
            validate_size_guard(1000, 1000, 10.0),
            Err(AppError::InsufficientSavings { actual_savings_pct, .. }) if actual_savings_pct.abs() < 1e-6
        ));
        assert!(matches!(
            validate_size_guard(1000, 1100, 10.0),
            Err(AppError::InsufficientSavings { actual_savings_pct, .. }) if (actual_savings_pct + 10.0).abs() < 1e-6
        ));
        assert!(matches!(
            validate_size_guard(1000, 950, 12.0),
            Err(AppError::InsufficientSavings { actual_savings_pct, min_savings_pct, .. })
                if (actual_savings_pct - 5.0).abs() < 1e-6 && (min_savings_pct - 12.0).abs() < 1e-6
        ));
        assert!(matches!(
            validate_size_guard(1000, 0, 10.0),
            Err(AppError::Internal(_))
        ));
    }

    #[tokio::test]
    async fn dry_run_preserves_original_and_writes_av1_mkv() {
        let nas_dir = tempdir().expect("NAS dir");
        let local_dir = tempdir().expect("Local dir");

        let source = nas_dir.path().join("film.mp4");
        std::fs::write(&source, vec![b'A'; 2000]).expect("Original schreiben");

        let encoded = local_dir.path().join("film.av1.mkv");
        std::fs::write(&encoded, vec![b'B'; 900]).expect("Encode schreiben");

        let settings = AppSettings::default(); // dry_run = true
        let lock = NasIoLock::new();

        let outcome = finalize_output(&lock, &source, &encoded, fp(&source), "abc12345", &settings)
            .await
            .expect("Dry-Run erfolgreich");

        assert_eq!(outcome.status, HistoryStatus::DryRunSaved);
        assert!(source.exists(), "Original muss im Testmodus erhalten bleiben");
        assert_eq!(outcome.final_path, nas_dir.path().join("film.av1.mkv"));
        assert!(outcome.final_path.exists());
        assert_eq!(std::fs::metadata(&outcome.final_path).unwrap().len(), 900);

        // Auch HEVC-Ziel nutzt passende .hevc.mkv-Endung im Dry-Run
        let mut hevc_settings = settings.clone();
        hevc_settings.video_codec = VideoCodec::Hevc;
        let hevc_out = finalize_output(&lock, &source, &encoded, fp(&source), "def67890", &hevc_settings)
            .await
            .expect("Dry-Run HEVC erfolgreich");
        assert_eq!(hevc_out.final_path, nas_dir.path().join("film.hevc.mkv"));

        // Und MP4-Zielformat nutzt .hevc.mp4
        hevc_settings.output_format = crate::models::OutputFormat::Mp4;
        let mp4_out = finalize_output(&lock, &source, &encoded, fp(&source), "ghi11111", &hevc_settings)
            .await
            .expect("Dry-Run MP4 erfolgreich");
        assert_eq!(mp4_out.final_path, nas_dir.path().join("film.hevc.mp4"));
    }

    #[tokio::test]
    async fn safe_replace_mp4_to_mkv_and_mkv_to_mkv() {
        let nas_dir = tempdir().expect("NAS dir");
        let local_dir = tempdir().expect("Local dir");
        let lock = NasIoLock::new();

        let mut settings = AppSettings::default();
        settings.dry_run = false;
        settings.replace_originals = true;

        // Fall 1: .mp4 -> .mkv
        let src_mp4 = nas_dir.path().join("serie_e01.mp4");
        std::fs::write(&src_mp4, vec![1_u8; 4000]).expect("MP4 schreiben");
        let enc_1 = local_dir.path().join("serie_e01.av1.mkv");
        std::fs::write(&enc_1, vec![2_u8; 1500]).expect("Encode 1");

        let out_1 = finalize_output(&lock, &src_mp4, &enc_1, fp(&src_mp4), "job11111", &settings)
            .await
            .expect("Replace mp4->mkv");
        assert_eq!(out_1.status, HistoryStatus::Replaced);
        assert!(!src_mp4.exists(), "Alte MP4 muss gelöscht sein");
        let expected_mkv_1 = nas_dir.path().join("serie_e01.mkv");
        assert!(expected_mkv_1.exists());
        assert_eq!(std::fs::metadata(&expected_mkv_1).unwrap().len(), 1500);

        // Fall 2: .mkv -> .mkv
        let src_mkv = nas_dir.path().join("film_alt.mkv");
        std::fs::write(&src_mkv, vec![3_u8; 5000]).expect("MKV schreiben");
        let enc_2 = local_dir.path().join("film_alt.av1.mkv");
        std::fs::write(&enc_2, vec![4_u8; 2100]).expect("Encode 2");

        let out_2 = finalize_output(&lock, &src_mkv, &enc_2, fp(&src_mkv), "job22222", &settings)
            .await
            .expect("Replace mkv->mkv");
        assert_eq!(out_2.status, HistoryStatus::Replaced);
        assert!(src_mkv.exists(), "Neue MKV trägt den Originalnamen");
        assert_eq!(std::fs::metadata(&src_mkv).unwrap().len(), 2100);

        // Fall 3: .mkv -> .mp4 im Ersetzen-Modus
        settings.output_format = crate::models::OutputFormat::Mp4;
        let src_3 = nas_dir.path().join("clip.mkv");
        std::fs::write(&src_3, vec![5_u8; 4000]).expect("MKV schreiben");
        let enc_3 = local_dir.path().join("clip.av1.mp4");
        std::fs::write(&enc_3, vec![6_u8; 1600]).expect("Encode 3");

        let out_3 = finalize_output(&lock, &src_3, &enc_3, fp(&src_3), "job33333", &settings)
            .await
            .expect("Replace mkv->mp4");
        assert_eq!(out_3.status, HistoryStatus::Replaced);
        assert!(!src_3.exists(), "Alte MKV muss gelöscht sein");
        let expected_mp4 = nas_dir.path().join("clip.mp4");
        assert!(expected_mp4.exists());
        assert_eq!(std::fs::metadata(&expected_mp4).unwrap().len(), 1600);
    }

    #[test]
    fn trim_args_cut_all_streams_at_video_length() {
        let args = build_trim_args(Path::new(r"C:\T\out.mkv"), Path::new(r"C:\T\trim_out.mkv"), 1568.068);
        assert!(args.windows(2).any(|w| w == ["-c", "copy"]));
        assert!(args.windows(2).any(|w| w == ["-map", "0"]));
        assert!(args.windows(2).any(|w| w == ["-t", "1568.568"]));
        assert!(!args.iter().any(|a| a == "-movflags"));
        let mp4 = build_trim_args(Path::new("out.mp4"), Path::new("trim_out.mp4"), 10.0);
        assert!(mp4.windows(2).any(|w| w == ["-movflags", "+faststart"]));
    }
}
