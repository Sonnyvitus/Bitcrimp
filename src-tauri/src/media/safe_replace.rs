use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::media::ffprobe::{ProbeResult, probe_file};
use crate::media::nas_lock::NasIoLock;
use crate::models::{AppSettings, HistoryStatus};

/// Maximale erlaubte Laufzeitabweichung: 3 % oder mindestens 5 Sekunden.
pub const MAX_DURATION_DRIFT_PCT: f64 = 0.03;
pub const MAX_DURATION_DRIFT_SECS: f64 = 5.0;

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
        return Err(AppError::Internal(format!(
            "Größenschutz ausgelöst: Ausgabe ({new_size} Bytes) ist nicht kleiner als Original ({old_size} Bytes)"
        )));
    }

    let savings_bytes = (old_size - new_size) as i64;
    let savings_pct = (savings_bytes as f64 / old_size as f64) * 100.0;
    if savings_pct + 1e-6 < min_savings_pct {
        return Err(AppError::Internal(format!(
            "Größenschutz ausgelöst: Ersparnis {savings_pct:.2}% liegt unter dem Minimum von {min_savings_pct:.2}%"
        )));
    }

    Ok((savings_bytes, savings_pct))
}

/// Prüft die fertige lokale Datei per `ffprobe` (Videostream, Laufzeittoleranz, Größenschutz).
pub async fn verify_encoded_file(
    ffprobe_bin: &Path,
    source_probe: &ProbeResult,
    encoded_path: &Path,
    min_savings_pct: f64,
) -> Result<VerificationReport, AppError> {
    let out_probe = probe_file(ffprobe_bin, encoded_path).await?;
    if out_probe.video_codec != "av1" {
        return Err(AppError::Internal(format!(
            "Verifizierung fehlgeschlagen: Erwarteter Codec 'av1', gefunden '{}'",
            out_probe.video_codec
        )));
    }

    let duration_diff_secs =
        validate_duration_tolerance(source_probe.duration_secs, out_probe.duration_secs)?;
    let (savings_bytes, savings_pct) = validate_size_guard(
        source_probe.file_size_bytes,
        out_probe.file_size_bytes,
        min_savings_pct,
    )?;

    Ok(VerificationReport {
        output_size_bytes: out_probe.file_size_bytes,
        output_duration_secs: out_probe.duration_secs,
        duration_diff_secs,
        savings_bytes,
        savings_pct,
    })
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

    let candidate = target_dir.join(format!("{stem}.av1.mkv"));
    if candidate == source_path {
        Ok(target_dir.join(format!("{stem}.bitcrimp.av1.mkv")))
    } else {
        Ok(candidate)
    }
}

/// Überträgt die verifizierte Datei sicher per NAS-I/O-Lock ans Ziel (Dry-Run oder Safe-Replace)
/// und meldet den Kopierfortschritt in Bytes.
///
/// Reihenfolge im Ersetzen-Modus:
/// 1. Kopie nach `<ordner>/<stem>_tmp_<id>.mkv` unter dem NAS-I/O-Lock.
/// 2. Exakter Byte-Größenvergleich zwischen lokaler Ausgabe und NAS-Temp-Datei.
/// 3. Erst nach bestandenem Vergleich: Original löschen und Temp-Datei final umbenennen.
pub async fn finalize_output_with_progress<F>(
    nas_lock: &NasIoLock,
    source_path: &Path,
    encoded_local_path: &Path,
    old_size_bytes: u64,
    job_id: &str,
    settings: &AppSettings,
    on_copy_progress: F,
) -> Result<FinalizeOutcome, AppError>
where
    F: Fn(u64, u64) + Send + 'static,
{
    let local_size = std::fs::metadata(encoded_local_path)?.len();
    let short_id: String = job_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect();
    let short_id = if short_id.is_empty() {
        "tmp".to_string()
    } else {
        short_id
    };

    let stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| AppError::InvalidConfig("Ungültiger Dateiname".to_string()))?;

    let is_dry_run = settings.dry_run || !settings.replace_originals;
    let final_path = if is_dry_run {
        build_dry_run_target(source_path, settings)?
    } else {
        let parent = source_path
            .parent()
            .ok_or_else(|| AppError::InvalidConfig("Kein Elternordner gefunden".to_string()))?;
        parent.join(format!("{stem}.mkv"))
    };

    let target_dir = final_path
        .parent()
        .ok_or_else(|| AppError::InvalidConfig("Kein Zielordner gefunden".to_string()))?
        .to_path_buf();
    let nas_tmp_path = target_dir.join(format!("{stem}_tmp_{short_id}.mkv"));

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

    // 2. Exakter Byte-Größenvergleich & atomare Finalisierung unter NAS-Lock
    let source_owned = source_path.to_path_buf();
    let final_owned = final_path.clone();
    let tmp_owned = nas_tmp_path.clone();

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
                    "Exakter Byte-Vergleich fehlgeschlagen: lokal {local_size} Bytes vs. NAS {remote_size} Bytes"
                )));
            }

            if is_dry_run {
                if final_owned.exists() {
                    let _ = std::fs::remove_file(&final_owned);
                }
                if let Err(err) = std::fs::rename(&tmp_owned, &final_owned) {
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

                // Erst Original löschen, wenn Temp-Datei auf dem NAS bytegenau verifiziert wurde
                if let Err(err) = std::fs::remove_file(&source_owned) {
                    let _ = std::fs::remove_file(&tmp_owned);
                    return Err(AppError::Io(err));
                }

                if let Err(err) = std::fs::rename(&tmp_owned, &final_owned) {
                    return Err(AppError::Internal(format!(
                        "Original wurde entfernt, aber Umbenennen von '{}' nach '{}' fehlgeschlagen: {err}",
                        tmp_owned.display(),
                        final_owned.display()
                    )));
                }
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
    old_size_bytes: u64,
    job_id: &str,
    settings: &AppSettings,
) -> Result<FinalizeOutcome, AppError> {
    finalize_output_with_progress(
        nas_lock,
        source_path,
        encoded_local_path,
        old_size_bytes,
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

        assert!(validate_size_guard(1000, 1000, 10.0).is_err());
        assert!(validate_size_guard(1000, 1100, 10.0).is_err());
        assert!(validate_size_guard(1000, 950, 12.0).is_err());
        assert!(validate_size_guard(1000, 0, 10.0).is_err());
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

        let outcome = finalize_output(&lock, &source, &encoded, 2000, "abc12345", &settings)
            .await
            .expect("Dry-Run erfolgreich");

        assert_eq!(outcome.status, HistoryStatus::DryRunSaved);
        assert!(source.exists(), "Original muss im Testmodus erhalten bleiben");
        assert_eq!(outcome.final_path, nas_dir.path().join("film.av1.mkv"));
        assert!(outcome.final_path.exists());
        assert_eq!(std::fs::metadata(&outcome.final_path).unwrap().len(), 900);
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

        let out_1 = finalize_output(&lock, &src_mp4, &enc_1, 4000, "job11111", &settings)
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

        let out_2 = finalize_output(&lock, &src_mkv, &enc_2, 5000, "job22222", &settings)
            .await
            .expect("Replace mkv->mkv");
        assert_eq!(out_2.status, HistoryStatus::Replaced);
        assert!(src_mkv.exists(), "Neue MKV trägt den Originalnamen");
        assert_eq!(std::fs::metadata(&src_mkv).unwrap().len(), 2100);
    }
}
