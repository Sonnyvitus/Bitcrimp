//! Reine RAM-basierte „Sample-First“-Qualitätsmessung (0 Bytes SSD-Schreiblast).
//!
//! Ablauf:
//! 1. Schneidet nur 3–5 kurze Ausschnitte (8–10 s, zusammen ~40–180 MB) direkt per Keyframe-Seek
//!    von der Quelle in den Rust-Arbeitsspeicher (`Vec<u8>`).
//! 2. Führt `idet` (Halbbild-Prüfung) direkt auf einem der RAM-Ausschnitte aus.
//! 3. Führt die komplette CQ-/VMAF-/XPSNR-Suche über `ffmpeg`-Pipes und Windows Named Pipes
//!    ausschließlich im RAM aus – alle verworfenen Test-Encodes berühren niemals die SSD.

use std::path::Path;
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Instant;

use regex::Regex;
use sysinfo::{MemoryRefreshKind, RefreshKind, System};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::watch;

use crate::error::AppError;
use crate::media::ab_av1::{
    CrfSearchOutcome, CrfSearchProgress, CrfSearchResult, SampleAttempt,
};
use crate::media::encoders::ResolvedEncoder;
use crate::media::ffprobe::ProbeResult;
use crate::media::resolution::{is_hd_for_vmaf, uses_4k_vmaf_model};
use crate::media::idet::{IdetResult, is_4k_or_above, parse_idet_output};
use crate::media::nas_lock::NasIoLock;
use crate::media::tools::{is_os_termination_exit_status, kill_child_process_tree, silent_command};
use crate::models::{
    AppSettings, AudioMode, EncoderBackend, EncoderProfile, QualityMetric, SearchSpeed, VideoCodec,
};

/// Mindestens benötigter freier System-RAM für die RAM-Voranalyse (2 GiB Sicherheitsreserve).
pub const MIN_FREE_RAM_FOR_SAMPLE_SEARCH_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Maximale Gesamtgröße aller gezogenen Referenz-Samples im RAM (1,5 GiB Schutzgrenze).
pub const MAX_TOTAL_SAMPLE_RAM_BYTES: usize = 1536 * 1024 * 1024;

/// Mindestens erforderliche Videolänge (in Sekunden), damit Sample-Slicing sinnvoll ist.
pub const MIN_DURATION_FOR_SAMPLE_SEARCH_SECS: f64 = 30.0;

/// Im RAM gehaltene Video-Ausschnitte für Halbbild-Check & Qualitätsmessung.
#[derive(Debug, Clone)]
pub struct RamSampleSet {
    pub samples: Vec<Vec<u8>>,
    pub sample_duration_secs: f64,
    pub total_bytes: usize,
}

impl RamSampleSet {
    pub fn total_duration_secs(&self) -> f64 {
        self.samples.len() as f64 * self.sample_duration_secs
    }
}

/// Ermittelt den aktuell verfügbaren System-RAM in Bytes.
pub fn query_available_ram_bytes() -> u64 {
    let Ok(sys) = System::new_with_specifics(
        RefreshKind::nothing().with_memory(MemoryRefreshKind::everything()),
    ) else {
        return 0;
    };
    let avail = sys.available_memory();
    if avail > 0 {
        avail
    } else {
        sys.total_memory().saturating_sub(sys.used_memory())
    }
}

/// Prüft, ob die RAM-Voranalyse für dieses Video sinnvoll und speicherseitig sicher ist.
pub fn can_use_ram_sample_search(probe: &ProbeResult, free_ram_bytes: u64) -> bool {
    if !cfg!(windows) {
        return false;
    }
    if free_ram_bytes < MIN_FREE_RAM_FOR_SAMPLE_SEARCH_BYTES {
        return false;
    }
    probe.duration_secs >= MIN_DURATION_FOR_SAMPLE_SEARCH_SECS && probe.file_size_bytes > 0
}

/// Berechnet gleichmäßig verteilte Startzeitpunkte (in Sekunden) sowie die Clip-Dauer.
pub fn plan_sample_timestamps(probe: &ProbeResult, speed: SearchSpeed) -> (Vec<f64>, f64) {
    let duration = probe.duration_secs.max(0.0);
    let is_4k = uses_4k_vmaf_model(probe.width, probe.height);

    let (count, sample_dur) = match speed {
        SearchSpeed::Fast => (3_usize, 8.0_f64),
        SearchSpeed::Balanced => {
            let n = if duration < 900.0 {
                3
            } else if is_4k || duration < 3600.0 {
                4
            } else {
                5
            };
            (n, 10.0_f64)
        }
        SearchSpeed::Thorough => {
            let n = ((duration / 720.0).ceil() as usize).clamp(3, 8);
            (n, 15.0_f64)
        }
    };

    let effective_dur = sample_dur.min((duration / (count as f64 + 1.0)).max(4.0));
    let usable_span = (duration - effective_dur).max(1.0);
    let step = usable_span / (count as f64 + 1.0);

    let timestamps = (1..=count)
        .map(|i| (step * i as f64).clamp(0.0, (duration - effective_dur).max(0.0)))
        .collect();

    (timestamps, effective_dur)
}

