//! Filmkorn-Synthese (AV1 Film Grain Synthesis) nach dem Encode.
//!
//! NVENC glättet feines Korn und Hautstruktur weg. Bitcrimp misst an kurzen Ausschnitten mit
//! `grav1synth diff`, wie viel Korn im Original fehlt, und schreibt eine Korn-Beschreibung
//! (nur Helligkeit) in den fertigen AV1-Stream (`grav1synth apply`). Der Player legt das Korn
//! beim Abspielen wieder darüber; die Bilddaten bleiben unverändert, die Datei wächst um ~1–2 %.
//!
//! Alles hier ist „best effort“: Jeder Fehler lässt das Encode ohne Korn weiterlaufen.

use std::path::{Path, PathBuf};

use crate::error::AppError;
use crate::media::ffprobe::ProbeResult;
use crate::media::tools::{app_tools_dir, silent_command};
use crate::models::{AppSettings, VideoCodec};

/// Unterordner im Werkzeug-Verzeichnis (eigene DLLs, getrennt von ffmpeg.exe).
pub const GRAIN_TOOL_DIR: &str = "grav1synth";
pub const GRAIN_TOOL_EXE: &str = "grav1synth.exe";
/// ffmpeg-9.x-Bibliotheken, gegen die grav1synth gebaut ist.
pub const GRAIN_TOOL_DLLS: [&str; 4] = [
    "avcodec-63.dll",
    "avformat-63.dll",
    "avutil-61.dll",
    "swresample-7.dll",
];

/// Länge eines Mess-Ausschnitts in Sekunden.
const SAMPLE_SECS: f64 = 1.5;
/// Darunter passen Original und Encode im Ausschnitt nicht zusammen (versetzte Bilder).
const MIN_ALIGNED_PSNR: f64 = 30.0;
const DEFAULT_SEED: u32 = 7391;

pub fn grain_tool_dir() -> PathBuf {
    app_tools_dir().join(GRAIN_TOOL_DIR)
}

pub fn grain_tool_path() -> PathBuf {
    grain_tool_dir().join(GRAIN_TOOL_EXE)
}

pub fn is_grain_tool_installed() -> bool {
    let dir = grain_tool_dir();
    dir.join(GRAIN_TOOL_EXE).is_file() && GRAIN_TOOL_DLLS.iter().all(|d| dir.join(d).is_file())
}

/// Ob für diesen Job Filmkorn eingetragen werden soll (ohne Werkzeug-Prüfung).
pub fn grain_applicable(
    settings: &AppSettings,
    codec: VideoCodec,
    probe: &ProbeResult,
    interlaced: bool,
) -> Result<(), &'static str> {
    if !settings.restore_film_grain {
        return Err("aus");
    }
    if codec != VideoCodec::Av1 {
        return Err("nur bei AV1");
    }
    if probe.is_hdr {
        return Err("HDR-Video");
    }
    if interlaced {
        // Der Vergleich mit dem deinterlacten Encode würde Kammeffekte als Korn messen.
        return Err("Halbbild-Video");
    }
    if probe.duration_secs < 6.0 {
        return Err("zu kurz");
    }
    Ok(())
}

/// Startzeiten der Mess-Ausschnitte.
pub fn sample_starts(duration_secs: f64) -> Vec<f64> {
    if duration_secs < 6.0 {
        return Vec::new();
    }
    let fractions: &[f64] = if duration_secs < 30.0 { &[0.5] } else { &[0.35, 0.65] };
    fractions
        .iter()
        .map(|f| (duration_secs * f - SAMPLE_SECS / 2.0).max(0.0))
        .collect()
}

/// Ein Eintrag (`E …` plus Parameterzeilen) einer grav1synth-Korn-Tabelle.
#[derive(Debug, Clone, PartialEq)]
pub struct GrainEntry {
    pub seed: u32,
    pub apply: bool,
    /// Parameterzeilen ohne führende Leerzeichen (`p …`, `sY …`, `sCb …`, …).
    pub lines: Vec<String>,
}

impl GrainEntry {
    fn line(&self, tag: &str) -> Option<&str> {
        self.lines
            .iter()
            .map(String::as_str)
            .find(|l| l.split_whitespace().next() == Some(tag))
    }

    /// Mittlere Korn-Stärke der Helligkeit (Mittel der sY-Stützwerte), 0 = kein Korn.
    pub fn luma_strength(&self) -> f64 {
        if !self.apply {
            return 0.0;
        }
        let Some(sy) = self.line("sY") else { return 0.0 };
        let nums: Vec<f64> = sy
            .split_whitespace()
            .skip(1)
            .filter_map(|v| v.parse().ok())
            .collect();
        let Some((&count, pts)) = nums.split_first() else { return 0.0 };
        let count = count as usize;
        if count == 0 || pts.len() < count * 2 {
            return 0.0;
        }
        let ys: Vec<f64> = pts.chunks(2).take(count).map(|p| p[1]).collect();
        ys.iter().sum::<f64>() / ys.len() as f64
    }
}

