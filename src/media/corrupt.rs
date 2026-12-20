//! Optionale Funktion „Defekte Videos löschen“.
//!
//! Gelöscht wird nur eine Quelldatei, die nach einer eigenen, frischen Prüfung eindeutig
//! unlesbar ist. Jede Bedingung unten muss erfüllt sein, sonst bleibt die Datei liegen:
//!
//! | Prüfung | Schützt vor |
//! |---|---|
//! | Laufwerk erreichbar, Pfad ist eine Datei | NAS-Aussetzer, Ordner |
//! | Älter als 24 Stunden | Downloads/Kopien, die gerade noch laufen |
//! | `ffprobe` scheitert mit Defekt-Merkmal | Zugriffsfehler werden nie als Defekt gezählt |
//! | `ffmpeg` kann die Datei ebenfalls nicht öffnen | zweite, unabhängige Meinung |
//! | Größe und Änderungszeit blieben während der Prüfung gleich | Datei wird gerade beschrieben |

use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::media::ffprobe::{is_corrupt_media_stderr, starts_with_only_zero_bytes};
use crate::media::tools::{is_os_termination_exit_status, is_storage_root_available, silent_command};

/// Mindestalter einer Datei, bevor sie als defekt gelöscht werden darf.
pub const MIN_AGE_FOR_DELETE: Duration = Duration::from_secs(24 * 3600);

/// Höchstdauer je Prüf-Aufruf. Eine defekte Datei scheitert sofort; läuft es länger,
/// liest ffmpeg offenbar echte Daten, und die Datei wird nicht angefasst.
const CHECK_TIMEOUT: Duration = Duration::from_secs(60);

/// Prüft `path` unabhängig vom vorherigen Fehler erneut.
///
/// `Ok(grund)`: Datei ist eindeutig unlesbar und darf gelöscht werden.
/// `Err(grund)`: nicht löschen (Grund für den Verlauf).
pub async fn confirm_unplayable(ffprobe: &Path, ffmpeg: &Path, path: &Path) -> Result<String, String> {
    if !is_storage_root_available(path) {
        return Err("Laufwerk nicht erreichbar".to_string());
    }
    let before = file_fingerprint(path).ok_or("Datei nicht lesbar oder keine normale Datei")?;
    let age = SystemTime::now().duration_since(before.1).unwrap_or(Duration::ZERO);
    if age < MIN_AGE_FOR_DELETE {
        return Err(
            "Datei ist jünger als 24 Stunden (läuft vielleicht noch ein Download oder eine Kopie)"
                .to_string(),
        );
    }

    let mut probe = silent_command(ffprobe);
    probe.args(["-v", "error", "-show_format"]).arg(path).kill_on_drop(true);
    let probe_stderr = run_expect_failure(probe, "ffprobe").await?;

    let mut decode = silent_command(ffmpeg);
    decode
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(path)
        .args(["-t", "5", "-f", "null", "-"])
        .kill_on_drop(true);
    run_expect_failure(decode, "ffmpeg").await?;

    if file_fingerprint(path) != Some(before) {
        return Err("Datei hat sich während der Prüfung verändert".to_string());
    }

    let first_line = probe_stderr
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("unlesbar")
        .to_string();
    if starts_with_only_zero_bytes(path) {
        Ok(format!("{first_line} (Dateianfang nur Nullbytes)"))
    } else {
        Ok(first_line)
    }
}

/// Startet `cmd` und erwartet, dass er mit einem Defekt-Merkmal scheitert.
/// Gibt bei Erfolg die Fehlerausgabe zurück.
async fn run_expect_failure(mut cmd: tokio::process::Command, label: &str) -> Result<String, String> {
    let output = match tokio::time::timeout(CHECK_TIMEOUT, cmd.output()).await {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => return Err(format!("{label} nicht startbar: {e}")),
        Err(_) => return Err(format!("{label} liest die Datei noch nach 60 s")),
    };
    if output.status.success() {
        return Err(format!("{label} kann die Datei lesen"));
    }
    if is_os_termination_exit_status(output.status) {
        return Err(format!("{label} wurde vom System beendet"));
    }
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if !is_corrupt_media_stderr(&stderr) {
        return Err(format!("{label}-Fehler ist kein eindeutiger Defekt"));
    }
    Ok(stderr)
}

/// Größe und Änderungszeit; `None`, wenn es keine normale Datei ist.
fn file_fingerprint(path: &Path) -> Option<(u64, SystemTime)> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    Some((meta.len(), meta.modified().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn refuses_young_and_missing_files() {
        let dir = tempfile::tempdir().unwrap();
        let fresh = dir.path().join("fresh.mp4");
        std::fs::write(&fresh, vec![0u8; 4096]).unwrap();
        // Werkzeuge werden gar nicht erst gestartet: Altersprüfung greift vorher.
        let bogus = Path::new("does-not-exist.exe");
        let err = confirm_unplayable(bogus, bogus, &fresh).await.unwrap_err();
        assert!(err.contains("24 Stunden"), "{err}");

        let err = confirm_unplayable(bogus, bogus, &dir.path().join("missing.mp4"))
            .await
            .unwrap_err();
        assert!(err.contains("nicht lesbar"), "{err}");

        let err = confirm_unplayable(bogus, bogus, dir.path()).await.unwrap_err();
        assert!(err.contains("nicht lesbar"), "{err}");
    }

    /// Echte Prüfung mit ffprobe/ffmpeg aus dem PATH: Nullbyte-Datei gilt als defekt.
    #[tokio::test]
    #[ignore = "braucht ffprobe und ffmpeg im PATH"]
    async fn confirms_zero_filled_file_with_real_tools() {
        let ffprobe = crate::media::tools::resolve_binary("", "ffprobe").expect("ffprobe");
        let ffmpeg = crate::media::tools::resolve_binary("", "ffmpeg").expect("ffmpeg");
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("zeros.mp4");
        std::fs::write(&file, vec![0u8; 256 * 1024]).unwrap();
        let old = SystemTime::now() - Duration::from_secs(2 * 24 * 3600);
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let reason = confirm_unplayable(&ffprobe, &ffmpeg, &file).await.expect("defekt");
        assert!(reason.contains("Nullbytes"), "{reason}");
    }
}