async fn wait_for_cancel(cancel_rx: &mut watch::Receiver<bool>) {
    while !*cancel_rx.borrow_and_update() {
        if cancel_rx.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

/// Extrahiert 3–5 kurze Video-only-Ausschnitte unter dem `NasIoLock` direkt in den Rust-RAM.
pub async fn extract_samples_to_ram(
    ffmpeg_bin: &Path,
    source_path: &Path,
    probe: &ProbeResult,
    settings: &AppSettings,
    nas_lock: &NasIoLock,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<RamSampleSet, AppError> {
    if *cancel_rx.borrow() {
        return Err(AppError::Cancelled);
    }

    let (timestamps, sample_dur) = plan_sample_timestamps(probe, settings.search_speed);
    if timestamps.is_empty() {
        return Err(AppError::Internal(
            "Keine Sample-Zeitpunkte für RAM-Voranalyse berechenbar".to_string(),
        ));
    }

    let _guard = nas_lock.acquire().await;
    let mut samples: Vec<Vec<u8>> = Vec::with_capacity(timestamps.len());
    let mut total_bytes: usize = 0;

    for ts in timestamps {
        if *cancel_rx.borrow() {
            return Err(AppError::Cancelled);
        }

        let mut cmd = silent_command(ffmpeg_bin);
        cmd.args([
            "-hide_banner",
            "-nostdin",
            "-loglevel",
            "error",
            // Als Eingabe-Option (vor `-i`): erzeugt fehlende Zeitstempel beim Lesen, sonst bricht
            // der Matroska-Muxer bei MPEG-PS (.mpg/.vob) mit „unknown timestamp“ ab.
            "-fflags",
            "+genpts",
            "-ss",
            &format!("{ts:.3}"),
            "-i",
        ])
        .arg(source_path)
        .args([
            "-t",
            &format!("{sample_dur:.2}"),
            "-map",
            &format!("0:{}", probe.video_stream_index),
            "-an",
            "-sn",
            "-dn",
            "-c:v",
            "copy",
            "-fflags",
            "+genpts",
            "-avoid_negative_ts",
            "make_zero",
            "-f",
            "matroska",
            "pipe:1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

        let mut child = cmd.spawn()?;
        let stdout_pipe = child.stdout.take();
        let stderr_pipe = child.stderr.take();

        let stdout_task = tokio::spawn(async move {
            let mut buf = Vec::new();
            if let Some(mut pipe) = stdout_pipe {
                let mut chunk = [0_u8; 64 * 1024];
                while let Ok(n) = pipe.read(&mut chunk).await {
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if buf.len() > MAX_TOTAL_SAMPLE_RAM_BYTES {
                        break;
                    }
                }
            }
            buf
        });

        let stderr_task = tokio::spawn(async move {
            let mut err_buf = String::new();
            if let Some(mut pipe) = stderr_pipe {
                let _ = pipe.read_to_string(&mut err_buf).await;
            }
            err_buf
        });

        let status = tokio::select! {
            res = child.wait() => res?,
            _ = wait_for_cancel(cancel_rx) => {
                kill_child_process_tree(&mut child).await;
                stdout_task.abort();
                stderr_task.abort();
                return Err(AppError::Cancelled);
            }
        };

        let sample_bytes = stdout_task.await.unwrap_or_default();
        let stderr_text = stderr_task.await.unwrap_or_default();

        if !status.success() {
            if is_os_termination_exit_status(status) {
                return Err(AppError::Cancelled);
            }
            return Err(AppError::Internal(format!(
                "RAM-Sample-Schnitt fehlgeschlagen ({status}): {}",
                stderr_text.trim()
            )));
        }

        if sample_bytes.len() < 4096 {
            return Err(AppError::Internal(
                "RAM-Sample ist leer oder zu klein (Container evtl. nicht streamfähig)".to_string(),
            ));
        }

        total_bytes = total_bytes.saturating_add(sample_bytes.len());
        if total_bytes > MAX_TOTAL_SAMPLE_RAM_BYTES {
            return Err(AppError::Internal(
                "RAM-Sample-Limit (1,5 GiB) überschritten".to_string(),
            ));
        }

        samples.push(sample_bytes);
    }

    Ok(RamSampleSet {
        samples,
        sample_duration_secs: sample_dur,
        total_bytes,
    })
}

/// Führt die `idet`-Halbbild-Erkennung direkt auf einem bereits im RAM liegenden Sample aus.
pub async fn detect_interlacing_from_ram(
    ffmpeg_bin: &Path,
    sample_set: &RamSampleSet,
    width: i32,
    height: i32,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<IdetResult, AppError> {
    if *cancel_rx.borrow() {
        return Err(AppError::Cancelled);
    }

    if is_4k_or_above(width, height) {
        return Ok(IdetResult {
            interlaced: false,
            skipped_4k: true,
            tff: 0,
            bff: 0,
            progressive: 0,
            undetermined: 0,
        });
    }

    let sample = sample_set
        .samples
        .get(sample_set.samples.len() / 2)
        .or_else(|| sample_set.samples.first())
        .ok_or_else(|| AppError::Internal("Kein RAM-Sample für idet vorhanden".to_string()))?
        .clone();

    let null_sink = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut cmd = silent_command(ffmpeg_bin);
    cmd.args([
        "-hide_banner",
        "-nostdin",
        "-f",
        "matroska",
        "-i",
        "pipe:0",
        "-vf",
        "idet",
        "-frames:v",
        "400",
        "-an",
        "-sn",
        "-dn",
        "-f",
        "null",
        null_sink,
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::piped())
    .kill_on_drop(true);

    let mut child = cmd.spawn()?;
    let stdin_pipe = child.stdin.take();
    let stderr_pipe = child.stderr.take();

    let write_task = tokio::spawn(async move {
        if let Some(mut pipe) = stdin_pipe {
            let _ = pipe.write_all(&sample).await;
            let _ = pipe.shutdown().await;
        }
    });

    let stderr_task = tokio::spawn(async move {
        let mut collected = String::new();
        if let Some(mut pipe) = stderr_pipe {
            let mut buf = [0_u8; 2048];
            while let Ok(n) = pipe.read(&mut buf).await {
                if n == 0 {
                    break;
                }
                collected.push_str(&String::from_utf8_lossy(&buf[..n]));
                if collected.len() > 16_384 {
                    let drop_at = collected.len() - 16_384;
                    if let Some(idx) = collected
                        .char_indices()
                        .find(|(i, _)| *i >= drop_at)
                        .map(|(i, _)| i)
                    {
                        collected.drain(..idx);
                    }
                }
            }
        }
        collected
    });

    let status = tokio::select! {
        res = child.wait() => res?,
        _ = wait_for_cancel(cancel_rx) => {
            kill_child_process_tree(&mut child).await;
            write_task.abort();
            stderr_task.abort();
            return Err(AppError::Cancelled);
        }
    };

    let _ = write_task.await;
    let stderr = stderr_task.await.unwrap_or_default();

    if !status.success() {
        if is_os_termination_exit_status(status) {
            return Err(AppError::Cancelled);
        }
        return Err(AppError::Internal(format!(
            "RAM-idet fehlgeschlagen ({status}): {}",
            stderr.trim()
        )));
    }

    Ok(parse_idet_output(&stderr))
}

fn sanitize_color_primaries(raw: Option<&str>) -> Option<&'static str> {
    match raw?.trim().to_ascii_lowercase().as_str() {
        "bt2020" => Some("bt2020"),
        "bt709" => Some("bt709"),
        "smpte170m" => Some("smpte170m"),
        "bt470bg" => Some("bt470bg"),
        "smpte432" => Some("smpte432"),
        _ => None,
    }
}

fn sanitize_color_transfer(raw: Option<&str>) -> Option<&'static str> {
    match raw?.trim().to_ascii_lowercase().as_str() {
        "smpte2084" => Some("smpte2084"),
        "arib-std-b67" => Some("arib-std-b67"),
        "bt709" => Some("bt709"),
        "smpte170m" => Some("smpte170m"),
        _ => None,
    }
}

fn sanitize_color_space(raw: Option<&str>) -> Option<&'static str> {
    match raw?.trim().to_ascii_lowercase().as_str() {
        "bt2020nc" => Some("bt2020nc"),
        "bt2020c" => Some("bt2020c"),
        "bt709" => Some("bt709"),
        "smpte170m" => Some("smpte170m"),
        "bt470bg" => Some("bt470bg"),
        _ => None,
    }
}

/// Baut die direkten `ffmpeg`-Argumente für das Kodieren eines einzelnen RAM-Samples über `pipe:0` -> `pipe:1`.
pub fn build_ffmpeg_sample_encode_args(
    crf: f64,
    encoder: ResolvedEncoder,
    settings: &AppSettings,
    interlaced: bool,
    probe: Option<&ProbeResult>,
) -> Vec<String> {
    let mut args = vec![
        "-hide_banner".to_string(),
        "-nostdin".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
    ];

    if encoder.backend == EncoderBackend::Nvenc && !interlaced {
        args.extend(["-hwaccel".to_string(), "cuda".to_string()]);
    }

    args.extend([
        "-f".to_string(),
        "matroska".to_string(),
        "-i".to_string(),
        "pipe:0".to_string(),
        "-an".to_string(),
        "-sn".to_string(),
        "-dn".to_string(),
    ]);

    if interlaced {
        args.extend([
            "-vf".to_string(),
            "bwdif=mode=0:parity=-1:deint=1".to_string(),
        ]);
    }

    let pix_fmt = if encoder.codec.supports_10bit() {
        "yuv420p10le"
    } else {
        "yuv420p"
    };

    // Jedes Bild mit seinem Zeitstempel durchreichen, kaputte Zeitstempel verwerfen (siehe dort).
    args.extend(crate::media::tools::frame_timing_args());
    args.extend([
        "-c:v".to_string(),
        encoder.ffmpeg_name.to_string(),
        "-pix_fmt".to_string(),
        pix_fmt.to_string(),
    ]);

    let crf_value = crate::media::encoders::crf_arg(crf, encoder);

    match encoder.backend {
        EncoderBackend::Nvenc => {
            let preset = match settings.encoder_profile {
                EncoderProfile::Uhq => "p7",
                EncoderProfile::Hq => "p6",
            };
            let tune = if encoder.codec == VideoCodec::Av1
                && settings.encoder_profile == EncoderProfile::Uhq
            {
                "uhq"
            } else {
                "hq"
            };
            args.extend([
                "-preset".to_string(),
                preset.to_string(),
                "-tune".to_string(),
                tune.to_string(),
                "-multipass".to_string(),
                "fullres".to_string(),
                "-rc-lookahead".to_string(),
                "32".to_string(),
                "-spatial-aq".to_string(),
                "1".to_string(),
                "-aq-strength".to_string(),
                settings.aq_strength.to_string(),
                "-rc".to_string(),
                "vbr".to_string(),
                "-cq".to_string(),
                crf_value.clone(),
                "-b:v".to_string(),
                "0".to_string(),
            ]);
        }
        EncoderBackend::Qsv => {
            let preset = match settings.encoder_profile {
                EncoderProfile::Uhq => "slow",
                EncoderProfile::Hq => "medium",
            };
            args.extend([
                "-preset".to_string(),
                preset.to_string(),
                "-global_quality".to_string(),
                crf_value.clone(),
            ]);
            if settings.encoder_profile == EncoderProfile::Uhq {
                if matches!(encoder.codec, VideoCodec::Av1 | VideoCodec::Hevc) {
                    args.extend(["-extbrc".to_string(), "1".to_string()]);
                }
                if encoder.codec == VideoCodec::Av1 {
                    args.extend(["-look_ahead_depth".to_string(), "32".to_string()]);
                }
            }
        }
        EncoderBackend::Amf => {
            let quality = match settings.encoder_profile {
                EncoderProfile::Uhq => "quality",
                EncoderProfile::Hq => "balanced",
            };
            args.extend([
                "-quality".to_string(),
                quality.to_string(),
                "-rc".to_string(),
                "cqp".to_string(),
                "-qp_i".to_string(),
                crf_value.clone(),
                "-qp_p".to_string(),
                crf_value.clone(),
            ]);
        }
        EncoderBackend::Cpu | EncoderBackend::Auto => {
            let preset = match (encoder.codec, settings.encoder_profile) {
                (VideoCodec::Av1, EncoderProfile::Uhq) => "4",
                (VideoCodec::Av1, EncoderProfile::Hq) => "6",
                (_, EncoderProfile::Uhq) => "slow",
                (_, EncoderProfile::Hq) => "medium",
            };
            args.extend([
                "-preset".to_string(),
                preset.to_string(),
                "-crf".to_string(),
                crf_value.clone(),
            ]);
        }
    }

    if settings.preserve_hdr_metadata
        && encoder.codec.supports_10bit()
        && probe.is_some_and(|p| p.is_hdr)
    {
        let p = probe.expect("geprüft");
        let primaries = sanitize_color_primaries(p.color_primaries.as_deref()).unwrap_or("bt2020");
        let space = sanitize_color_space(p.color_space.as_deref()).unwrap_or("bt2020nc");

        args.extend(["-color_primaries".to_string(), primaries.to_string()]);
        if let Some(trc) = sanitize_color_transfer(p.color_transfer.as_deref()) {
            args.extend(["-color_trc".to_string(), trc.to_string()]);
        }
        args.extend(["-colorspace".to_string(), space.to_string()]);
    }

    args.extend(["-f".to_string(), "matroska".to_string(), "pipe:1".to_string()]);
    args
}

async fn encode_sample_in_ram(
    ffmpeg_bin: &Path,
    ref_sample: &[u8],
    crf: f64,
    encoder: ResolvedEncoder,
    settings: &AppSettings,
    interlaced: bool,
    probe: Option<&ProbeResult>,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<(Vec<u8>, f64), AppError> {
    if *cancel_rx.borrow() {
        return Err(AppError::Cancelled);
    }

    let args = build_ffmpeg_sample_encode_args(crf, encoder, settings, interlaced, probe);
    let started = Instant::now();

    let mut cmd = silent_command(ffmpeg_bin);
    cmd.args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd.spawn()?;
    let stdin_pipe = child.stdin.take();
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let input_owned = ref_sample.to_vec();
    let write_task = tokio::spawn(async move {
        if let Some(mut pipe) = stdin_pipe {
            let _ = pipe.write_all(&input_owned).await;
            let _ = pipe.shutdown().await;
        }
    });

    let stdout_task = tokio::spawn(async move {
        let mut out = Vec::new();
        if let Some(mut pipe) = stdout_pipe {
            let mut chunk = [0_u8; 64 * 1024];
            while let Ok(n) = pipe.read(&mut chunk).await {
                if n == 0 {
                    break;
                }
                out.extend_from_slice(&chunk[..n]);
            }
        }
        out
    });

    let stderr_task = tokio::spawn(async move {
        let mut err_buf = String::new();
        if let Some(mut pipe) = stderr_pipe {
            let _ = pipe.read_to_string(&mut err_buf).await;
        }
        err_buf
    });

    let status = tokio::select! {
        res = child.wait() => res?,
        _ = wait_for_cancel(cancel_rx) => {
            kill_child_process_tree(&mut child).await;
            write_task.abort();
            stdout_task.abort();
            stderr_task.abort();
            return Err(AppError::Cancelled);
        }
    };

    let _ = write_task.await;
    let encoded_bytes = stdout_task.await.unwrap_or_default();
    let stderr_text = stderr_task.await.unwrap_or_default();

    if !status.success() {
        if is_os_termination_exit_status(status) {
            return Err(AppError::Cancelled);
        }
        return Err(AppError::Internal(format!(
            "RAM-Sample-Encode fehlgeschlagen ({status}): {}",
            stderr_text.trim()
        )));
    }

    if encoded_bytes.len() < 1024 {
        return Err(AppError::Internal(
            "RAM-Sample-Encode erzeugte eine leere Ausgabe".to_string(),
        ));
    }

    Ok((encoded_bytes, started.elapsed().as_secs_f64()))
}

fn vmaf_score_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)VMAF\s+score:\s*([0-9]+(?:\.[0-9]+)?)").expect("Gültige VMAF-Regex")
    })
}

fn xpsnr_score_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)XPSNR\s+y:\s*([0-9.]+|inf)\s+u:\s*([0-9.]+|inf)\s+v:\s*([0-9.]+|inf)",
        )
        .expect("Gültige XPSNR-Regex")
    })
}