/// Liest eine `filmgrn1`-Tabelle.
pub fn parse_grain_table(raw: &str) -> Vec<GrainEntry> {
    let mut entries = Vec::new();
    let mut current: Option<GrainEntry> = None;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed == "filmgrn1" {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("E ") {
            if let Some(e) = current.take() {
                entries.push(e);
            }
            let f: Vec<&str> = rest.split_whitespace().collect();
            current = Some(GrainEntry {
                apply: f.get(2).is_some_and(|v| *v == "1"),
                seed: f.get(3).and_then(|v| v.parse().ok()).unwrap_or(0),
                lines: Vec::new(),
            });
        } else if let Some(e) = current.as_mut() {
            e.lines.push(trimmed.to_string());
        }
    }
    if let Some(e) = current {
        entries.push(e);
    }
    entries
}

/// Wählt den Eintrag mit der mittleren Korn-Stärke (robust gegen Ausreißer einzelner Szenen).
pub fn pick_median_entry(entries: &[GrainEntry]) -> Option<&GrainEntry> {
    let mut usable: Vec<&GrainEntry> = entries
        .iter()
        .filter(|e| ["p", "sY", "cY", "cCb", "cCr"].iter().all(|t| e.line(t).is_some()))
        .collect();
    if usable.is_empty() {
        return None;
    }
    usable.sort_by(|a, b| a.luma_strength().total_cmp(&b.luma_strength()));
    let median = usable[usable.len() / 2];
    (median.luma_strength() > 0.0).then_some(median)
}

/// Baut eine Tabelle mit einem Eintrag für die ganze Laufzeit, Korn nur auf der Helligkeit
/// (Farbkorn kostet ~3,5 % statt ~1,3 % Größe und bringt sichtbar kaum etwas).
pub fn build_luma_only_table(entry: &GrainEntry) -> Option<String> {
    let mut p: Vec<String> = entry
        .line("p")?
        .split_whitespace()
        .skip(1)
        .map(str::to_string)
        .collect();
    if p.len() != 12 {
        return None;
    }
    p[4] = "0".to_string(); // chroma_scaling_from_luma aus, sonst bekäme Farbe doch Korn
    let seed = if entry.seed == 0 { DEFAULT_SEED } else { entry.seed };
    Some(format!(
        "filmgrn1\nE 0 9223372036854775807 1 {seed} 1\n\tp {}\n\t{}\n\tsCb 0\n\tsCr 0\n\t{}\n\t{}\n\t{}\n",
        p.join(" "),
        entry.line("sY")?,
        entry.line("cY")?,
        entry.line("cCb")?,
        entry.line("cCr")?,
    ))
}

/// Liest `average:` aus der PSNR-Ausgabe von ffmpeg (`inf` = identisch).
pub fn parse_psnr_average(stderr: &str) -> Option<f64> {
    let tail = stderr.rsplit("average:").next()?;
    let value = tail.split_whitespace().next()?;
    if value == "inf" {
        Some(f64::INFINITY)
    } else {
        value.parse().ok()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum GrainOutcome {
    Applied { luma_strength: f64 },
    Skipped(String),
}

async fn run(program: &Path, args: &[String]) -> Result<std::process::Output, AppError> {
    let out = silent_command(program)
        .args(args)
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| AppError::Internal(format!("{} nicht startbar: {e}", program.display())))?;
    if out.status.success() {
        Ok(out)
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("");
        Err(AppError::Internal(format!(
            "{} fehlgeschlagen: {last}",
            program.file_name().map(|f| f.to_string_lossy()).unwrap_or_default()
        )))
    }
}

fn s(v: impl AsRef<std::ffi::OsStr>) -> String {
    v.as_ref().to_string_lossy().into_owned()
}

async fn extract_clip(ffmpeg: &Path, input: &Path, start: f64, out: &Path) -> Result<(), AppError> {
    let args = vec![
        s("-hide_banner"), s("-nostdin"), s("-loglevel"), s("error"), s("-y"),
        s("-ss"), format!("{start:.3}"),
        s("-i"), s(input),
        s("-t"), format!("{SAMPLE_SECS}"),
        s("-map"), s("0:v:0"), s("-an"), s("-sn"), s("-dn"),
        s("-fps_mode"), s("passthrough"),
        s("-c:v"), s("ffv1"), s("-pix_fmt"), s("yuv420p10le"),
        s(out),
    ];
    run(ffmpeg, &args).await.map(|_| ())
}

async fn clip_psnr(ffmpeg: &Path, a: &Path, b: &Path) -> Result<f64, AppError> {
    let args = vec![
        s("-hide_banner"), s("-nostdin"),
        s("-i"), s(a), s("-i"), s(b),
        s("-lavfi"), s("[0:v][1:v]psnr"), s("-f"), s("null"), s("-"),
    ];
    let out = run(ffmpeg, &args).await?;
    parse_psnr_average(&String::from_utf8_lossy(&out.stderr))
        .ok_or_else(|| AppError::Internal("PSNR nicht lesbar".to_string()))
}

async fn count_streams(ffprobe: &Path, file: &Path) -> Result<usize, AppError> {
    let args = vec![
        s("-v"), s("error"), s("-show_entries"), s("stream=index"),
        s("-of"), s("csv=p=0"), s(file),
    ];
    let out = run(ffprobe, &args).await?;
    Ok(String::from_utf8_lossy(&out.stdout).lines().filter(|l| !l.trim().is_empty()).count())
}

/// Misst das fehlende Korn und trägt es in `encoded` ein (ersetzt die Datei an Ort und Stelle).
pub async fn restore_film_grain(
    ffmpeg: &Path,
    ffprobe: &Path,
    source: &Path,
    encoded: &Path,
    probe: &ProbeResult,
) -> Result<GrainOutcome, AppError> {
    if !is_grain_tool_installed() {
        return Ok(GrainOutcome::Skipped("Filmkorn-Werkzeug fehlt".to_string()));
    }
    let tool = grain_tool_path();
    let work = encoded
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir)
        .join("grain");
    std::fs::create_dir_all(&work)?;
    let result = measure_and_apply(ffmpeg, ffprobe, &tool, source, encoded, probe, &work).await;
    let _ = std::fs::remove_dir_all(&work);
    result
}

