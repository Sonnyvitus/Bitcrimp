//! Prüft vor dem Ersetzen, ob das fertige Video wirklich bis zum Ende der Quelle reicht.
//!
//! Bricht beim Umpacken das Lesen der Quelle ab (NAS kurz weg), endet `ffmpeg` trotzdem mit
//! Exit-Code 0, und das Ergebnis ist einfach kürzer. Die Laufzeittoleranz (3 %, mindestens 5 s)
//! ist nötig, weil alte Container ihre Laufzeit oft falsch angeben, verdeckt aber genau diesen
//! Fall. Darum zählt hier nicht die Angabe im Kopf, sondern ob die Quelle hinter dem Ende der
//! Ausgabe noch Bilder enthält. Die Quelle wird nur bei einem Verdacht angefasst.

use std::path::Path;
use std::time::Duration;

use crate::error::AppError;
use crate::media::ffprobe::ProbeResult;
use crate::media::nas_lock::NasIoLock;
use crate::media::tools::silent_command;

/// So viel darf das Bild am Ende kürzer sein als die Quelle, ohne dass nachgesehen wird.
pub const MAX_MISSING_END_SECS: f64 = 2.0;

/// Fenster am Ende der Ausgabe, in dem das letzte Bild gesucht wird.
const TAIL_WINDOW_SECS: f64 = 30.0;

/// Letzter Zeitstempel in der `ffprobe`-Ausgabe (`pts,dts` je Zeile, einzelne Werte können fehlen).
fn last_packet_time(csv: &str) -> Option<f64> {
    csv.lines()
        .filter_map(|line| {
            line.split(',')
                .filter_map(|v| v.trim().parse::<f64>().ok())
                .find(|v| v.is_finite())
        })
        .reduce(f64::max)
}

/// Großzügig, weil manche alten Dateien ganz gelesen werden müssen. Ohne Grenze hielte ein
/// hängendes NAS alle anderen Jobs auf.
const FFPROBE_TIMEOUT: Duration = Duration::from_secs(20 * 60);