/// Parst den VMAF-Gesamtscore aus der FFmpeg-`stderr`-Ausgabe.
pub fn parse_vmaf_score(stderr: &str) -> Option<f64> {
    vmaf_score_regex()
        .captures_iter(stderr)
        .last()
        .and_then(|c| c[1].parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

/// Parst den XPSNR-Score (Minimum über Y/U/V wie bei `ab-av1`) aus der FFmpeg-`stderr`-Ausgabe.
pub fn parse_xpsnr_score(stderr: &str) -> Option<f64> {
    let parse_channel = |raw: &str| -> Option<f64> {
        if raw.eq_ignore_ascii_case("inf") {
            Some(100.0)
        } else {
            raw.parse::<f64>().ok().filter(|v| v.is_finite())
        }
    };

    xpsnr_score_regex()
        .captures_iter(stderr)
        .last()
        .and_then(|c| {
            let y = parse_channel(&c[1])?;
            let u = parse_channel(&c[2])?;
            let v = parse_channel(&c[3])?;
            Some(y.min(u).min(v))
        })
}

/// Zeitstempel = Bildnummer (feste Zeitbasis 1 ms, 40 ms Abstand), identisch für Encode und Referenz.
const FRAME_INDEX_PTS: &str = "settb=1/1000,setpts=N*40";

/// Echte Zeitstempel, beide Seiten bei null beginnend.
const FRAME_TIME_PTS: &str = "settb=1/1000,setpts=PTS-STARTPTS";

fn decoded_frames_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"Input stream #([01]):\d+ \(video\):[^\n]*?(\d+) frames decoded")
            .expect("Regex gültig")
    })
}

/// Zahl der dekodierten Bilder von Encode und Referenz (`-loglevel verbose`).
fn parse_decoded_frames(stderr: &str) -> Option<(u64, u64)> {
    let count = |input: &str| {
        decoded_frames_regex()
            .captures_iter(stderr)
            .filter(|c| &c[1] == input)
            .last()
            .and_then(|c| c[2].parse().ok())
    };
    Some((count("0")?, count("1")?))
}

/// Vergrößerungsfaktor für die VMAF-Messung kleiner Videos, genau wie ab-av1 (`--vmaf-scale auto`):
/// Das 1080p-Modell wird für Videos unter 1728x972 auf 1080p hochgerechnet, das 4K-Modell unter
/// 3456x1944 auf 4K (bikubisch, Seitenverhältnis bleibt). VMAF bewertet so, wie das Video auf
/// einem großen Bildschirm aussieht; ohne Hochrechnen liegt der Wert bei SD fast immer um 99.
pub fn vmaf_upscale_factor(width: i32, height: i32, is_4k: bool) -> Option<f64> {
    if width <= 0 || height <= 0 {
        return None;
    }
    // Hochkant-Videos wie querformatige behandeln: Es zählen lange und kurze Seite.
    let (long, short) = (width.max(height), width.min(height));
    let (target_long, target_short) = if is_4k {
        if long >= 3456 || short >= 1944 {
            return None;
        }
        (3840, 2160)
    } else {
        if long >= 1728 || short >= 972 {
            return None;
        }
        (1920, 1080)
    };
    // Höchstens 1,5-fach hochrechnen (720p → 1080p, 1440p → 4K). Kleinere Videos (SD, 540p) werden
    // in ihrer echten Größe gemessen: Stärkeres Hochrechnen vergrößert vor allem die Blöcke und das
    // Rauschen alter Quellen. AV1 müsste die dann Bild für Bild nachbauen, und VMAF 95,5 wäre nur
    // mit einer Datei erreichbar, die größer ist als das Original (gemessen an 320x240-WMVs:
    // nativ 6–41 % Ersparnis, auf 1080p hochgerechnet bis zu dreimal so groß).
    let factor = (f64::from(target_long) / f64::from(long))
        .min(f64::from(target_short) / f64::from(short));
    (factor <= VMAF_MAX_UPSCALE).then_some(factor)
}

/// Größter Faktor, um den ein Video für die VMAF-Messung hochgerechnet wird.
pub const VMAF_MAX_UPSCALE: f64 = 1.5;

/// Nur jedes n-te Bild messen, um Zeit zu sparen. Immer eine **ungerade** Zahl: Encoder legen gute
/// Referenzbilder in geraden Abständen ab. Mit 2, 4 oder 6 trifft die Messung vor allem diese
/// Bilder und liegt bis zu 2,9 Punkte zu hoch (gemessen; mit 3 höchstens 0,2 daneben).
pub fn vmaf_subsample(speed: SearchSpeed, is_4k: bool, is_hd: bool) -> Option<u32> {
    match speed {
        SearchSpeed::Fast if is_4k => Some(5),
        SearchSpeed::Fast | SearchSpeed::Balanced if is_4k || is_hd => Some(3),
        _ => None,
    }
}

/// Wie die Bilder von Encode und Referenz einander zugeordnet werden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramePairing {
    /// Bild 1 zu Bild 1, Bild 2 zu Bild 2 (Normalfall, unabhängig von kaputten Zeitstempeln).
    Index,
    /// Nach Zeitstempel: nötig, wenn auf einer Seite Bilder fehlen und die Zählung verrutscht.
    Timestamp,
}

/// Baut den FFmpeg-Filtergraph für VMAF oder XPSNR inkl. Subsampling & Deinterlacing.
pub fn build_metric_filtergraph(
    settings: &AppSettings,
    interlaced: bool,
    probe: Option<&ProbeResult>,
    pairing: FramePairing,
) -> String {
    let is_4k = probe.is_some_and(|p| uses_4k_vmaf_model(p.width, p.height));
    let is_hd = probe.is_some_and(|p| is_hd_for_vmaf(p.width, p.height));

    // Bilder nach ihrer Reihenfolge paaren statt nach Zeitstempeln: Stream-Copy-Samples haben oft
    // unsaubere PTS, dann vergleicht libvmaf versetzte Bilder (Scores 0..50 statt ~99) und Videos
    // gelten fälschlich als „VMAF unerreichbar“. Feste Zeitbasis, damit es auch bei VFR funktioniert.
    let pts = match pairing {
        FramePairing::Index => FRAME_INDEX_PTS,
        FramePairing::Timestamp => FRAME_TIME_PTS,
    };
    let ref_chain = if interlaced {
        format!("[1:v]bwdif=mode=0:parity=-1:deint=1,{pts}[ref]")
    } else {
        format!("[1:v]{pts}[ref]")
    };

    match settings.quality_metric {
        QualityMetric::Vmaf => {
            // Kleine Videos für die Messung hochrechnen (nach dem Deinterlacen, wie ab-av1)
            let scale = probe
                .and_then(|p| vmaf_upscale_factor(p.width, p.height, is_4k))
                // Faktor statt fester Größe: stimmt auch bei gedreht gespeicherten Handyvideos.
                .map(|f| format!("scale=round(iw*{f:.6}/2)*2:round(ih*{f:.6}/2)*2:flags=bicubic,"))
                .unwrap_or_default();
            let ref_chain = if interlaced {
                format!("[1:v]bwdif=mode=0:parity=-1:deint=1,{scale}{pts}[ref]")
            } else {
                format!("[1:v]{scale}{pts}[ref]")
            };
            let threads = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4);
            let mut opts = vec![format!("n_threads={threads}")];

            let subsample = vmaf_subsample(settings.search_speed, is_4k, is_hd);
            if let Some(sub) = subsample {
                opts.push(format!("n_subsample={sub}"));
            }
            if is_4k {
                opts.push("model=version=vmaf_4k_v0.6.1".to_string());
            }

            if pairing == FramePairing::Timestamp {
                opts.push("ts_sync_mode=nearest".to_string());
            }

            format!(
                "[0:v]{scale}{pts}[dist];{ref_chain};[dist][ref]libvmaf={}",
                opts.join(":")
            )
        }
        QualityMetric::Xpsnr => {
            let sync = match pairing {
                FramePairing::Index => "",
                FramePairing::Timestamp => "=ts_sync_mode=nearest",
            };
            format!("[0:v]{pts}[dist];{ref_chain};[dist][ref]xpsnr{sync}")
        }
    }
}

/// Ergebnis einer Messung von Encode gegen Referenz.
struct SampleMeasurement {
    score: f64,
    /// Dekodierte Bilder von Encode und Referenz.
    frames: Option<(u64, u64)>,
    /// Schlechtester VMAF-Mittelwert über eine Sekunde.
    weakest_second: Option<f64>,
}

/// Ob die Werte je Bild gebraucht werden (Schutz schwacher Szenen).
fn wants_frame_scores(settings: &AppSettings) -> bool {
    settings.protect_weak_scenes
        && settings.quality_metric == QualityMetric::Vmaf
        && settings.search_speed != SearchSpeed::Fast
}

/// Schlechtester Mittelwert über eine Sekunde aus dem JSON-Protokoll von libvmaf. Einzelne Bilder
/// zählen nicht: Ein schwaches Bild sieht niemand, eine schwache Sekunde schon.
fn weakest_second(vmaf_json: &[u8], fps: f64) -> Option<f64> {
    #[derive(serde::Deserialize)]
    struct Log {
        frames: Vec<Frame>,
    }
    #[derive(serde::Deserialize)]
    struct Frame {
        #[serde(rename = "frameNum")]
        number: u64,
        metrics: Metrics,
    }
    #[derive(serde::Deserialize)]
    struct Metrics {
        vmaf: f64,
    }
    let log: Log = serde_json::from_slice(vmaf_json).ok()?;
    let frames = log.frames;
    // Bei `n_subsample` steht nur jedes n-te Bild im Protokoll.
    let stride = match frames.as_slice() {
        [first, second, ..] => second.number.saturating_sub(first.number).max(1),
        _ => return None,
    };
    let window = ((fps.clamp(10.0, 120.0) / stride as f64).round() as usize).max(2);
    frames
        .windows(window)
        .map(|w| w.iter().map(|f| f.metrics.vmaf).sum::<f64>() / window as f64)
        .min_by(f64::total_cmp)
}