async fn measure_and_apply(
    ffmpeg: &Path,
    ffprobe: &Path,
    tool: &Path,
    source: &Path,
    encoded: &Path,
    probe: &ProbeResult,
    work: &Path,
) -> Result<GrainOutcome, AppError> {
    let mut entries = Vec::new();
    for (i, start) in sample_starts(probe.duration_secs).into_iter().enumerate() {
        let src_clip = work.join(format!("src_{i}.mkv"));
        let enc_clip = work.join(format!("enc_{i}.mkv"));
        extract_clip(ffmpeg, source, start, &src_clip).await?;
        extract_clip(ffmpeg, encoded, start, &enc_clip).await?;
        let psnr = clip_psnr(ffmpeg, &src_clip, &enc_clip).await?;
        if psnr < MIN_ALIGNED_PSNR {
            tracing::warn!("Filmkorn: Ausschnitt bei {start:.1}s versetzt (PSNR {psnr:.1}), übersprungen");
            continue;
        }
        let table = work.join(format!("t_{i}.tbl"));
        let args = vec![s("diff"), s(&src_clip), s(&enc_clip), s("-o"), s(&table), s("-y")];
        run(tool, &args).await?;
        entries.extend(parse_grain_table(&std::fs::read_to_string(&table)?));
    }
    if entries.is_empty() {
        return Ok(GrainOutcome::Skipped("keine verwertbare Messung".to_string()));
    }
    let Some(entry) = pick_median_entry(&entries) else {
        return Ok(GrainOutcome::Skipped("kein Korn gemessen".to_string()));
    };
    let luma_strength = entry.luma_strength();
    let Some(table_text) = build_luma_only_table(entry) else {
        return Ok(GrainOutcome::Skipped("Korn-Tabelle unvollständig".to_string()));
    };
    let table = work.join("luma.tbl");
    std::fs::write(&table, table_text)?;

    let file_name = encoded.file_name().map(s).unwrap_or_else(|| "out.mkv".to_string());
    let with_grain = encoded.with_file_name(format!("grain.{file_name}"));
    let args = vec![s("apply"), s(encoded), s("-o"), s(&with_grain), s("-g"), s(&table), s("-y")];
    if let Err(e) = run(tool, &args).await {
        let _ = std::fs::remove_file(&with_grain);
        return Err(e);
    }

    // grav1synth übernimmt nur Video-, Ton- und Untertitelspuren: Anhänge (z. B. Schriften)
    // gingen verloren. Dann lieber ohne Korn.
    let before = count_streams(ffprobe, encoded).await?;
    let after = count_streams(ffprobe, &with_grain).await.unwrap_or(0);
    let size_before = std::fs::metadata(encoded)?.len();
    let size_after = std::fs::metadata(&with_grain).map(|m| m.len()).unwrap_or(0);
    if after != before || size_after < size_before {
        let _ = std::fs::remove_file(&with_grain);
        return Ok(GrainOutcome::Skipped(format!(
            "Ergebnis unvollständig ({after} statt {before} Spuren)"
        )));
    }

    let backup = encoded.with_file_name(format!("nograin.{file_name}"));
    std::fs::rename(encoded, &backup)?;
    if let Err(e) = std::fs::rename(&with_grain, encoded) {
        let _ = std::fs::rename(&backup, encoded);
        let _ = std::fs::remove_file(&with_grain);
        return Err(e.into());
    }
    let _ = std::fs::remove_file(&backup);
    Ok(GrainOutcome::Applied { luma_strength })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "filmgrn1
E 0 166833324 1 10956 1
\tp 3 7 0 11 1 1 128 192 256 128 192 256
\tsY 2  0 30 255 40
\tsCb 1 0 27
\tsCr 1 0 36
\tcY 1 2 3
\tcCb 1 2 3 4
\tcCr 1 2 3 5
E 166833324 333666648 1 0 1
\tp 3 7 0 11 0 1 128 192 256 128 192 256
\tsY 2  0 10 255 10
\tsCb 0
\tsCr 0
\tcY 1 2 3
\tcCb 1 2 3 4
\tcCr 1 2 3 5
E 333666648 9223372036854775807 0 0 1
";

    #[test]
    fn parses_entries_and_strength() {
        let e = parse_grain_table(TABLE);
        assert_eq!(e.len(), 3);
        assert_eq!(e[0].seed, 10956);
        assert!((e[0].luma_strength() - 35.0).abs() < 1e-9);
        assert!((e[1].luma_strength() - 10.0).abs() < 1e-9);
        assert_eq!(e[2].luma_strength(), 0.0);
    }

    #[test]
    fn picks_median_and_builds_luma_only_table() {
        let e = parse_grain_table(TABLE);
        let mut three = e[..2].to_vec();
        three.push(e[0].clone());
        let median = pick_median_entry(&three).expect("Median");
        assert_eq!(median.seed, 10956);
        let table = build_luma_only_table(median).expect("Tabelle");
        assert!(table.starts_with("filmgrn1\nE 0 9223372036854775807 1 10956 1\n"));
        assert!(table.contains("\tp 3 7 0 11 0 1 128"), "Farbe-aus-Helligkeit muss aus sein");
        assert!(table.contains("\tsCb 0\n\tsCr 0\n"));
        assert!(table.contains("\tcCb 1 2 3 4\n"));
        // Seed 0 wird ersetzt
        let t2 = build_luma_only_table(&e[1]).expect("Tabelle");
        assert!(t2.contains(&format!(" 1 {DEFAULT_SEED} 1\n")));
    }

    #[test]
    fn no_grain_when_median_is_empty() {
        let e = parse_grain_table("filmgrn1\nE 0 10 0 0 1\n");
        assert!(pick_median_entry(&e).is_none());
    }

    #[test]
    fn sample_points_depend_on_length() {
        assert!(sample_starts(4.0).is_empty());
        assert_eq!(sample_starts(20.0), vec![9.25]);
        let long = sample_starts(1000.0);
        assert_eq!(long.len(), 2);
        assert!((long[0] - 349.25).abs() < 1e-9);
    }

    /// Live-Test mit echten Dateien: `BITCRIMP_GRAIN_SRC` (Original) und `BITCRIMP_GRAIN_ENC`
    /// (AV1-Encode, wird verändert). `cargo test --release live_restore -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_restore_film_grain() {
        let (Ok(src), Ok(enc)) = (std::env::var("BITCRIMP_GRAIN_SRC"), std::env::var("BITCRIMP_GRAIN_ENC")) else {
            return;
        };
        let tools = app_tools_dir();
        let ffmpeg = tools.join("ffmpeg.exe");
        let ffprobe = tools.join("ffprobe.exe");
        let probe = crate::media::ffprobe::probe_file(&ffprobe, Path::new(&src)).await.expect("Probe");
        let started = std::time::Instant::now();
        let out = restore_film_grain(&ffmpeg, &ffprobe, Path::new(&src), Path::new(&enc), &probe).await;
        println!("Ergebnis: {out:?} nach {:.1} s", started.elapsed().as_secs_f64());
    }

    /// Live-Test des Downloads (braucht das Vorab-Release `tools-grav1synth`).
    #[tokio::test]
    #[ignore]
    async fn live_download_grain_tool() {
        let res = crate::media::tools::download_official_tool("grav1synth").await;
        println!("Download: {res:?}");
        assert!(res.is_ok());
        assert!(is_grain_tool_installed());
    }

    #[test]
    fn reads_psnr_average() {
        let line = "[Parsed_psnr_0 @ 0] PSNR y:40.1 u:45.0 v:46.0 average:41.234567 min:30 max:50";
        assert!((parse_psnr_average(line).unwrap() - 41.234567).abs() < 1e-9);
        assert_eq!(parse_psnr_average("average:inf min:inf"), Some(f64::INFINITY));
        assert_eq!(parse_psnr_average("nichts"), None);
    }
}