async fn run_ffprobe(ffprobe_bin: &Path, path: &Path, args: &[&str]) -> Result<String, AppError> {
    let run = silent_command(ffprobe_bin)
        .args(["-v", "error"])
        .args(args)
        .args(["-of", "csv=p=0"])
        .arg(path)
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(FFPROBE_TIMEOUT, run).await.map_err(|_| {
        AppError::Internal(format!("ffprobe antwortet nicht: '{}'", path.display()))
    })??;
    let stderr = String::from_utf8_lossy(&output.stderr).to_ascii_lowercase();
    // Bricht das Lesen ab, endet auch ffprobe mit Exit-Code 0 und liefert nur den Anfang.
    if stderr.contains("i/o error") || stderr.contains("input/output error") {
        return Err(AppError::Io(std::io::Error::other(format!(
            "Lesefehler bei '{}'",
            path.display()
        ))));
    }
    if !output.status.success() {
        if crate::media::tools::is_os_termination_exit_status(output.status) {
            return Err(AppError::Cancelled);
        }
        return Err(AppError::Internal(format!(
            "ffprobe konnte das Ende von '{}' nicht lesen: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Zeitpunkt des letzten Bildes ab `from_secs` (absolute Zeit im Container).
async fn last_video_time(
    ffprobe_bin: &Path,
    path: &Path,
    stream_index: usize,
    from_secs: Option<f64>,
) -> Result<Option<f64>, AppError> {
    let stream = stream_index.to_string();
    let mut args = vec!["-select_streams", &stream, "-show_entries", "packet=pts_time,dts_time"];
    let interval = from_secs.map(|s| format!("{:.3}%", s.max(0.0)));
    if let Some(ref interval) = interval {
        args.extend(["-read_intervals", interval]);
    }
    Ok(last_packet_time(&run_ffprobe(ffprobe_bin, path, &args).await?))
}

/// Startzeit des Containers. `ffmpeg` zieht sie beim Kodieren ab (MPEG beginnt oft bei 0,5 oder 1,4 s).
async fn container_start(ffprobe_bin: &Path, path: &Path) -> Result<f64, AppError> {
    let raw = run_ffprobe(ffprobe_bin, path, &["-show_entries", "format=start_time"]).await?;
    Ok(raw.trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(0.0))
}

/// Meldet einen Fehler, wenn die Quelle hinter dem letzten Bild der Ausgabe noch weitergeht.
pub async fn ensure_reaches_source_end(
    ffprobe_bin: &Path,
    source_path: &Path,
    source_probe: &ProbeResult,
    output_path: &Path,
    output_probe: &ProbeResult,
    nas_lock: &NasIoLock,
) -> Result<(), AppError> {
    let out_index = output_probe.video_stream_index;
    let tail_from = output_probe.duration_secs - TAIL_WINDOW_SECS;
    let mut out_end = last_video_time(ffprobe_bin, output_path, out_index, Some(tail_from)).await?;
    if out_end.is_none() {
        out_end = last_video_time(ffprobe_bin, output_path, out_index, None).await?;
    }
    let Some(out_end) = out_end else {
        return Err(AppError::Internal(
            "Verifizierung fehlgeschlagen: Ausgabedatei enthält keine Bilder".to_string(),
        ));
    };
    // Fehlt die Laufzeit im Kopf der Quelle (0), sagt der Vergleich nichts: immer nachsehen.
    let claimed = source_probe.duration_secs;
    if claimed > 0.0 && claimed - out_end <= MAX_MISSING_END_SECS {
        return Ok(());
    }

    let _guard = nas_lock.acquire().await;
    let start = container_start(ffprobe_bin, source_path).await?;
    let source_index = source_probe.video_stream_index;
    let tail = last_video_time(ffprobe_bin, source_path, source_index, Some(out_end + start)).await;
    let source_end = match tail {
        Ok(Some(end)) if end - start >= out_end - MAX_MISSING_END_SECS => Some(end),
        // Manche alten Dateien lassen sich nicht anspringen: dann einmal ganz durchlesen.
        Ok(_) | Err(AppError::Internal(_)) => {
            last_video_time(ffprobe_bin, source_path, source_index, None).await?
        }
        Err(err) => return Err(err),
    }
    .map(|end| end - start);
    match source_end {
        Some(end) if end - out_end > MAX_MISSING_END_SECS => {
            Err(AppError::SourceProtected(format!(
                "Das Ergebnis ist unvollständig: Das Bild endet bei {out_end:.1} s, die Quelle \
                 geht bis {end:.1} s. Vermutlich brach das Lesen der Quelle ab. Erneut versuchen."
            )))
        }
        // Im Zweifel bleibt das Original.
        None => Err(AppError::SourceProtected(
            "Das Ende der Quelle ließ sich nicht prüfen".to_string(),
        )),
        Some(end) if out_end - end > MAX_MISSING_END_SECS => {
            Err(AppError::SourceProtected(format!(
                "Das Ende der Quelle ließ sich nicht prüfen (lesbar bis {end:.1} s, Ergebnis geht \
                 bis {out_end:.1} s)"
            )))
        }
        _ => {
            tracing::info!(
                "'{}': Laufzeitangabe {:.1}s stimmt nicht, das Bild endet wirklich bei {:.1}s",
                source_path.display(),
                source_probe.duration_secs,
                out_end
            );
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_last_packet_time_despite_missing_values_and_reordering() {
        assert_eq!(last_packet_time("1.0,0.9\r\n3.0,1.0\r\n2.0,1.1\r\n"), Some(3.0));
        assert_eq!(last_packet_time("N/A,4.5\nN/A,5.5\n"), Some(5.5));
        assert_eq!(last_packet_time("N/A,N/A\n\n"), None);
        assert_eq!(last_packet_time(""), None);
    }

    /// Umgepackte Datei ist kürzer als die Quelle, obwohl `ffmpeg` Erfolg gemeldet hat.
    #[tokio::test]
    #[ignore = "braucht ffmpeg und ffprobe im PATH"]
    async fn finds_missing_end_but_accepts_wrong_header_duration() {
        let ffmpeg = crate::media::tools::resolve_binary("", "ffmpeg").expect("ffmpeg");
        let ffprobe = crate::media::tools::resolve_binary("", "ffprobe").expect("ffprobe");
        let dir = tempfile::tempdir().unwrap();
        let lock = NasIoLock::new();
        let run = |args: &[&str], out: &Path| {
            let ok = std::process::Command::new(&ffmpeg)
                .args(["-v", "error", "-y"])
                .args(args)
                .arg(out)
                .status()
                .unwrap()
                .success();
            assert!(ok, "{}", out.display());
        };
        for ext in ["mkv", "mp4", "avi", "mpg", "ts", "wmv"] {
            let source = dir.path().join(format!("src.{ext}"));
            let input = "testsrc2=s=320x240:r=25:d=40";
            run(&["-f", "lavfi", "-i", input, "-c:v", "mpeg2video", "-g", "25"], &source);
            let probe = crate::media::ffprobe::probe_file(&ffprobe, &source).await.unwrap();
            let src = source.to_string_lossy().into_owned();

            let full = dir.path().join("full.mkv");
            run(&["-i", &src, "-c:v", "libx264"], &full);
            let full_probe = crate::media::ffprobe::probe_file(&ffprobe, &full).await.unwrap();
            ensure_reaches_source_end(&ffprobe, &source, &probe, &full, &full_probe, &lock)
                .await
                .unwrap_or_else(|e| panic!("{ext}: {e}"));
            // Kopf der Quelle verspricht 6 s mehr, als Bilder da sind: kein Fehler.
            let mut wrong = probe.clone();
            wrong.duration_secs += 6.0;
            ensure_reaches_source_end(&ffprobe, &source, &wrong, &full, &full_probe, &lock)
                .await
                .unwrap_or_else(|e| panic!("{ext} (falsche Laufzeit): {e}"));

            // Ohne Laufzeitangabe wird das echte Ende gelesen.
            wrong.duration_secs = 0.0;
            ensure_reaches_source_end(&ffprobe, &source, &wrong, &full, &full_probe, &lock)
                .await
                .unwrap_or_else(|e| panic!("{ext} (ohne Laufzeit): {e}"));

            let short = dir.path().join("short.mkv");
            run(&["-i", &src, "-t", "36", "-c:v", "libx264"], &short);
            let short_probe = crate::media::ffprobe::probe_file(&ffprobe, &short).await.unwrap();
            for claimed in [&probe, &wrong] {
                let res = ensure_reaches_source_end(
                    &ffprobe, &source, claimed, &short, &short_probe, &lock,
                )
                .await;
                assert!(matches!(res, Err(AppError::SourceProtected(_))), "{ext}: {res:?}");
            }
        }
    }
}
