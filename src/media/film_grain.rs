//! Filmkorn-Synthese (AV1 Film Grain Synthesis) nach dem Encode.
//!
//! NVENC glättet feines Korn und Hautstruktur weg. Bitcrimp misst an 2–8 über das Video
//! verteilten Ausschnitten mit `grav1synth diff`, wie viel Korn im Original fehlt (gewichtet
//! nach Szenenlänge, Ausreißer wie Abspann oder Schwarzbild fallen heraus), und schreibt eine Korn-Beschreibung
//! (nur Helligkeit) in den fertigen AV1-Stream (`grav1synth apply`). Der Player legt das Korn
//! beim Abspielen wieder darüber; die Bilddaten bleiben unverändert, die Datei wächst um ~1–2 %.
//!
//! Quellen in schlechter Qualität (kleine Auflösung, stark komprimiertes SD/HD) bekommen kein
//! Korn: Dort wären Blockartefakte und Kompressionsrauschen gemessen und dann noch verstärkt worden.
//!
//! Alles hier ist „best effort“: Jeder Fehler lässt das Encode ohne Korn weiterlaufen.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::sync::Semaphore;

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
const SAMPLE_SECS: f64 = 2.0;
/// Zeitbasis der Korn-Tabellen (aomenc/grav1synth: 10 MHz).
const TICKS_PER_SEC: f64 = 10_000_000.0;
/// Messbereich: Vorspann und Abspann (erste/letzte 10 %) werden ausgelassen.
const SAMPLE_RANGE: (f64, f64) = (0.10, 0.90);
/// Unter dieser Bildgröße (640×360) ist „Korn“ praktisch immer Kompressionsrauschen.
const MIN_GRAIN_PIXELS: i64 = 640 * 360;
/// Mindest-Datenrate in Bit pro Bildpunkt und Bild, umgerechnet auf H.264-Effizienz.
/// SD (unter 1280×720) braucht mehr Reserve, weil alte Encoder dort sichtbar blocken.
const MIN_BPP_SD: f64 = 0.15;
const MIN_BPP_HD: f64 = 0.05;
/// Darunter passen Original und Encode im Ausschnitt nicht zusammen (versetzte Bilder).
const MIN_ALIGNED_PSNR: f64 = 30.0;
const DEFAULT_SEED: u32 = 7391;
/// So viele Stellen werden höchstens gleichzeitig gemessen, über alle Jobs zusammen.
/// `grav1synth diff` nutzt nur einen Kern und ist mit Abstand der langsamste Schritt.
const MAX_PARALLEL_CLIPS: usize = 4;
static CLIP_SLOTS: Semaphore = Semaphore::const_new(MAX_PARALLEL_CLIPS);
/// So viele Zugriffe auf einen Ausschnitt im RAM sind gleichzeitig möglich.
#[cfg(windows)]
const PIPE_READERS: usize = 4;
/// So viel Arbeitsspeicher bleibt für alles andere frei.
const RAM_RESERVE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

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
    if let Some(why) = low_quality_source(probe) {
        return Err(why);
    }
    Ok(())
}

/// Wie viel Bitrate ein Codec im Vergleich zu H.264 für dieselbe Qualität braucht
/// (Faktor > 1 = effizienter). Unbekannte Codecs gelten vorsichtig als alt.
fn codec_efficiency(codec: &str) -> f64 {
    match codec.to_ascii_lowercase().as_str() {
        "av1" | "libdav1d" | "libaom-av1" => 1.8,
        "hevc" | "h265" | "vp9" => 1.5,
        "h264" | "avc" | "avc1" | "vc1" | "wmv3" => 1.0,
        "mpeg4" | "msmpeg4v3" | "msmpeg4v2" | "msmpeg4" | "wmv2" | "wmv1" | "vp8" | "divx"
        | "xvid" => 0.6,
        _ => 0.5, // mpeg2video, mpeg1video, h263, flv1, rv*, vp6 …
    }
}