/// Ob die Grafikkarte die Bilder für die Messung dekodiert. Nur bei Formaten, die jeder Decoder
/// bitgenau gleich ausgibt: Der Messwert bleibt derselbe, 4K misst rund ein Viertel schneller.
fn decode_on_gpu(encoder: ResolvedEncoder, interlaced: bool, probe: Option<&ProbeResult>) -> bool {
    encoder.backend == EncoderBackend::Nvenc
        && !interlaced
        && probe.is_some_and(|p| matches!(p.video_codec.as_str(), "h264" | "hevc" | "av1" | "vp9"))
}

/// Misst VMAF oder XPSNR zweier im RAM liegender Sample-Puffer über Windows Named Pipes (0 Bytes SSD).
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
async fn measure_sample_in_ram(
    ffmpeg_bin: &Path,
    encoded_sample: &[u8],
    ref_sample: &[u8],
    settings: &AppSettings,
    interlaced: bool,
    probe: Option<&ProbeResult>,
    pairing: FramePairing,
    gpu_decode: bool,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<SampleMeasurement, AppError> {
    use tokio::net::windows::named_pipe::ServerOptions;

    if *cancel_rx.borrow() {
        return Err(AppError::Cancelled);
    }

    let token = uuid::Uuid::new_v4().simple().to_string();
    let dist_pipe_name = format!(r"\\.\pipe\bitcrimp_dist_{token}");
    let ref_pipe_name = format!(r"\\.\pipe\bitcrimp_ref_{token}");

    let dist_server = ServerOptions::new()
        .first_pipe_instance(true)
        .access_inbound(false)
        .access_outbound(true)
        .out_buffer_size(256 * 1024)
        .create(&dist_pipe_name)?;

    let ref_server = ServerOptions::new()
        .first_pipe_instance(true)
        .access_inbound(false)
        .access_outbound(true)
        .out_buffer_size(256 * 1024)
        .create(&ref_pipe_name)?;

    let mut filtergraph = build_metric_filtergraph(settings, interlaced, probe, pairing);
    // Werte je Bild über eine dritte Pipe holen, damit auch dafür nichts auf die SSD kommt.
    let log_task = if wants_frame_scores(settings) && pairing == FramePairing::Index {
        let log_pipe_name = format!(r"\\.\pipe\bitcrimp_vmaf_{token}");
        let mut server = ServerOptions::new()
            .first_pipe_instance(true)
            .access_inbound(true)
            .access_outbound(false)
            .in_buffer_size(256 * 1024)
            .create(&log_pipe_name)?;
        // Schrägstriche statt Backslashes: Die wären im Filtergraphen Escape-Zeichen.
        filtergraph.push_str(&format!(
            ":log_fmt=json:log_path=//./pipe/bitcrimp_vmaf_{token}"
        ));
        Some(tokio::spawn(async move {
            let mut json = Vec::new();
            if server.connect().await.is_ok() {
                // Das Schließen der Gegenseite meldet Windows als Fehler, die Daten sind dann da.
                let _ = server.read_to_end(&mut json).await;
            }
            json
        }))
    } else {
        None
    };
    // Gilt je Eingabe. Kann die Karte ein Format nicht, dekodiert ffmpeg von selbst per CPU.
    let decoder: &[&str] = if gpu_decode { &["-hwaccel", "cuda"] } else { &[] };
    let mut cmd = silent_command(ffmpeg_bin);
    cmd.args(["-hide_banner", "-nostdin", "-nostats", "-loglevel", "verbose"])
        .args(decoder)
        .args(["-f", "matroska", "-i", &dist_pipe_name])
        .args(decoder)
        .args(["-f", "matroska", "-i", &ref_pipe_name])
        .args(["-lavfi", &filtergraph, "-an", "-sn", "-dn", "-f", "null", "NUL"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd.spawn()?;
    let stderr_pipe = child.stderr.take();

    let dist_bytes = encoded_sample.to_vec();
    let dist_task = tokio::spawn(async move {
        let mut server = dist_server;
        if server.connect().await.is_ok() {
            let _ = server.write_all(&dist_bytes).await;
            let _ = server.flush().await;
        }
    });

    let ref_bytes = ref_sample.to_vec();
    let ref_task = tokio::spawn(async move {
        let mut server = ref_server;
        if server.connect().await.is_ok() {
            let _ = server.write_all(&ref_bytes).await;
            let _ = server.flush().await;
        }
    });

    let stderr_task = tokio::spawn(async move {
        let mut collected = String::new();
        if let Some(mut pipe) = stderr_pipe {
            let mut buf = [0_u8; 4096];
            while let Ok(n) = pipe.read(&mut buf).await {
                if n == 0 {
                    break;
                }
                collected.push_str(&String::from_utf8_lossy(&buf[..n]));
                if collected.len() > 32_768 {
                    let drop_at = collected.len() - 32_768;
                    if let Some(idx) = collected
                        .char_indices()
                        .find(|(i, _)| *i >= drop_at)
                        .map(|(i, _)| i)
                    {
                        collected.drain(..idx);
                    }
                }
            }
        }
        collected
    });

    let status = tokio::select! {
        res = child.wait() => res?,
        _ = wait_for_cancel(cancel_rx) => {
            kill_child_process_tree(&mut child).await;
            dist_task.abort();
            ref_task.abort();
            stderr_task.abort();
            if let Some(task) = log_task {
                task.abort();
            }
            return Err(AppError::Cancelled);
        }
    };

    dist_task.abort();
    ref_task.abort();
    let stderr = stderr_task.await.unwrap_or_default();
    let frame_log = match log_task {
        Some(mut task) => {
            match tokio::time::timeout(std::time::Duration::from_secs(5), &mut task).await {
                Ok(json) => json.unwrap_or_default(),
                Err(_) => {
                    task.abort();
                    Vec::new()
                }
            }
        }
        None => Vec::new(),
    };

    if !status.success() {
        if is_os_termination_exit_status(status) {
            return Err(AppError::Cancelled);
        }
        return Err(AppError::Internal(format!(
            "RAM-Qualitätsmessung fehlgeschlagen ({status}): {}",
            stderr.trim()
        )));
    }

    let score = match settings.quality_metric {
        QualityMetric::Vmaf => parse_vmaf_score(&stderr),
        QualityMetric::Xpsnr => parse_xpsnr_score(&stderr),
    };

    let score = score.ok_or_else(|| {
        AppError::Internal(format!(
            "Konnte {} aus FFmpeg-Ausgabe nicht lesen: {}",
            settings.quality_metric.as_str().to_uppercase(),
            stderr.trim()
        ))
    })?;
    let frames = parse_decoded_frames(&stderr);
    // Verrutschte Bildpaare ergeben Unsinn für einzelne Sekunden, darum nur bei gleicher Bildzahl.
    let weakest_second = frames
        .filter(|(encoded, reference)| encoded == reference)
        .and_then(|_| weakest_second(&frame_log, probe.and_then(|p| p.fps).unwrap_or(24.0)));
    Ok(SampleMeasurement {
        score,
        frames,
        weakest_second,
    })
}

#[cfg(not(windows))]
#[allow(clippy::too_many_arguments)]
async fn measure_sample_in_ram(
    _ffmpeg_bin: &Path,
    _encoded_sample: &[u8],
    _ref_sample: &[u8],
    _settings: &AppSettings,
    _interlaced: bool,
    _probe: Option<&ProbeResult>,
    _pairing: FramePairing,
    _gpu_decode: bool,
    _cancel_rx: &mut watch::Receiver<bool>,
) -> Result<SampleMeasurement, AppError> {
    Err(AppError::Internal(
        "Named-Pipe-Qualitätsmessung wird unter Windows verwendet".to_string(),
    ))
}

/// Misst ein Sample. Fehlt auf einer Seite ein Bild, vergleicht die Zuordnung nach Bildnummer ab
/// dort lauter falsche Paare (gemessen: ein fehlendes Bild macht aus VMAF 98 nur 47). Dann zählt
/// zusätzlich eine zweite Messung nach Zeitstempeln. Falsche Paare senken den Wert immer, darum
/// gilt der höhere der beiden.
#[allow(clippy::too_many_arguments)]
async fn score_sample_in_ram(
    ffmpeg_bin: &Path,
    encoded_sample: &[u8],
    ref_sample: &[u8],
    settings: &AppSettings,
    interlaced: bool,
    probe: Option<&ProbeResult>,
    gpu_decode: bool,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<(f64, Option<f64>), AppError> {
    let SampleMeasurement {
        score,
        frames,
        weakest_second,
    } = measure_sample_in_ram(
        ffmpeg_bin,
        encoded_sample,
        ref_sample,
        settings,
        interlaced,
        probe,
        FramePairing::Index,
        gpu_decode,
        cancel_rx,
    )
    .await?;
    let Some((encoded, reference)) = frames.filter(|(e, r)| e != r) else {
        return Ok((score, weakest_second));
    };
    match measure_sample_in_ram(
        ffmpeg_bin,
        encoded_sample,
        ref_sample,
        settings,
        interlaced,
        probe,
        FramePairing::Timestamp,
        gpu_decode,
        cancel_rx,
    )
    .await
    {
        Ok(SampleMeasurement { score: by_time, .. }) => {
            tracing::info!(
                "Bildzahl ungleich ({encoded} statt {reference}): {score:.2} nach Bildnummer, \
                 {by_time:.2} nach Zeitstempel"
            );
            Ok((score.max(by_time), None))
        }
        Err(AppError::Cancelled) => Err(AppError::Cancelled),
        Err(_) => Ok((score, None)),
    }
}

fn search_bounds(encoder: ResolvedEncoder, speed: SearchSpeed) -> (i32, i32, f64) {
    match speed {
        SearchSpeed::Balanced => match (encoder.codec, encoder.backend) {
            (VideoCodec::Av1, EncoderBackend::Cpu | EncoderBackend::Auto) => (20, 48, 0.3),
            (VideoCodec::Av1, _) => (18, 44, 0.3),
            (VideoCodec::Hevc, EncoderBackend::Cpu | EncoderBackend::Auto) => (18, 34, 0.3),
            (VideoCodec::Hevc, _) => (18, 40, 0.3),
            (VideoCodec::H264, EncoderBackend::Cpu | EncoderBackend::Auto) => (16, 30, 0.3),
            (VideoCodec::H264, _) => (16, 36, 0.3),
        },
        SearchSpeed::Fast => match (encoder.codec, encoder.backend) {
            (VideoCodec::Av1, EncoderBackend::Cpu | EncoderBackend::Auto) => (22, 46, 0.5),
            (VideoCodec::Av1, _) => (20, 42, 0.5),
            (VideoCodec::Hevc, EncoderBackend::Cpu | EncoderBackend::Auto) => (20, 32, 0.5),
            (VideoCodec::Hevc, _) => (20, 38, 0.5),
            (VideoCodec::H264, EncoderBackend::Cpu | EncoderBackend::Auto) => (18, 28, 0.5),
            (VideoCodec::H264, _) => (18, 34, 0.5),
        },
        SearchSpeed::Thorough => match (encoder.codec, encoder.backend) {
            (VideoCodec::Av1, EncoderBackend::Cpu | EncoderBackend::Auto) => (16, 52, 0.15),
            (VideoCodec::Av1, _) => (14, 48, 0.15),
            (VideoCodec::Hevc, _) => (14, 42, 0.15),
            (VideoCodec::H264, _) => (14, 38, 0.15),
        },
    }
}

/// Schätzt den Audio-Anteil der Ausgabedatei in Bytes für eine realistische Gesamtersparnis-Prognose.
fn estimate_output_audio_bytes(probe: &ProbeResult, settings: &AppSettings) -> u64 {
    if probe.audio_streams.is_empty() || probe.duration_secs <= 0.0 {
        return 0;
    }

    let source_audio_bps: u64 = probe
        .audio_streams
        .iter()
        .map(|s| s.bitrate.unwrap_or(192_000).max(32_000) as u64)
        .sum();

    let output_bps: u64 = match settings.audio_mode {
        AudioMode::Passthrough => source_audio_bps,
        AudioMode::Opus96 => 96_000 * probe.audio_streams.len() as u64,
        // dieselbe Regel wie das echte Encode (`audio_plan::auto_audio_plan`)
        AudioMode::Auto => crate::media::audio_plan::auto_audio_output_bps(probe, settings),
    };

    ((output_bps as f64 / 8.0) * probe.duration_secs).round() as u64
}

/// Puffer in Prozentpunkten für die Vorab-Entscheidung „zu wenig Ersparnis“.
///
/// Die Hochrechnung aus wenigen Proben lag im Test (19.12.2026, 4 Videos) bis zu 17 % neben der
/// echten Videogröße. Darum wird erst übersprungen, wenn die Vorhersage deutlich unter dem
/// Minimum liegt. Grenzfälle werden kodiert, und die exakte Prüfung nach dem Encode
/// (`safe_replace`) entscheidet mit dem echten Minimum.
pub const PREDICTION_SAVINGS_MARGIN_PCT: f64 = 10.0;

/// Größte vorhergesagte Dateigröße (in % des Originals), bei der ein Video noch kodiert wird.
pub fn pre_encode_max_encoded_pct(settings: &AppSettings) -> f64 {
    (100.0 - settings.min_savings_percent + PREDICTION_SAVINGS_MARGIN_PCT).clamp(10.0, 110.0)
}

/// Rechnet die aus den Samples gemessene Video-Größe inkl. Audio auf die Gesamtdatei hoch.
pub fn predict_full_encode_metrics(
    encoded_sample_bytes: u64,
    ref_sample_bytes: u64,
    sample_duration_total_secs: f64,
    sample_encode_secs: f64,
    probe: &ProbeResult,
    settings: &AppSettings,
) -> (u64, f64, f64) {
    let source_bytes = probe.file_size_bytes.max(1);
    let source_audio_bps: u64 = probe
        .audio_streams
        .iter()
        .map(|s| s.bitrate.unwrap_or(192_000).max(0) as u64)
        .sum();
    let est_source_audio = ((source_audio_bps as f64 / 8.0) * probe.duration_secs)
        .min(source_bytes as f64 * 0.45) as u64;
    let est_source_video = source_bytes.saturating_sub(est_source_audio).max(1);

    let video_ratio = if ref_sample_bytes > 0 {
        encoded_sample_bytes as f64 / ref_sample_bytes as f64
    } else {
        1.0
    };

    let predicted_video_bytes = (est_source_video as f64 * video_ratio).round() as u64;
    let predicted_audio_bytes = estimate_output_audio_bytes(probe, settings);
    let predicted_total_bytes = predicted_video_bytes.saturating_add(predicted_audio_bytes);

    let predicted_pct = ((predicted_total_bytes as f64 / source_bytes as f64) * 100.0)
        .clamp(1.0, 250.0);

    let predicted_secs = if sample_duration_total_secs > 0.5 && probe.duration_secs > 0.0 {
        (sample_encode_secs / sample_duration_total_secs) * probe.duration_secs
    } else {
        0.0
    };

    (predicted_total_bytes, predicted_pct, predicted_secs)
}

/// So viele Punkte ändert eine CQ-Stufe das Ergebnis im Schnitt. Nur für den zweiten Versuch,
/// danach zählt der gemessene Verlauf des Videos.
const TYPICAL_SCORE_PER_CRF: f64 = 0.3;

/// Je höher der CQ, desto schneller fällt die Qualität. Die Schätzung über das Gemessene hinaus
/// rechnet darum mit einem steileren Verlauf, sonst schießt sie über das Ziel.
const SCORE_CURVE_STEEPENING: f64 = 1.4;

/// Ob sich weiteres Suchen sicher nicht lohnt: Das Ziel ist verfehlt, und die Datei wäre schon
/// jetzt zu groß. Jeder CQ-Wert, der das Ziel erreicht, ist niedriger und macht sie noch größer.
fn cannot_save_enough(score: f64, target: f64, encoded_pct: f64, max_encoded_pct: f64) -> bool {
    score < target && encoded_pct > max_encoded_pct
}

/// Wählt per linearer Interpolation (mit Binärsuche-Fallback) den nächsten zu testenden CQ-Wert.
pub fn pick_next_crf(
    lo: i32,
    hi: i32,
    target: f64,
    tried: &[(i32, f64)],
) -> Option<i32> {
    if lo > hi {
        return None;
    }

    let is_tried = |c: i32| tried.iter().any(|(x, _)| *x == c);

    // Lineare Interpolation, sobald mindestens zwei Punkte auf verschiedenen Seiten oder nahe am Ziel liegen.
    if tried.len() >= 2 {
        let mut sorted = tried.to_vec();
        sorted.sort_by_key(|(c, _)| *c);

        // Paar suchen, das den Zielwert einschließt (niedrigerer CRF = höherer Score).
        for win in sorted.windows(2) {
            let (c1, s1) = win[0];
            let (c2, s2) = win[1];
            if (s1 >= target && s2 <= target) || (s1 <= target && s2 >= target) {
                let ds = s2 - s1;
                if ds.abs() > 0.05 {
                    let frac = (target - s1) / ds;
                    let interp = (c1 as f64 + frac * (c2 - c1) as f64).round() as i32;
                    let clamped = interp.clamp(lo, hi);
                    if !is_tried(clamped) {
                        return Some(clamped);
                    }
                }
            }
        }
    }

    // Bisher liegen alle Werte auf derselben Seite des Ziels: aus dem Abstand schätzen, statt den
    // Bereich blind zu halbieren. Nach drei Schätzungen wieder halbieren, das endet immer.
    if (1..=3).contains(&tried.len())
        && let Some((crf, score)) = tried
            .iter()
            .copied()
            .min_by(|a, b| (a.1 - target).abs().total_cmp(&(b.1 - target).abs()))
    {
        // Punkte je CQ-Stufe: aus zwei Messungen, sonst der übliche Wert.
        let slope = tried
            .iter()
            .filter(|(c, _)| *c != crf)
            .map(|(c, s)| (score - s) / f64::from(c - crf))
            .filter(|slope| slope.is_finite())
            .max_by(f64::total_cmp)
            .map_or(TYPICAL_SCORE_PER_CRF, |slope| slope * SCORE_CURVE_STEEPENING)
            .clamp(0.2, 2.0);
        let distance = ((score - target) / slope).round().clamp(-17.0, 17.0) as i32;
        let guess = (crf + distance).clamp(lo, hi);
        if !is_tried(guess) {
            return Some(guess);
        }
    }

    let mid = lo + (hi - lo) / 2;
    if !is_tried(mid) {
        return Some(mid);
    }

    for delta in 1..=(hi - lo) {
        if mid + delta <= hi && !is_tried(mid + delta) {
            return Some(mid + delta);
        }
        if mid - delta >= lo && !is_tried(mid - delta) {
            return Some(mid - delta);
        }
    }

    None
}

/// Nächster Zwischenwert zwischen der besten ganzen Stufe (Ziel erreicht) und der Stufe darüber
/// (Ziel verfehlt). Eine ganze Stufe macht 10–13 % Dateigröße aus, dazwischen bleibt sonst Platz
/// liegen. Der Verlauf ist dort fast gerade, darum trifft die Interpolation meist sofort.
/// `None`, wenn kein ungetesteter Zwischenwert mehr Erfolg verspricht.
pub fn pick_refined_crf(step: f64, target: f64, tried: &[(f64, f64)]) -> Option<f64> {
    let (pass_crf, pass_score) = tried
        .iter()
        .filter(|(_, s)| *s >= target)
        .copied()
        .max_by(|a, b| a.0.total_cmp(&b.0))?;
    let (fail_crf, fail_score) = tried
        .iter()
        .filter(|(c, s)| *s < target && *c > pass_crf)
        .copied()
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    let gap = ((fail_crf - pass_crf) / step).round();
    if gap < 2.0 || fail_crf - pass_crf > 1.01 {
        return None;
    }
    let ratio = (pass_score - target) / (pass_score - fail_score);
    let steps = (ratio * gap).floor().min(gap - 1.0);
    (steps >= 1.0).then(|| pass_crf + steps * step)
}

/// Wie weit die schwächste Sekunde unter dem VMAF-Ziel liegen darf. Gemessen an 12 echten Videos:
/// Bei elf waren es 2 bis 7 Punkte, bei einem Ausreißer 16.
pub const WEAK_SCENE_MARGIN: f64 = 10.0;

/// Höchstens so viele ganze CQ-Stufen gibt der Szenen-Schutz nach (je Stufe rund 12 % mehr Größe).
const WEAK_SCENE_MAX_STEPS: f64 = 2.0;

/// So viel muss die schwächste Sekunde mindestens gewinnen, sonst lohnt die größere Datei nicht.
const WEAK_SCENE_MIN_GAIN: f64 = 1.0;

/// CQ-Wert, mit dem eine zu schwache Szene besser wird. `None`, wenn alles im Rahmen liegt.
/// Eine CQ-Stufe hebt die schwächste Sekunde um etwa einen Punkt.
fn weak_scene_crf(crf: f64, weakest_second: Option<f64>, target: f64, min_crf: f64) -> Option<f64> {
    let missing = target - WEAK_SCENE_MARGIN - weakest_second?;
    if missing <= 0.0 {
        return None;
    }
    let safer = (crf - missing.ceil().clamp(1.0, WEAK_SCENE_MAX_STEPS)).max(min_crf);
    (safer < crf).then_some(safer)
}

/// Ein getesteter CQ-Wert mit seinen Messwerten.
struct MeasuredCrf {
    attempt: SampleAttempt,
    score: f64,
    weakest_second: Option<f64>,
}

/// Kodiert und misst alle Stichproben mit einem CQ-Wert.
#[allow(clippy::too_many_arguments)]
async fn measure_crf<F>(
    crf: f64,
    completed: usize,
    latest: Option<&SampleAttempt>,
    ffmpeg_bin: &Path,
    sample_set: &RamSampleSet,
    encoder: ResolvedEncoder,
    settings: &AppSettings,
    interlaced: bool,
    probe: &ProbeResult,
    cancel_rx: &mut watch::Receiver<bool>,
    on_progress: &F,
) -> Result<MeasuredCrf, AppError>
where
    F: Fn(CrfSearchProgress) + Send + Sync + 'static,
{
    let total_samples = sample_set.samples.len().max(1);
    on_progress(CrfSearchProgress {
        completed_samples: completed,
        latest_sample: latest.cloned(),
        sample_pct: Some(5.0),
        fps: None,
    });

    let mut total_encoded_bytes: u64 = 0;
    let mut total_encode_secs: f64 = 0.0;
    let mut scores: Vec<f64> = Vec::with_capacity(total_samples);
    let mut weakest_second: Option<f64> = None;

    // Während der Prozessor einen Ausschnitt misst, kodiert die Grafikkarte schon den nächsten.
    // Am Ergebnis ändert das nichts, es entfällt nur die Wartezeit.
    let encode = |index: usize, mut cancel_rx: watch::Receiver<bool>| async move {
        match sample_set.samples.get(index) {
            Some(sample) => encode_sample_in_ram(
                ffmpeg_bin,
                sample,
                crf,
                encoder,
                settings,
                interlaced,
                Some(probe),
                &mut cancel_rx,
            )
            .await
            .map(Some),
            None => Ok(None),
        }
    };
    let gpu_decode = decode_on_gpu(encoder, interlaced, Some(probe));
    let mut ready = encode(0, cancel_rx.clone()).await?;

    for (s_idx, ref_sample) in sample_set.samples.iter().enumerate() {
        let Some((encoded_bytes, enc_secs)) = ready.take() else {
            break;
        };
        total_encoded_bytes = total_encoded_bytes.saturating_add(encoded_bytes.len() as u64);
        total_encode_secs += enc_secs;

        let next_cancel = cancel_rx.clone();
        let ((score, weakest), next) = tokio::try_join!(
            score_sample_in_ram(
                ffmpeg_bin,
                &encoded_bytes,
                ref_sample,
                settings,
                interlaced,
                Some(probe),
                gpu_decode,
                cancel_rx,
            ),
            encode(s_idx + 1, next_cancel),
        )?;
        ready = next;

        scores.push(score);
        weakest_second = match (weakest_second, weakest) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };

        let sub_pct = (((s_idx + 1) as f64 / total_samples as f64) * 100.0).clamp(0.0, 100.0);
        let approx_fps = if total_encode_secs > 0.05 {
            probe.fps.map(|src_fps| {
                ((s_idx + 1) as f64 * sample_set.sample_duration_secs * src_fps) / total_encode_secs
            })
        } else {
            None
        };
        on_progress(CrfSearchProgress {
            completed_samples: completed,
            latest_sample: latest.cloned(),
            sample_pct: Some(sub_pct),
            fps: approx_fps,
        });
    }

    let score = scores.iter().sum::<f64>() / scores.len().max(1) as f64;
    let (pred_size, pred_pct, pred_secs) = predict_full_encode_metrics(
        total_encoded_bytes,
        sample_set.total_bytes as u64,
        sample_set.total_duration_secs(),
        total_encode_secs,
        probe,
        settings,
    );

    let attempt = SampleAttempt {
        crf,
        from_cache: false,
        predicted_encode_percent: pred_pct,
        predicted_encode_seconds: pred_secs,
        predicted_encode_size: pred_size,
        vmaf: (settings.quality_metric == QualityMetric::Vmaf).then_some(score),
        xpsnr: (settings.quality_metric == QualityMetric::Xpsnr).then_some(score),
    };
    on_progress(CrfSearchProgress {
        completed_samples: completed + 1,
        latest_sample: Some(attempt.clone()),
        sample_pct: Some(100.0),
        fps: None,
    });

    Ok(MeasuredCrf {
        attempt,
        score,
        weakest_second,
    })
}

/// Führt die vollständige CQ-/Qualitätssuche ausschließlich im Rust-RAM aus (0 Bytes SSD-Schreiblast).
///
/// 1. Ganze CQ-Stufen, bis die höchste gefunden ist, die das Ziel erreicht.
/// 2. Viertelstufen dazwischen (nicht bei „Schnell“ und nur, wenn der Encoder sie kennt).
/// 3. Etwas niedrigerer CQ, wenn eine Szene weit unter dem Ziel liegt.
#[allow(clippy::too_many_arguments)]
pub async fn run_ram_crf_search<F>(
    ffmpeg_bin: &Path,
    sample_set: &RamSampleSet,
    encoder: ResolvedEncoder,
    settings: &AppSettings,
    interlaced: bool,
    probe: &ProbeResult,
    cancel_rx: &mut watch::Receiver<bool>,
    on_progress: F,
) -> Result<CrfSearchOutcome, AppError>
where
    F: Fn(CrfSearchProgress) + Send + Sync + 'static,
{
    let (min_crf, max_crf, tolerance) = search_bounds(encoder, settings.search_speed);
    let (mut lo, mut hi) = (min_crf, max_crf);
    let target = match settings.quality_metric {
        QualityMetric::Vmaf => settings.vmaf_target,
        QualityMetric::Xpsnr => settings.xpsnr_target,
    };
    let max_encoded_pct = pre_encode_max_encoded_pct(settings);

    let mut attempts: Vec<SampleAttempt> = Vec::new();
    let mut tried_scores: Vec<(i32, f64)> = Vec::new();
    let mut best_qualifying: Option<MeasuredCrf> = None;

    const MAX_ITERATIONS: usize = 8;
    const MAX_REFINEMENTS: usize = 2;

    macro_rules! measure {
        ($crf:expr) => {
            measure_crf(
                $crf,
                attempts.len(),
                attempts.last(),
                ffmpeg_bin,
                sample_set,
                encoder,
                settings,
                interlaced,
                probe,
                cancel_rx,
                &on_progress,
            )
            .await
        };
    }

    for _ in 0..MAX_ITERATIONS {
        let Some(crf) = pick_next_crf(lo, hi, target, &tried_scores) else {
            break;
        };
        let measured = measure!(f64::from(crf))?;
        attempts.push(measured.attempt.clone());
        tried_scores.push((crf, measured.score));

        if measured.score >= target {
            // Qualität erreicht -> wir versuchen, noch kleiner zu werden (höherer CRF).
            let close_enough = measured.score <= target + tolerance
                && measured.attempt.predicted_encode_percent <= max_encoded_pct;
            if best_qualifying
                .as_ref()
                .is_none_or(|prev| measured.attempt.crf > prev.attempt.crf)
            {
                best_qualifying = Some(measured);
            }
            if close_enough {
                // Ziel innerhalb Toleranz & Ersparnis erfüllt -> fertig!
                break;
            }
            lo = crf + 1;
        } else {
            // Qualität zu niedrig -> kleinerer CRF (bessere Qualität) nötig.
            if cannot_save_enough(
                measured.score,
                target,
                measured.attempt.predicted_encode_percent,
                max_encoded_pct,
            ) {
                break;
            }
            hi = crf - 1;
        }
    }

    // Ab hier steht ein brauchbares Ergebnis fest. Scheitert ein Zusatzversuch, gilt es weiter.
    let step = crate::media::encoders::crf_step(encoder);
    if step < 1.0 && settings.search_speed != SearchSpeed::Fast {
        let mut tried: Vec<(f64, f64)> =
            tried_scores.iter().map(|(c, s)| (f64::from(*c), *s)).collect();
        for _ in 0..MAX_REFINEMENTS {
            let Some(crf) = pick_refined_crf(step, target, &tried) else {
                break;
            };
            let measured = match measure!(crf) {
                Ok(measured) => measured,
                Err(AppError::Cancelled) => return Err(AppError::Cancelled),
                Err(err) => {
                    tracing::warn!("Zwischenstufe CQ {crf} nicht messbar: {err}");
                    break;
                }
            };
            attempts.push(measured.attempt.clone());
            tried.push((crf, measured.score));
            if measured.score >= target {
                best_qualifying = Some(measured);
            }
        }
    }

    if let Some(best) = best_qualifying.as_ref()
        && let Some(crf) =
            weak_scene_crf(best.attempt.crf, best.weakest_second, target, f64::from(min_crf))
    {
        let before = best.weakest_second.unwrap_or_default();
        match measure!(crf) {
            Ok(measured) => {
                attempts.push(measured.attempt.clone());
                let after = measured.weakest_second.unwrap_or_default();
                // Der Schutz darf ein Video nie unter die Mindestersparnis drücken.
                let saves_enough = measured.attempt.predicted_encode_percent
                    <= 100.0 - settings.min_savings_percent - PREDICTION_SAVINGS_MARGIN_PCT;
                let accepted = after - before >= WEAK_SCENE_MIN_GAIN && saves_enough;
                tracing::info!(
                    "Schwache Szene: VMAF {before:.1} bei CQ {}, {after:.1} bei CQ {crf} ({})",
                    best.attempt.crf,
                    if accepted { "übernommen" } else { "verworfen" }
                );
                if accepted {
                    best_qualifying = Some(measured);
                }
            }
            Err(AppError::Cancelled) => return Err(AppError::Cancelled),
            Err(err) => tracing::warn!("Schwache Szene nicht nachmessbar: {err}"),
        }
    }

    if let Some(best) = best_qualifying.map(|m| m.attempt)
        && best.predicted_encode_percent <= max_encoded_pct
    {
        let predicted_savings_pct = (100.0 - best.predicted_encode_percent).clamp(-100.0, 100.0);
        return Ok(CrfSearchOutcome::Found(CrfSearchResult {
            best,
            attempts,
            predicted_savings_pct,
        }));
    }

    let last_attempt = attempts.last().cloned();
    let predicted_savings_pct = last_attempt
        .as_ref()
        .map(|a| (100.0 - a.predicted_encode_percent).clamp(-100.0, 100.0));

    Ok(CrfSearchOutcome::InsufficientSavings {
        message: "Failed to find a suitable crf".to_string(),
        last_attempt,
        predicted_savings_pct,
        attempts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::ffprobe::AudioStreamInfo;

    fn sample_probe(duration_secs: f64, width: i32, height: i32) -> ProbeResult {
        ProbeResult {
            path: "movie.mkv".to_string(),
            file_size_bytes: 10_000_000_000,
            duration_secs,
            bitrate: Some(12_000_000),
            width,
            height,
            video_stream_index: 0,
            has_attached_pic: false,
            video_codec: "h264".to_string(),
            pix_fmt: Some("yuv420p".to_string()),
            fps: Some(23.976),
            audio_streams: vec![AudioStreamInfo {
                index: 1,
                codec: "ac3".to_string(),
                channels: Some(6),
                bitrate: Some(640_000),
                language: Some("deu".to_string()),
            }],
            subtitle_count: 0,
            subtitle_streams: vec![],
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
    fn finds_the_weakest_second() {
        let log = |stride: u64, values: &[f64]| {
            let frames: Vec<_> = values
                .iter()
                .enumerate()
                .map(|(i, v)| serde_json::json!({"frameNum": i as u64 * stride, "metrics": {"vmaf": v, "integer_motion": 1.0}}))
                .collect();
            serde_json::to_vec(&serde_json::json!({"frames": frames, "pooled_metrics": {"vmaf": {"mean": 95.0}}})).unwrap()
        };
        // ein einzelnes schlechtes Bild zählt nur zu 1/24, eine schlechte Sekunde ganz
        let mut one = vec![96.0; 240];
        one[100] = 0.0;
        assert!((weakest_second(&log(1, &one), 24.0).unwrap() - 92.0).abs() < 0.01);
        let mut second = vec![96.0; 240];
        second[100..124].fill(80.0);
        assert!((weakest_second(&log(1, &second), 24.0).unwrap() - 80.0).abs() < 0.01);
        // nur jedes 3. Bild gemessen: Das Fenster bleibt eine Sekunde lang
        let mut sub = vec![96.0; 80];
        sub[30..38].fill(80.0);
        assert!((weakest_second(&log(3, &sub), 24.0).unwrap() - 80.0).abs() < 0.01);
        assert_eq!(weakest_second(b"", 24.0), None);
        assert_eq!(weakest_second(&log(1, &[95.0; 5]), 24.0), None);
    }

    #[test]
    fn protects_only_scenes_that_really_drop() {
        assert_eq!(weak_scene_crf(31.5, Some(88.0), 95.0, 14.0), None);
        assert_eq!(weak_scene_crf(31.5, None, 95.0, 14.0), None);
        assert_eq!(weak_scene_crf(31.5, Some(84.5), 95.0, 14.0), Some(30.5));
        assert_eq!(weak_scene_crf(32.25, Some(79.0), 95.0, 14.0), Some(30.25));
        assert_eq!(weak_scene_crf(15.0, Some(60.0), 95.0, 14.0), Some(14.0));
        assert_eq!(weak_scene_crf(14.0, Some(60.0), 95.0, 14.0), None);
    }

    #[test]
    fn plans_evenly_spaced_sample_timestamps() {
        let probe_hd = sample_probe(2400.0, 1920, 1080);
        let (ts_bal, dur_bal) = plan_sample_timestamps(&probe_hd, SearchSpeed::Balanced);
        assert_eq!(ts_bal.len(), 4);
        assert!((dur_bal - 10.0).abs() < 0.01);
        assert!(ts_bal[0] > 400.0 && ts_bal[3] < 2000.0);

        let (ts_fast, dur_fast) = plan_sample_timestamps(&probe_hd, SearchSpeed::Fast);
        assert_eq!(ts_fast.len(), 3);
        assert!((dur_fast - 8.0).abs() < 0.01);
    }

    #[test]
    fn parses_vmaf_and_xpsnr_scores_from_ffmpeg_stderr() {
        let vmaf_log = "[Parsed_libvmaf_2 @ 000001] VMAF score: 95.842100\n";
        assert!((parse_vmaf_score(vmaf_log).unwrap() - 95.8421).abs() < 0.0001);

        let xpsnr_log = "[Parsed_xpsnr_2 @ 000001] XPSNR  y: 43.2500  u: 47.1000  v: 48.0200\n";
        assert!((parse_xpsnr_score(xpsnr_log).unwrap() - 43.25).abs() < 0.0001);

        let xpsnr_inf = "XPSNR  y: inf  u: 51.2000  v: inf\n";
        assert!((parse_xpsnr_score(xpsnr_inf).unwrap() - 51.2).abs() < 0.0001);
    }

    #[test]
    fn interpolates_next_crf_towards_target() {
        // CRF 20 -> VMAF 98.0, CRF 40 -> VMAF 90.0; Ziel 96.0 liegt bei CRF 25
        let tried = vec![(20, 98.0), (40, 90.0)];
        let next = pick_next_crf(21, 39, 96.0, &tried).expect("Nächster CRF");
        assert_eq!(next, 25);
    }

    #[test]
    fn builds_nvenc_and_vmaf_filtergraph_correctly() {
        let mut settings = AppSettings::default();
        settings.encoder_profile = EncoderProfile::Uhq;
        settings.aq_strength = 8;
        let enc = ResolvedEncoder {
            ffmpeg_name: "av1_nvenc",
            codec: VideoCodec::Av1,
            backend: EncoderBackend::Nvenc,
        };
        let probe = sample_probe(3600.0, 3840, 2160);
        let args = build_ffmpeg_sample_encode_args(28.0, enc, &settings, false, Some(&probe));
        assert!(args.windows(2).any(|w| w == ["-hwaccel", "cuda"]));
        assert!(args.windows(2).any(|w| w == ["-c:v", "av1_nvenc"]));
        assert!(args.windows(2).any(|w| w == ["-tune", "uhq"]));
        assert!(args.windows(2).any(|w| w == ["-fps_mode", "vfr"]));
        assert!(args.windows(2).any(|w| w == ["-enc_time_base:v", "demux"]));
        assert!(args.windows(2).any(|w| w == ["-cq", "28"]));
        assert!(args.windows(2).any(|w| w == ["-f", "matroska"]));
        assert_eq!(args.last().unwrap(), "pipe:1");

        let fg = build_metric_filtergraph(&settings, false, Some(&probe), FramePairing::Index);
        assert!(fg.contains("libvmaf="));
        assert!(fg.contains("n_subsample=3"));
        assert!(fg.contains("model=version=vmaf_4k_v0.6.1"));
        // Encode und Referenz werden nach Bildnummer gepaart, nicht nach (unsauberen) Zeitstempeln.
        assert!(fg.starts_with("[0:v]settb=1/1000,setpts=N*40[dist];[1:v]settb=1/1000,setpts=N*40[ref]"));
        assert!(!fg.contains("PTS-STARTPTS"));
        let fg_interlaced = build_metric_filtergraph(&settings, true, Some(&probe), FramePairing::Index);
        assert!(fg_interlaced.contains("bwdif=mode=0:parity=-1:deint=1,settb=1/1000,setpts=N*40[ref]"));

        // 720p wird für VMAF wie bei ab-av1 auf 1080p hochgerechnet (beide Seiten)
        let probe_720 = sample_probe(1200.0, 1280, 720);
        let fg_720 = build_metric_filtergraph(&settings, false, Some(&probe_720), FramePairing::Index);
        let up = "scale=round(iw*1.500000/2)*2:round(ih*1.500000/2)*2:flags=bicubic,";
        assert!(fg_720.starts_with(&format!(
            "[0:v]{up}settb=1/1000,setpts=N*40[dist];[1:v]{up}settb=1/1000,setpts=N*40[ref]"
        )));
        let fg_720_int = build_metric_filtergraph(&settings, true, Some(&probe_720), FramePairing::Index);
        assert!(fg_720_int.contains(&format!("bwdif=mode=0:parity=-1:deint=1,{up}")));
        // SD wird in echter Größe gemessen (Hochrechnen höchstens 1,5-fach)
        let probe_sd = sample_probe(1200.0, 640, 480);
        let fg_sd = build_metric_filtergraph(&settings, false, Some(&probe_sd), FramePairing::Index);
        assert!(!fg_sd.contains("scale="));
        assert_eq!(vmaf_upscale_factor(720, 1280, false), Some(1.5));
        assert_eq!(vmaf_upscale_factor(1080, 1920, false), None);
        assert_eq!(vmaf_upscale_factor(640, 480, false), None);
        assert_eq!(vmaf_upscale_factor(320, 240, false), None);
        assert_eq!(vmaf_upscale_factor(960, 540, false), None);
        assert_eq!(vmaf_upscale_factor(1280, 536, false), Some(1.5));
        assert_eq!(vmaf_upscale_factor(1920, 1080, false), None);
        assert_eq!(vmaf_upscale_factor(1280, 720, false), Some(1.5));
        assert_eq!(vmaf_upscale_factor(3840, 2160, true), None);
        assert_eq!(vmaf_upscale_factor(3000, 1600, true), Some(1.28));
    }

    #[test]
    fn pre_encode_limit_has_margin_for_prediction_errors() {
        let mut settings = AppSettings {
            min_savings_percent: 8.0,
            ..AppSettings::default()
        };
        // Vorab erst überspringen, wenn die Vorhersage mehr als 2 % größer als das Original ist
        assert!((pre_encode_max_encoded_pct(&settings) - 102.0).abs() < 1e-9);
        settings.min_savings_percent = 30.0;
        assert!((pre_encode_max_encoded_pct(&settings) - 80.0).abs() < 1e-9);
        settings.min_savings_percent = 0.0;
        assert!((pre_encode_max_encoded_pct(&settings) - 110.0).abs() < 1e-9);
    }

    #[test]
    fn respects_ram_threshold_and_duration_for_sample_search() {
        let short_probe = sample_probe(15.0, 1920, 1080);
        assert!(!can_use_ram_sample_search(&short_probe, 32 * 1024 * 1024 * 1024));

        let long_probe = sample_probe(1200.0, 1920, 1080);
        assert!(!can_use_ram_sample_search(&long_probe, 512 * 1024 * 1024));
        if cfg!(windows) {
            assert!(can_use_ram_sample_search(&long_probe, 16 * 1024 * 1024 * 1024));
        }
    }

    #[test]
    fn subsampling_never_uses_even_steps() {
        for speed in [SearchSpeed::Fast, SearchSpeed::Balanced, SearchSpeed::Thorough] {
            for (is_4k, is_hd) in [(false, false), (false, true), (true, true)] {
                if let Some(n) = vmaf_subsample(speed, is_4k, is_hd) {
                    assert_eq!(n % 2, 1, "{speed:?}");
                }
            }
        }
    }

    #[test]
    fn reads_decoded_frame_counts_of_both_inputs() {
        let log = "\
[in#0/matroska,webm @ 0001]   Input stream #0:0 (video): 199 packets read (3389265 bytes); 199 frames decoded; 0 decode errors; \n\
[in#1/matroska,webm @ 0002]   Input stream #1:0 (video): 202 packets read (2933570 bytes); 202 frames decoded; 0 decode errors; \n";
        assert_eq!(parse_decoded_frames(log), Some((199, 202)));
        assert_eq!(parse_decoded_frames("VMAF score: 98.1"), None);
    }

    /// Echte Messung über die Named Pipes: Im Encode fehlt ein Bild.
    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "braucht ffmpeg im PATH"]
    async fn a_missing_frame_does_not_ruin_the_score() {
        let ffmpeg = crate::media::tools::resolve_binary("", "ffmpeg").expect("ffmpeg");
        let dir = tempfile::tempdir().unwrap();
        let encode = |name: &str, filter: &str| {
            let path = dir.path().join(name);
            let ok = std::process::Command::new(&ffmpeg)
                .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=640x360:r=25:d=6"])
                .args(["-vf", filter, "-fps_mode", "vfr", "-c:v", "libx264", "-crf", "16"])
                .arg(&path)
                .status()
                .unwrap()
                .success();
            assert!(ok);
            std::fs::read(path).unwrap()
        };
        let reference = encode("ref.mkv", "null");
        let gap = encode("gap.mkv", "select=not(eq(n\\,60))");
        let settings = AppSettings::default();
        let (_tx, mut rx) = watch::channel(false);
        let (good, weakest) = score_sample_in_ram(&ffmpeg, &reference, &reference, &settings, false, None, false, &mut rx)
            .await
            .unwrap();
        let (fixed, unknown) = score_sample_in_ram(&ffmpeg, &gap, &reference, &settings, false, None, false, &mut rx)
            .await
            .unwrap();
        assert!(good - fixed < 2.0, "ohne Lücke {good}, mit Lücke {fixed}");
        // Werte je Bild kommen über die dritte Pipe an, bei verrutschten Bildern zählen sie nicht.
        let weakest = weakest.expect("Bildwerte über die Pipe");
        assert!(weakest > 90.0 && weakest <= good + 0.5, "Schnitt {good}, schwächste {weakest}");
        assert_eq!(unknown, None);
    }

    /// Ganze Suche mit echten Ausschnitten: `BITCRIMP_TEST_SAMPLES` = Dateien, getrennt durch `;`.
    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "braucht ffmpeg, NVENC und echte Ausschnitte"]
    async fn live_search_with_real_samples() {
        let Ok(list) = std::env::var("BITCRIMP_TEST_SAMPLES") else {
            return;
        };
        let ffmpeg = crate::media::tools::resolve_binary("", "ffmpeg").expect("ffmpeg");
        let ffprobe = crate::media::tools::resolve_binary("", "ffprobe").expect("ffprobe");
        let files: Vec<&str> = list.split(';').collect();
        let probe = crate::media::ffprobe::probe_file(&ffprobe, Path::new(files[0])).await.unwrap();
        let samples: Vec<Vec<u8>> = files.iter().map(|f| std::fs::read(f).unwrap()).collect();
        let set = RamSampleSet {
            total_bytes: samples.iter().map(Vec::len).sum(),
            samples,
            sample_duration_secs: 10.0,
        };
        let encoder = ResolvedEncoder {
            codec: VideoCodec::Av1,
            backend: EncoderBackend::Nvenc,
            ffmpeg_name: "av1_nvenc",
        };
        for (speed, protect) in [
            (SearchSpeed::Fast, true),
            (SearchSpeed::Balanced, true),
            (SearchSpeed::Thorough, false),
            (SearchSpeed::Thorough, true),
        ] {
            // `BITCRIMP_TEST_SPEED=thorough` misst nur die gründliche Suche mit Schutz.
            if std::env::var("BITCRIMP_TEST_SPEED").is_ok_and(|only| {
                !(protect && only.eq_ignore_ascii_case(&format!("{speed:?}")))
            }) {
                continue;
            }
            let settings = AppSettings {
                search_speed: speed,
                protect_weak_scenes: protect,
                ..AppSettings::default()
            };
            let (_tx, mut rx) = watch::channel(false);
            let started = Instant::now();
            let outcome =
                run_ram_crf_search(&ffmpeg, &set, encoder, &settings, false, &probe, &mut rx, |_| {})
                    .await
                    .unwrap();
            let CrfSearchOutcome::Found(found) = outcome else {
                panic!("kein CQ gefunden");
            };
            let tried: Vec<_> = found
                .attempts
                .iter()
                .map(|a| format!("{}={:.2}", a.crf, a.vmaf.unwrap_or_default()))
                .collect();
            println!(
                "{speed:?} Schutz={protect}: CQ {} VMAF {:.2} Größe {} in {:.0?} | {}",
                found.best.crf,
                found.best.vmaf.unwrap_or_default(),
                found.best.predicted_encode_size,
                started.elapsed(),
                tried.join(" ")
            );
            assert!(found.best.vmaf.unwrap() >= settings.vmaf_target);
        }
    }

    /// Sucht auf einer gedachten Kurve und liefert Ergebnis und Zahl der Versuche.
    fn search_on_curve(score: impl Fn(i32) -> f64, target: f64) -> (Option<i32>, usize) {
        let (mut lo, mut hi) = (14, 48);
        let mut tried = Vec::new();
        let mut best = None;
        for _ in 0..8 {
            let Some(crf) = pick_next_crf(lo, hi, target, &tried) else { break };
            assert!((lo..=hi).contains(&crf) && !tried.iter().any(|(c, _)| *c == crf));
            tried.push((crf, score(crf)));
            if score(crf) >= target {
                best = best.max(Some(crf));
                lo = crf + 1;
            } else {
                hi = crf - 1;
            }
        }
        (best, tried.len())
    }

    #[test]
    fn search_always_finds_the_highest_step_that_reaches_the_target() {
        for slope in [0.15, 0.3, 0.5, 0.7, 1.0, 1.6, 2.5] {
            for curve in [0.0, 0.01, 0.03] {
                for best in 14..=48 {
                    // Bei `best` knapp erreicht, eine Stufe darüber knapp verfehlt.
                    let score = |crf: i32| {
                        let d = f64::from(crf - best) - 0.5;
                        95.0 - slope * d - curve * d * d.abs()
                    };
                    let (found, tries) = search_on_curve(score, 95.0);
                    assert_eq!(found, Some(best), "Steigung {slope}, Krümmung {curve}");
                    assert!(tries <= 7, "{tries} Versuche bei {best}, {slope}, {curve}");
                }
            }
        }
    }

    #[test]
    fn decodes_on_the_gpu_only_when_the_result_is_identical() {
        let encoder = |backend| ResolvedEncoder {
            codec: VideoCodec::Av1,
            backend,
            ffmpeg_name: "av1_nvenc",
        };
        let mut probe = sample_probe(600.0, 1920, 1080);
        probe.video_codec = "h264".to_string();
        assert!(decode_on_gpu(encoder(EncoderBackend::Nvenc), false, Some(&probe)));
        assert!(!decode_on_gpu(encoder(EncoderBackend::Nvenc), true, Some(&probe)));
        assert!(!decode_on_gpu(encoder(EncoderBackend::Cpu), false, Some(&probe)));
        // Alte Formate dürfen je nach Decoder leicht abweichen.
        probe.video_codec = "mpeg4".to_string();
        assert!(!decode_on_gpu(encoder(EncoderBackend::Nvenc), false, Some(&probe)));
    }

    #[test]
    fn stops_only_when_the_file_can_never_get_small_enough() {
        // Ziel verfehlt und schon zu groß: Mehr Qualität macht die Datei nur größer.
        assert!(cannot_save_enough(94.0, 95.0, 101.0, 98.0));
        // Ziel erreicht: Ein höherer CQ kann die Datei noch klein genug machen.
        assert!(!cannot_save_enough(96.0, 95.0, 101.0, 98.0));
        // Noch Platz bis zur Grenze.
        assert!(!cannot_save_enough(94.0, 95.0, 90.0, 98.0));
    }

    #[test]
    fn refines_between_whole_steps() {
        let next = |tried: &[(f64, f64)]| pick_refined_crf(0.25, 95.0, tried);
        // Genau in der Mitte: 0,5 dazu.
        assert_eq!(next(&[(30.0, 95.4), (31.0, 94.6)]), Some(30.5));
        // Schon knapp am Ziel: kein Gewinn mehr möglich.
        assert_eq!(next(&[(30.0, 95.1), (31.0, 94.3)]), None);
        // Zwischenwert verfehlt: mit den engeren Grenzen weiter.
        assert_eq!(next(&[(30.0, 95.6), (31.0, 94.9), (30.75, 94.95)]), Some(30.5));
        // Nachbar darüber nie getestet oder Ziel nie erreicht: nichts zu verfeinern.
        assert_eq!(next(&[(30.0, 95.4), (34.0, 93.0)]), None);
        assert_eq!(next(&[(30.0, 94.0)]), None);
        // Encoder mit ganzen Stufen
        assert_eq!(pick_refined_crf(1.0, 95.0, &[(30.0, 95.4), (31.0, 94.6)]), None);
    }
}