/// Geschätzte Video-Datenrate: Gesamtrate (oder Dateigröße / Laufzeit) minus bekannte Tonspuren.
fn estimated_video_bitrate(probe: &ProbeResult) -> Option<f64> {
    let total = probe.bitrate.filter(|b| *b > 0).map(|b| b as f64).or_else(|| {
        (probe.duration_secs > 0.0 && probe.file_size_bytes > 0)
            .then(|| probe.file_size_bytes as f64 * 8.0 / probe.duration_secs)
    })?;
    let audio: f64 = probe
        .audio_streams
        .iter()
        .filter_map(|a| a.bitrate)
        .filter(|b| *b > 0)
        .map(|b| b as f64)
        .sum();
    let video = total - audio;
    // Unplausibel (Ton größer als alles): lieber die Gesamtrate nehmen.
    Some(if video > total * 0.2 { video } else { total })
}

/// Datenrate in Bit pro Bildpunkt und Bild, umgerechnet auf H.264-Effizienz.
pub fn h264_equivalent_bpp(probe: &ProbeResult) -> Option<f64> {
    let pixels = i64::from(probe.width.max(0)) * i64::from(probe.height.max(0));
    let fps = probe.fps.filter(|f| f.is_finite() && *f > 1.0)?;
    if pixels == 0 {
        return None;
    }
    let bitrate = estimated_video_bitrate(probe)?;
    Some(bitrate / (pixels as f64 * fps) * codec_efficiency(&probe.video_codec))
}

/// Schutz: Quellen, deren Rauschen eher Kompressionsfehler als echtes Filmkorn ist.
pub fn low_quality_source(probe: &ProbeResult) -> Option<&'static str> {
    let pixels = i64::from(probe.width.max(0)) * i64::from(probe.height.max(0));
    if pixels > 0 && pixels < MIN_GRAIN_PIXELS {
        return Some("Quelle zu niedrige Qualität (sehr kleine Auflösung)");
    }
    let is_sd = probe.width < 1280 && probe.height < 720;
    let min_bpp = if is_sd { MIN_BPP_SD } else { MIN_BPP_HD };
    match h264_equivalent_bpp(probe) {
        Some(bpp) if bpp < min_bpp => Some(if is_sd {
            "Quelle zu niedrige Qualität (SD, stark komprimiert)"
        } else {
            "Quelle zu niedrige Qualität (stark komprimiert)"
        }),
        // Ohne Bitrate kein sicheres Urteil: bei SD lieber kein Korn.
        None if is_sd => Some("Quelle zu niedrige Qualität (SD, Bitrate unbekannt)"),
        _ => None,
    }
}

/// Anzahl der Mess-Ausschnitte nach Laufzeit: mehr Stellen bei längeren Videos,
/// damit einzelne Szenen (dunkel, unscharf, Überblendung) das Ergebnis nicht bestimmen.
pub fn sample_count(duration_secs: f64) -> usize {
    match duration_secs {
        d if d < 6.0 => 0,
        d if d < 30.0 => 2,
        d if d < 300.0 => 4,
        d if d < 1800.0 => 6,
        _ => 8,
    }
}

/// Startzeiten der Mess-Ausschnitte: gleichmäßig verteilt zwischen 10 % und 90 % der Laufzeit.
pub fn sample_starts(duration_secs: f64) -> Vec<f64> {
    let n = sample_count(duration_secs);
    let (from, to) = SAMPLE_RANGE;
    (0..n)
        .map(|i| {
            let f = from + (to - from) * (i as f64 + 0.5) / n as f64;
            (duration_secs * f - SAMPLE_SECS / 2.0).max(0.0)
        })
        .collect()
}

/// Ein Eintrag (`E …` plus Parameterzeilen) einer grav1synth-Korn-Tabelle.
#[derive(Debug, Clone, PartialEq)]
pub struct GrainEntry {
    /// Gültigkeitsbereich im Ausschnitt (10-MHz-Ticks; Ende oft `i64::MAX` = „bis Schluss“).
    pub start: u64,
    pub end: u64,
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
                start: f.first().and_then(|v| v.parse().ok()).unwrap_or(0),
                end: f.get(1).and_then(|v| v.parse().ok()).unwrap_or(u64::MAX),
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

impl GrainEntry {
    fn is_complete(&self) -> bool {
        ["p", "sY", "cY", "cCb", "cCr"].iter().all(|t| self.line(t).is_some())
    }

    /// Wie viele Sekunden des Ausschnitts dieser Eintrag abdeckt (mind. ein kleiner Rest,
    /// damit kaputte Zeitangaben einen Eintrag nicht ganz verschwinden lassen).
    fn covered_secs(&self, clip_secs: f64) -> f64 {
        let clip_ticks = clip_secs * TICKS_PER_SEC;
        let start = (self.start as f64).min(clip_ticks);
        let end = (self.end as f64).min(clip_ticks);
        ((end - start) / TICKS_PER_SEC).max(0.04)
    }
}

/// Ein gemessener Eintrag mit seinem Gewicht (abgedeckte Sekunden).
#[derive(Debug, Clone, PartialEq)]
pub struct WeightedEntry {
    pub entry: GrainEntry,
    pub weight: f64,
}

/// Versieht die Einträge eines Ausschnitts mit ihrer Dauer als Gewicht.
pub fn weigh_clip_entries(entries: Vec<GrainEntry>, clip_secs: f64) -> Vec<WeightedEntry> {
    entries
        .into_iter()
        .map(|entry| {
            let weight = entry.covered_secs(clip_secs);
            WeightedEntry { entry, weight }
        })
        .collect()
}

/// Wählt den Eintrag für das ganze Video:
/// 1. Hat mindestens die Hälfte der gemessenen Zeit Korn? Sonst kein Korn.
/// 2. Unter den körnigen Szenen den nach Dauer gewichteten Median der Stärke –
///    dunkle oder sehr ruhige Szenen ohne messbares Korn drücken den Wert so nicht.
pub fn pick_weighted_median(samples: &[WeightedEntry]) -> Option<&GrainEntry> {
    let usable: Vec<&WeightedEntry> = samples.iter().filter(|w| w.entry.is_complete()).collect();
    let total: f64 = usable.iter().map(|w| w.weight).sum();
    if total <= 0.0 {
        return None;
    }
    let mut grainy: Vec<&WeightedEntry> = usable
        .into_iter()
        .filter(|w| w.entry.luma_strength() > 0.0)
        .collect();
    let grainy_total: f64 = grainy.iter().map(|w| w.weight).sum();
    if grainy_total < total / 2.0 {
        return None;
    }
    grainy.sort_by(|a, b| a.entry.luma_strength().total_cmp(&b.entry.luma_strength()));
    let half = grainy_total / 2.0;
    let mut acc = 0.0;
    for w in &grainy {
        acc += w.weight;
        if acc >= half {
            return Some(&w.entry);
        }
    }
    grainy.last().map(|w| &w.entry)
}

/// So viele Ausschnitte müssen verwertbar sein, damit das Ergebnis als sicher gilt.
pub fn min_usable_samples(planned: usize) -> usize {
    planned.div_ceil(2).max(1)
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

/// Ein verlustfreier Ausschnitt, den `ffmpeg` und `grav1synth` über `path` lesen.
struct Clip {
    path: PathBuf,
    /// Liegt der Ausschnitt im RAM, reicht dieser Task ihn über eine Named Pipe weiter.
    server: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for Clip {
    fn drop(&mut self) {
        match self.server.take() {
            Some(server) => server.abort(),
            None => {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }
}

/// Stellt `data` unter einem Pipe-Namen bereit. Jedes Öffnen liefert den Ausschnitt von vorn,
/// weil `grav1synth` das Original zweimal öffnet.
#[cfg(windows)]
fn serve_from_ram(data: Vec<u8>) -> std::io::Result<Clip> {
    use tokio::io::AsyncWriteExt;
    use tokio::net::windows::named_pipe::ServerOptions;

    let name = format!(r"\\.\pipe\bitcrimp_grain_{}", uuid::Uuid::new_v4().simple());
    let path = PathBuf::from(&name);
    let open = move |first: bool| {
        ServerOptions::new()
            .first_pipe_instance(first)
            .access_inbound(false)
            .access_outbound(true)
            .out_buffer_size(1024 * 1024)
            .create(&name)
    };
    // Alle Zugänge sofort anlegen: Ist gerade keiner frei, scheitert das Öffnen.
    let mut pipes = Vec::with_capacity(PIPE_READERS);
    for i in 0..PIPE_READERS {
        pipes.push(open(i == 0)?);
    }
    let data = Arc::new(data);
    let server = tokio::spawn(async move {
        // Endet mit dem Task, damit nach dem Messen kein RAM belegt bleibt.
        let mut readers = tokio::task::JoinSet::new();
        for mut pipe in pipes {
            let (data, open) = (Arc::clone(&data), open.clone());
            readers.spawn(async move {
                while pipe.connect().await.is_ok() {
                    // Hört der Leser früher auf, ist das kein Fehler.
                    let _ = pipe.write_all(&data).await;
                    let _ = pipe.flush().await;
                    match open(false) {
                        Ok(next) => pipe = next,
                        Err(_) => break,
                    }
                }
            });
        }
        while readers.join_next().await.is_some() {}
    });
    Ok(Clip { path, server: Some(server) })
}

#[cfg(not(windows))]
fn serve_from_ram(_data: Vec<u8>) -> std::io::Result<Clip> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// Obergrenze für den RAM-Bedarf einer Messstelle: beide Ausschnitte unkomprimiert (10 Bit, 4:2:0).
fn clip_pair_ram_bytes(probe: &ProbeResult) -> u64 {
    let pixels = u64::try_from(probe.width).unwrap_or(0) * u64::try_from(probe.height).unwrap_or(0);
    let frames = (probe.fps.unwrap_or(30.0).clamp(1.0, 120.0) * SAMPLE_SECS).ceil() as u64;
    pixels * 3 * frames * 2
}

/// Schneidet einen Ausschnitt in den RAM oder, wenn `file` angegeben ist, in diese Datei.
async fn extract_clip(
    ffmpeg: &Path,
    input: &Path,
    start: f64,
    file: Option<PathBuf>,
) -> Result<Clip, AppError> {
    let mut args = vec![
        s("-hide_banner"), s("-nostdin"), s("-loglevel"), s("error"), s("-y"),
        s("-ss"), format!("{start:.3}"),
        s("-i"), s(input),
        s("-t"), format!("{SAMPLE_SECS}"),
        s("-map"), s("0:v:0"), s("-an"), s("-sn"), s("-dn"),
    ];
    args.extend(crate::media::tools::frame_timing_args());
    args.extend([
        s("-c:v"), s("ffv1"), s("-pix_fmt"), s("yuv420p10le"),
        s("-f"), s("matroska"),
    ]);
    if let Some(path) = file {
        args.push(s(&path));
        // Vor dem Schreiben anlegen: So wird auch ein halber Ausschnitt wieder gelöscht.
        let clip = Clip { path, server: None };
        run(ffmpeg, &args).await?;
        return Ok(clip);
    }
    args.push(s("pipe:1"));
    let out = run(ffmpeg, &args).await?;
    Ok(serve_from_ram(out.stdout)?)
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

/// Misst einen Ausschnitt. `None` = Bilder von Original und Encode passen nicht zusammen.
#[allow(clippy::too_many_arguments)]
async fn measure_clip(
    ffmpeg: &Path,
    tool: &Path,
    source: &Path,
    encoded: &Path,
    start: f64,
    i: usize,
    work: &Path,
    ram_needed: u64,
) -> Result<Option<Vec<GrainEntry>>, AppError> {
    let _slot = CLIP_SLOTS
        .acquire()
        .await
        .map_err(|_| AppError::Internal("Filmkorn-Messung beendet".to_string()))?;
    // Bei 4K sind das einige hundert MB je Stelle: in den RAM, auf die Platte nur zur Not. Für
    // alle Plätze rechnen, weil die anderen Messungen ihren Speicher vielleicht noch belegen.
    let in_ram = cfg!(windows)
        && crate::media::ram_crf::query_available_ram_bytes()
            > RAM_RESERVE_BYTES + ram_needed * MAX_PARALLEL_CLIPS as u64;
    let file = |name: &str| (!in_ram).then(|| work.join(format!("{name}_{i}.mkv")));

    let (src_clip, enc_clip) = tokio::try_join!(
        extract_clip(ffmpeg, source, start, file("src")),
        extract_clip(ffmpeg, encoded, start, file("enc")),
    )?;
    let psnr = clip_psnr(ffmpeg, &src_clip.path, &enc_clip.path).await?;
    if psnr < MIN_ALIGNED_PSNR {
        tracing::warn!("Filmkorn: Ausschnitt bei {start:.1}s versetzt (PSNR {psnr:.1}), übersprungen");
        return Ok(None);
    }
    let table = work.join(format!("t_{i}.tbl"));
    let args = vec![s("diff"), s(&src_clip.path), s(&enc_clip.path), s("-o"), s(&table), s("-y")];
    run(tool, &args).await?;
    Ok(Some(parse_grain_table(&std::fs::read_to_string(&table)?)))
}

/// Misst alle Stellen, mehrere gleichzeitig. Die Reihenfolge der Ergebnisse bleibt wie `starts`.
async fn measure_clips(
    ffmpeg: &Path,
    tool: &Path,
    source: &Path,
    encoded: &Path,
    starts: &[f64],
    work: &Path,
    ram_needed: u64,
) -> Vec<Result<Option<Vec<GrainEntry>>, AppError>> {
    let mut tasks = tokio::task::JoinSet::new();
    for (i, start) in starts.iter().copied().enumerate() {
        let [ffmpeg, tool, source, encoded, work] =
            [ffmpeg, tool, source, encoded, work].map(Path::to_path_buf);
        tasks.spawn(async move {
            let result =
                measure_clip(&ffmpeg, &tool, &source, &encoded, start, i, &work, ram_needed).await;
            (i, result)
        });
    }
    let mut results: Vec<_> = starts
        .iter()
        .map(|_| Err(AppError::Internal("Messung abgebrochen".to_string())))
        .collect();
    while let Some(done) = tasks.join_next().await {
        if let Ok((i, result)) = done {
            results[i] = result;
        }
    }
    results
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
    let starts = sample_starts(probe.duration_secs);
    let mut samples: Vec<WeightedEntry> = Vec::new();
    let mut usable_clips = 0_usize;
    let ram_needed = clip_pair_ram_bytes(probe);
    let results = measure_clips(ffmpeg, tool, source, encoded, &starts, work, ram_needed).await;
    for (start, result) in starts.iter().zip(results) {
        // Ein einzelner kaputter Ausschnitt soll die Messung nicht abbrechen.
        match result {
            Ok(Some(entries)) => {
                usable_clips += 1;
                samples.extend(weigh_clip_entries(entries, SAMPLE_SECS));
            }
            Ok(None) => {}
            Err(e) => tracing::warn!("Filmkorn: Ausschnitt bei {start:.1}s nicht messbar ({e})"),
        }
    }
    let needed = min_usable_samples(starts.len());
    if usable_clips < needed {
        return Ok(GrainOutcome::Skipped(format!(
            "zu wenige verwertbare Messstellen ({usable_clips} von {}, nötig {needed})",
            starts.len()
        )));
    }
    let Some(entry) = pick_weighted_median(&samples) else {
        return Ok(GrainOutcome::Skipped("kein durchgehendes Korn gemessen".to_string()));
    };
    tracing::info!(
        "Filmkorn: {usable_clips} von {} Messstellen verwertbar, Stärke {:.1}",
        starts.len(),
        entry.luma_strength()
    );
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

    fn weighted(e: &GrainEntry, weight: f64) -> WeightedEntry {
        WeightedEntry { entry: e.clone(), weight }
    }

    #[test]
    fn picks_weighted_median_and_builds_luma_only_table() {
        let e = parse_grain_table(TABLE);
        // kurze schwache Szenen, lange starke Szene → starke gewinnt
        let samples = vec![weighted(&e[1], 0.3), weighted(&e[0], 1.7), weighted(&e[1], 0.2)];
        let median = pick_weighted_median(&samples).expect("Median");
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
    fn grainless_scenes_do_not_lower_strength_but_can_veto() {
        let e = parse_grain_table(TABLE);
        let mut empty = e[0].clone();
        empty.apply = false; // z. B. Schwarzbild: kein Korn messbar
        // 40 % ohne Korn: Stärke kommt nur aus den körnigen Szenen (35 statt 10)
        let samples = vec![weighted(&empty, 0.8), weighted(&e[0], 0.7), weighted(&e[1], 0.5)];
        assert_eq!(pick_weighted_median(&samples).map(|x| x.seed), Some(10956));
        // überwiegend ohne Korn: lieber gar kein Korn
        let mostly_clean = vec![weighted(&empty, 1.5), weighted(&e[0], 0.5)];
        assert!(pick_weighted_median(&mostly_clean).is_none());
    }

    #[test]
    fn entry_weight_follows_covered_time() {
        let e = parse_grain_table(TABLE);
        let w = weigh_clip_entries(e, 2.0);
        // E 0 … 166833324 reicht über den 2-s-Ausschnitt hinaus → 2 s
        assert!((w[0].weight - 2.0).abs() < 1e-9);
        // beginnt nach dem Ausschnitt → Mindestgewicht
        assert!((w[1].weight - 0.04).abs() < 1e-9);
        let clip = parse_grain_table("filmgrn1\nE 0 5000000 1 1 1\nE 5000000 9223372036854775807 1 2 1\n");
        let w = weigh_clip_entries(clip, 2.0);
        assert!((w[0].weight - 0.5).abs() < 1e-9);
        assert!((w[1].weight - 1.5).abs() < 1e-9);
    }

    #[test]
    fn needs_half_of_the_samples() {
        assert_eq!(min_usable_samples(8), 4);
        assert_eq!(min_usable_samples(4), 2);
        assert_eq!(min_usable_samples(2), 1);
        assert_eq!(min_usable_samples(0), 1);
    }

    #[test]
    fn no_grain_when_median_is_empty() {
        let e = parse_grain_table("filmgrn1\nE 0 10 0 0 1\n");
        assert!(pick_weighted_median(&weigh_clip_entries(e, 2.0)).is_none());
    }

    #[test]
    fn sample_points_spread_over_the_video() {
        assert!(sample_starts(4.0).is_empty());
        assert_eq!(sample_starts(20.0).len(), 2);
        assert_eq!(sample_starts(120.0).len(), 4);
        assert_eq!(sample_starts(1200.0).len(), 6);
        let long = sample_starts(6000.0);
        assert_eq!(long.len(), 8);
        // erste Stelle nach dem Vorspann, letzte vor dem Abspann, aufsteigend
        assert!(long[0] > 6000.0 * 0.10);
        assert!(long[7] + SAMPLE_SECS < 6000.0 * 0.90);
        assert!(long.windows(2).all(|w| w[1] - w[0] > SAMPLE_SECS));
        // kurze Videos: Ausschnitte überlappen nicht
        let short = sample_starts(6.0);
        assert!(short[1] - short[0] >= SAMPLE_SECS);
    }

    fn probe(w: i32, h: i32, codec: &str, bitrate: Option<i64>, fps: f64) -> ProbeResult {
        ProbeResult {
            path: String::new(),
            file_size_bytes: 0,
            duration_secs: 3600.0,
            bitrate,
            width: w,
            height: h,
            video_stream_index: 0,
            has_attached_pic: false,
            video_codec: codec.to_string(),
            pix_fmt: Some("yuv420p".to_string()),
            fps: Some(fps),
            audio_streams: Vec::new(),
            subtitle_count: 0,
            subtitle_streams: Vec::new(),
            has_bitmap_subtitles: false,
            is_hdr: false,
            color_primaries: None,
            color_transfer: None,
            color_space: None,
            format_name: None,
            trim_to_secs: None,
            has_attachments: false,
            dolby_vision_profile: None,
        }
    }

    #[test]
    fn low_quality_sources_get_no_grain() {
        // Winziges Video
        assert!(low_quality_source(&probe(320, 240, "h264", Some(2_000_000), 25.0)).is_some());
        // Typischer Xvid-Rip 640×480 mit 1 Mbit/s → blockig
        assert!(low_quality_source(&probe(640, 480, "mpeg4", Some(1_000_000), 25.0)).is_some());
        // DVD (MPEG-2, 720×576, 6 Mbit/s) ist sauber genug
        assert!(low_quality_source(&probe(720, 576, "mpeg2video", Some(6_000_000), 25.0)).is_none());
        // SD ohne Bitrate: lieber kein Korn
        let mut unknown = probe(720, 576, "h264", None, 25.0);
        unknown.file_size_bytes = 0;
        assert!(low_quality_source(&unknown).is_some());
        // Dateigröße ersetzt fehlende Bitrate: 2,7 GB / 1 h ≈ 6 Mbit/s
        unknown.file_size_bytes = 2_700_000_000;
        assert!(low_quality_source(&unknown).is_none());
        // 1080p-Web-Download mit 8 Mbit/s H.264: in Ordnung
        assert!(low_quality_source(&probe(1920, 1080, "h264", Some(8_000_000), 23.976)).is_none());
        // 1080p mit 1,5 Mbit/s H.264: zu stark komprimiert
        assert!(low_quality_source(&probe(1920, 1080, "h264", Some(1_500_000), 23.976)).is_some());
        // dieselbe Rate in HEVC ist ~1,5× wertvoller, aber immer noch knapp darunter
        assert!(low_quality_source(&probe(1920, 1080, "hevc", Some(1_500_000), 23.976)).is_some());
        assert!(low_quality_source(&probe(1920, 1080, "hevc", Some(3_000_000), 23.976)).is_none());
    }

    #[test]
    fn audio_bitrate_is_subtracted() {
        let mut p = probe(1920, 1080, "h264", Some(3_000_000), 25.0);
        let plain = h264_equivalent_bpp(&p).unwrap();
        p.audio_streams.push(crate::media::ffprobe::AudioStreamInfo {
            index: 1,
            codec: "ac3".to_string(),
            channels: Some(6),
            bitrate: Some(640_000),
            language: None,
        });
        let without_audio = h264_equivalent_bpp(&p).unwrap();
        assert!(without_audio < plain);
        assert!((without_audio - 2_360_000.0 / (1920.0 * 1080.0 * 25.0)).abs() < 1e-9);
    }

    #[test]
    fn ram_need_covers_uncompressed_clips() {
        // 4K, 24 Bilder/s, 2 s, 10 Bit 4:2:0 = 3 Byte je Bildpunkt, zwei Ausschnitte
        let p = probe(3840, 2160, "h264", None, 24.0);
        assert_eq!(clip_pair_ram_bytes(&p), 3840 * 2160 * 3 * 48 * 2);
    }

    /// Jedes Öffnen muss den ganzen Ausschnitt liefern, auch zweimal gleichzeitig.
    #[cfg(windows)]
    #[tokio::test]
    async fn ram_clip_can_be_read_more_than_once() {
        let data: Vec<u8> = (0..5_000_000_u32).map(|n| (n % 251) as u8).collect();
        let clip = serve_from_ram(data.clone()).unwrap();
        let read = |path: PathBuf| tokio::task::spawn_blocking(move || std::fs::read(path).unwrap());
        for _ in 0..2 {
            let (a, b) = tokio::join!(read(clip.path.clone()), read(clip.path.clone()));
            assert!(a.unwrap() == data && b.unwrap() == data);
        }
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
