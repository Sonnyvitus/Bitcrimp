use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex as StdMutex, OnceLock};

use regex::Regex;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::sync::watch;

use crate::error::AppError;
use crate::media::resolution::{is_hd_for_vmaf, uses_4k_vmaf_model};
use crate::media::encoders::ResolvedEncoder;
use crate::media::ffprobe::ProbeResult;
use crate::media::tools::silent_command;
use crate::models::{
    AppSettings, AudioMode, EncoderBackend, EncoderProfile, OutputFormat, QualityMetric,
    SearchSpeed, VideoCodec,
};

/// Einzelner Stichproben-Versuch aus `ab-av1 crf-search --stdout-format json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SampleAttempt {
    pub crf: f64,
    pub from_cache: bool,
    pub predicted_encode_percent: f64,
    pub predicted_encode_seconds: f64,
    pub predicted_encode_size: u64,
    pub vmaf: Option<f64>,
    pub xpsnr: Option<f64>,
}

impl SampleAttempt {
    /// Liefert den Qualitätsscore für die konfigurierte Metrik.
    pub fn score_for(&self, metric: QualityMetric) -> Option<f64> {
        match metric {
            QualityMetric::Vmaf => self.vmaf,
            QualityMetric::Xpsnr => self.xpsnr,
        }
    }

    /// Berechnet die geschätzte Platzersparnis in Prozent (negativ = größer als Original).
    pub fn predicted_savings_pct(&self) -> f64 {
        (100.0 - self.predicted_encode_percent).clamp(-100.0, 100.0)
    }
}

/// Präzise Diagnose, warum `ab-av1 crf-search` keinen passenden CQ-Wert gefunden hat.
#[derive(Debug, Clone, PartialEq)]
pub enum CrfSearchSkipDiagnosis {
    InsufficientSavings {
        predicted_savings_pct: Option<f64>,
        best_qualifying_attempt: Option<SampleAttempt>,
    },
    QualityTargetUnreachable {
        best_attempt: SampleAttempt,
        best_score: f64,
    },
}

/// Wertet alle Stichproben-Versuche nach einem `crf-search-error` aus, um Widersprüche
/// (z. B. hohe Ersparnis eines unterlegenen Versuchs unterhalb des Qualitätsziels) zu verhindern.
pub fn diagnose_failed_crf_search(
    attempts: &[SampleAttempt],
    settings: &AppSettings,
) -> CrfSearchSkipDiagnosis {
    let target = match settings.quality_metric {
        QualityMetric::Vmaf => settings.vmaf_target,
        QualityMetric::Xpsnr => settings.xpsnr_target,
    };

    let best_qualifying = attempts
        .iter()
        .filter(|a| {
            a.score_for(settings.quality_metric)
                .is_some_and(|s| s.is_finite() && s >= target)
        })
        .min_by(|a, b| {
            a.predicted_encode_percent
                .total_cmp(&b.predicted_encode_percent)
                .then_with(|| a.crf.total_cmp(&b.crf))
        });

    if let Some(best_q) = best_qualifying {
        let pct = best_q.predicted_savings_pct();
        let safe_pct = (pct < settings.min_savings_percent).then_some(pct);
        return CrfSearchSkipDiagnosis::InsufficientSavings {
            predicted_savings_pct: safe_pct,
            best_qualifying_attempt: Some(best_q.clone()),
        };
    }

    let best_overall = attempts
        .iter()
        .filter_map(|a| {
            a.score_for(settings.quality_metric)
                .filter(|s| s.is_finite())
                .map(|s| (a, s))
        })
        .max_by(|(a, sa), (b, sb)| sa.total_cmp(sb).then_with(|| b.crf.total_cmp(&a.crf)));

    if let Some((best_attempt, best_score)) = best_overall {
        // Schon mit zu wenig Qualität zu groß: Es scheitert an der Ersparnis, nicht am Ziel.
        if best_attempt.predicted_encode_percent
            > crate::media::ram_crf::pre_encode_max_encoded_pct(settings)
        {
            return CrfSearchSkipDiagnosis::InsufficientSavings {
                predicted_savings_pct: Some(best_attempt.predicted_savings_pct()),
                best_qualifying_attempt: None,
            };
        }
        return CrfSearchSkipDiagnosis::QualityTargetUnreachable {
            best_attempt: best_attempt.clone(),
            best_score,
        };
    }

    CrfSearchSkipDiagnosis::InsufficientSavings {
        predicted_savings_pct: None,
        best_qualifying_attempt: None,
    }
}

/// Erfolgreiches Ergebnis einer `ab-av1 crf-search`-Voranalyse.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CrfSearchResult {
    pub best: SampleAttempt,
    pub attempts: Vec<SampleAttempt>,
    pub predicted_savings_pct: f64,
}

/// Gesamtausgang der `crf-search`-Voranalyse.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum CrfSearchOutcome {
    Found(CrfSearchResult),
    InsufficientSavings {
        message: String,
        last_attempt: Option<SampleAttempt>,
        predicted_savings_pct: Option<f64>,
        attempts: Vec<SampleAttempt>,
    },
}

/// Live-Fortschritt während der `ab-av1 crf-search`-Voranalyse.
#[derive(Debug, Clone, Default)]
pub struct CrfSearchProgress {
    pub completed_samples: usize,
    pub latest_sample: Option<SampleAttempt>,
    pub sample_pct: Option<f64>,
    pub fps: Option<f64>,
}

/// Bildet Stichproben-Anzahl + aktuellen Stichproben-Fortschritt weich auf 0–95 % ab.
pub fn estimate_crf_search_progress_pct(
    completed_samples: usize,
    current_sample_pct: Option<f64>,
) -> f64 {
    const CHECKPOINTS: &[f64] = &[0.0, 22.0, 42.0, 60.0, 76.0, 88.0, 94.0];
    let idx = completed_samples.min(CHECKPOINTS.len() - 2);
    let start = CHECKPOINTS[idx];
    let end = CHECKPOINTS[idx + 1];
    let frac = current_sample_pct.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0;
    (start + (end - start) * frac).clamp(0.0, 95.0)
}

/// Fortschritts-Metrik während des Encodes (vorbereitet für Live-UI in Phase 3).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EncodeProgress {
    pub fps: Option<f64>,
    pub progress_pct: Option<f64>,
    pub eta_secs: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct RawNdjsonLine {
    #[serde(rename = "type")]
    event_type: String,
    crf: Option<f64>,
    from_cache: Option<bool>,
    predicted_encode_percent: Option<f64>,
    predicted_encode_seconds: Option<f64>,
    predicted_encode_size: Option<u64>,
    vmaf: Option<f64>,
    xpsnr: Option<f64>,
    message: Option<String>,
}

fn to_sample_attempt(raw: &RawNdjsonLine) -> Result<SampleAttempt, AppError> {
    Ok(SampleAttempt {
        crf: raw
            .crf
            .ok_or_else(|| AppError::Internal("ab-av1 JSON fehlt 'crf'".to_string()))?,
        from_cache: raw.from_cache.unwrap_or(false),
        predicted_encode_percent: raw.predicted_encode_percent.ok_or_else(|| {
            AppError::Internal("ab-av1 JSON fehlt 'predicted_encode_percent'".to_string())
        })?,
        predicted_encode_seconds: raw.predicted_encode_seconds.unwrap_or(0.0),
        predicted_encode_size: raw.predicted_encode_size.unwrap_or(0),
        vmaf: raw.vmaf,
        xpsnr: raw.xpsnr,
    })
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

fn push_encoder_common_args(
    args: &mut Vec<String>,
    encoder: ResolvedEncoder,
    settings: &AppSettings,
    interlaced: bool,
    probe: Option<&ProbeResult>,
) {
    let pix_fmt = if encoder.codec.supports_10bit() {
        "yuv420p10le"
    } else {
        "yuv420p"
    };

    match encoder.backend {
        EncoderBackend::Nvenc => {
            let preset = match settings.encoder_profile {
                EncoderProfile::Uhq => "p7",
                EncoderProfile::Hq => "p6",
            };
            let tune = if encoder.codec == VideoCodec::Av1
                && settings.encoder_profile == EncoderProfile::Uhq
            {
                "tune=uhq"
            } else {
                "tune=hq"
            };

            args.extend([
                "--preset".to_string(),
                preset.to_string(),
                "--pix-format".to_string(),
                pix_fmt.to_string(),
                "--enc".to_string(),
                tune.to_string(),
                "--enc".to_string(),
                "multipass=fullres".to_string(),
                "--enc".to_string(),
                "rc-lookahead=32".to_string(),
                "--enc".to_string(),
                "spatial-aq=1".to_string(),
                "--enc".to_string(),
                format!("aq-strength={}", settings.aq_strength),
                "--enc-input".to_string(),
                "hwaccel=cuda".to_string(),
            ]);
        }
        EncoderBackend::Qsv => {
            let preset = match settings.encoder_profile {
                EncoderProfile::Uhq => "slow",
                EncoderProfile::Hq => "medium",
            };
            args.extend([
                "--preset".to_string(),
                preset.to_string(),
                "--pix-format".to_string(),
                pix_fmt.to_string(),
            ]);
            if settings.encoder_profile == EncoderProfile::Uhq {
                if matches!(encoder.codec, VideoCodec::Av1 | VideoCodec::Hevc) {
                    args.extend(["--enc".to_string(), "extbrc=1".to_string()]);
                }
                if encoder.codec == VideoCodec::Av1 {
                    args.extend(["--enc".to_string(), "look_ahead_depth=32".to_string()]);
                }
            }
        }
        EncoderBackend::Amf => {
            let preset = match settings.encoder_profile {
                EncoderProfile::Uhq => "quality",
                EncoderProfile::Hq => "balanced",
            };
            args.extend([
                "--preset".to_string(),
                preset.to_string(),
                "--pix-format".to_string(),
                pix_fmt.to_string(),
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
                "--preset".to_string(),
                preset.to_string(),
                "--pix-format".to_string(),
                pix_fmt.to_string(),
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

        args.extend([
            "--enc".to_string(),
            format!("color_primaries={primaries}"),
        ]);
        if let Some(trc) = sanitize_color_transfer(p.color_transfer.as_deref()) {
            args.extend(["--enc".to_string(), format!("color_trc={trc}")]);
        }
        args.extend(["--enc".to_string(), format!("colorspace={space}")]);
    }

    // Deinterlacer und vollständige Farbangabe (siehe `color_tags`)
    if let Some(vf) = crate::media::color_tags::video_filter_chain(interlaced, probe) {
        args.extend(["--vfilter".to_string(), vf]);
    }
}

fn crf_search_range(
    encoder: ResolvedEncoder,
    speed: SearchSpeed,
) -> Option<(&'static str, &'static str, &'static str)> {
    match speed {
        SearchSpeed::Balanced => Some(match (encoder.codec, encoder.backend) {
            (VideoCodec::Av1, EncoderBackend::Cpu | EncoderBackend::Auto) => ("20", "48", "0.3"),
            (VideoCodec::Av1, _) => ("18", "44", "0.3"),
            (VideoCodec::Hevc, EncoderBackend::Cpu | EncoderBackend::Auto) => ("18", "34", "0.3"),
            (VideoCodec::Hevc, _) => ("18", "40", "0.3"),
            (VideoCodec::H264, EncoderBackend::Cpu | EncoderBackend::Auto) => ("16", "30", "0.3"),
            (VideoCodec::H264, _) => ("16", "36", "0.3"),
        }),
        SearchSpeed::Fast => Some(match (encoder.codec, encoder.backend) {
            (VideoCodec::Av1, EncoderBackend::Cpu | EncoderBackend::Auto) => ("22", "46", "0.5"),
            (VideoCodec::Av1, _) => ("20", "42", "0.5"),
            (VideoCodec::Hevc, EncoderBackend::Cpu | EncoderBackend::Auto) => ("20", "32", "0.5"),
            (VideoCodec::Hevc, _) => ("20", "38", "0.5"),
            (VideoCodec::H264, EncoderBackend::Cpu | EncoderBackend::Auto) => ("18", "28", "0.5"),
            (VideoCodec::H264, _) => ("18", "34", "0.5"),
        }),
        SearchSpeed::Thorough => None,
    }
}

/// Wählt abhängig von Modus und `ffprobe`-Spurdaten die optimalen Audio-Parameter.
pub fn push_audio_args(
    args: &mut Vec<String>,
    settings: &AppSettings,
    probe: Option<&ProbeResult>,
) {
    match settings.audio_mode {
        AudioMode::Passthrough => {
            args.extend(["--acodec".to_string(), "copy".to_string()]);
        }
        AudioMode::Opus96 => {
            args.extend([
                "--acodec".to_string(),
                "libopus".to_string(),
                "--enc".to_string(),
                "b:a=96k".to_string(),
                "--enc".to_string(),
                "ac=2".to_string(),
                "--enc".to_string(),
                "af=aresample=async=1".to_string(),
            ]);
        }
        AudioMode::Auto => {
            let Some(probe) = probe else {
                args.extend(["--acodec".to_string(), "copy".to_string()]);
                return;
            };
            match crate::media::audio_plan::auto_audio_plan(probe, settings) {
                crate::media::audio_plan::AutoAudioPlan::Copy => {
                    args.extend(["--acodec".to_string(), "copy".to_string()]);
                }
                crate::media::audio_plan::AutoAudioPlan::Opus { bitrate_bps, channels } => {
                    args.extend([
                        "--acodec".to_string(),
                        "libopus".to_string(),
                        "--enc".to_string(),
                        format!(
                            "b:a={}",
                            crate::media::audio_plan::AutoAudioPlan::bitrate_arg(bitrate_bps)
                        ),
                    ]);
                    if let Some(ch) = channels {
                        args.extend(["--enc".to_string(), format!("ac={ch}")]);
                    }
                    args.extend(["--enc".to_string(), "af=aresample=async=1".to_string()]);
                }
            }
        }
    }
}

/// Baut die CLI-Argumente für `ab-av1 crf-search` mit JSON-Ausgabe.
pub fn build_crf_search_args(
    input: &Path,
    temp_dir: &Path,
    encoder: ResolvedEncoder,
    settings: &AppSettings,
    interlaced: bool,
    probe: Option<&ProbeResult>,
) -> Vec<String> {
    let mut args = vec![
        "crf-search".to_string(),
        "--stdout-format".to_string(),
        "json".to_string(),
        "--cache".to_string(),
        "false".to_string(),
        "-e".to_string(),
        encoder.ffmpeg_name.to_string(),
        "-i".to_string(),
        input.to_string_lossy().into_owned(),
        "--temp-dir".to_string(),
        temp_dir.to_string_lossy().into_owned(),
    ];

    push_encoder_common_args(&mut args, encoder, settings, interlaced, probe);

    match settings.quality_metric {
        QualityMetric::Vmaf => {
            args.push("--min-vmaf".to_string());
            args.push(format!("{:.2}", settings.vmaf_target));
        }
        QualityMetric::Xpsnr => {
            args.push("--min-xpsnr".to_string());
            args.push(format!("{:.2}", settings.xpsnr_target));
        }
    }

    let max_encoded_percent = crate::media::ram_crf::pre_encode_max_encoded_pct(settings);
    args.push("--max-encoded-percent".to_string());
    args.push(format!("{max_encoded_percent:.2}"));

    let is_4k = probe.is_some_and(|p| uses_4k_vmaf_model(p.width, p.height));
    let is_hd = probe.is_some_and(|p| is_hd_for_vmaf(p.width, p.height));
    let duration = probe.map(|p| p.duration_secs).unwrap_or(0.0);

    // Gleiche VMAF-Messung wie die RAM-Voranalyse (`ram_crf::build_metric_filtergraph`):
    // klassisches v0.6.1-Modell (4K-Variante ab 3000x1600). Hochgerechnet wird nur bis 1,5-fach
    // (`ram_crf::vmaf_upscale_factor`): Das übernimmt ab-av1 selbst (`--vmaf-scale auto`), für
    // alles andere schalten wir es ab. Ohne festes Modell nähme ab-av1 ≥ 0.12 vmaf_v1.0.16.
    if settings.quality_metric == QualityMetric::Vmaf {
        let model = if is_4k { "vmaf_4k_v0.6.1" } else { "vmaf_v0.6.1" };
        args.extend(["--vmaf".to_string(), format!("model=version={model}")]);
        if let Some(p) = probe {
            let scale = match crate::media::ram_crf::vmaf_upscale_factor(p.width, p.height, is_4k) {
                None => Some("none"),
                // `auto` kennt nur Querformat und würde Hochkant gar nicht hochrechnen.
                Some(_) if p.height > p.width => {
                    Some(if is_4k { "2160x3840" } else { "1080x1920" })
                }
                Some(_) => None,
            };
            if let Some(scale) = scale {
                args.extend(["--vmaf-scale".to_string(), scale.to_string()]);
            }
        }
    }

    if settings.quality_metric == QualityMetric::Vmaf
        && let Some(n) = crate::media::ram_crf::vmaf_subsample(settings.search_speed, is_4k, is_hd)
    {
        args.extend(["--vmaf".to_string(), format!("n_subsample={n}")]);
    }

    let crf_step = crate::media::encoders::crf_step(encoder);
    if crf_step < 1.0 && settings.search_speed != SearchSpeed::Fast {
        args.extend(["--crf-increment".to_string(), crf_step.to_string()]);
    }

    match settings.search_speed {
        SearchSpeed::Balanced => {
            if duration <= 0.0 || duration >= 45.0 {
                let samples = if duration > 0.0 && duration < 900.0 {
                    3
                } else if is_4k || duration < 3600.0 {
                    4
                } else {
                    5
                };
                args.extend([
                    "--samples".to_string(),
                    samples.to_string(),
                    "--sample-duration".to_string(),
                    "10s".to_string(),
                ]);
            }
            if let Some((min_crf, max_crf, tolerance)) =
                crf_search_range(encoder, SearchSpeed::Balanced)
            {
                args.extend([
                    "--min-crf".to_string(),
                    min_crf.to_string(),
                    "--max-crf".to_string(),
                    max_crf.to_string(),
                    "--score-tolerance".to_string(),
                    tolerance.to_string(),
                ]);
            }
        }
        SearchSpeed::Fast => {
            if duration <= 0.0 || duration >= 45.0 {
                args.extend([
                    "--samples".to_string(),
                    "3".to_string(),
                    "--sample-duration".to_string(),
                    "8s".to_string(),
                ]);
            }
            if let Some((min_crf, max_crf, tolerance)) =
                crf_search_range(encoder, SearchSpeed::Fast)
            {
                args.extend([
                    "--min-crf".to_string(),
                    min_crf.to_string(),
                    "--max-crf".to_string(),
                    max_crf.to_string(),
                    "--score-tolerance".to_string(),
                    tolerance.to_string(),
                ]);
            }
        }
        SearchSpeed::Thorough => {
            // Klassisches ab-av1-Standardverhalten (--sample-every 12m, 20s, n_subsample=1, CRF 10..55).
        }
    }

    args
}

/// Baut die CLI-Argumente für den finalen `ab-av1 encode`-Lauf (`--verify --fail-fast`).
pub fn build_encode_args(
    input: &Path,
    output: &Path,
    crf: f64,
    encoder: ResolvedEncoder,
    settings: &AppSettings,
    interlaced: bool,
    probe: Option<&ProbeResult>,
) -> Vec<String> {
    let mut args = vec![
        "encode".to_string(),
        "-e".to_string(),
        encoder.ffmpeg_name.to_string(),
        "-i".to_string(),
        input.to_string_lossy().into_owned(),
        "-o".to_string(),
        output.to_string_lossy().into_owned(),
        "--crf".to_string(),
        format!("{crf:.2}"),
        "--verify".to_string(),
        "--fail-fast".to_string(),
    ];

    push_encoder_common_args(&mut args, encoder, settings, interlaced, probe);
    push_audio_args(&mut args, settings, probe);

    if settings.output_format == OutputFormat::Mp4 {
        args.extend(["--enc".to_string(), "movflags=+faststart".to_string()]);
        if encoder.codec == VideoCodec::Hevc {
            args.extend(["--enc".to_string(), "tag:v=hvc1".to_string()]);
        }
        if let Some(p) = probe
            && p.subtitle_count > 0
        {
            if p.has_bitmap_subtitles {
                args.extend(["--enc".to_string(), "sn".to_string()]);
            } else {
                args.extend(["--enc".to_string(), "c:s=mov_text".to_string()]);
            }
        }
    }

    args
}

/// Parst die NDJSON-Ausgabe von `ab-av1 crf-search --stdout-format json`.
pub fn parse_crf_search_ndjson(stdout: &str) -> Result<CrfSearchOutcome, AppError> {
    let mut attempts = Vec::new();
    let mut terminal_done: Option<SampleAttempt> = None;
    let mut terminal_error: Option<String> = None;

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed: RawNdjsonLine = serde_json::from_str(trimmed)?;
        match parsed.event_type.as_str() {
            "sample-encode-done" => {
                attempts.push(to_sample_attempt(&parsed)?);
            }
            "crf-search-done" => {
                terminal_done = Some(to_sample_attempt(&parsed)?);
            }
            "crf-search-error" => {
                terminal_error = Some(
                    parsed
                        .message
                        .unwrap_or_else(|| "Kein geeigneter CRF-Wert gefunden".to_string()),
                );
            }
            _ => {
                // Unbekannte zukünftige Ereignistypen laut ab-av1-Spezifikation ignorieren.
            }
        }
    }

    if let Some(best) = terminal_done {
        let predicted_savings_pct = (100.0 - best.predicted_encode_percent).clamp(-100.0, 100.0);
        return Ok(CrfSearchOutcome::Found(CrfSearchResult {
            best,
            attempts,
            predicted_savings_pct,
        }));
    }

    if let Some(message) = terminal_error {
        let last_attempt = attempts.last().cloned();
        let predicted_savings_pct = last_attempt
            .as_ref()
            .map(|a| (100.0 - a.predicted_encode_percent).clamp(-100.0, 100.0));
        return Ok(CrfSearchOutcome::InsufficientSavings {
            message,
            last_attempt,
            predicted_savings_pct,
            attempts,
        });
    }

    Err(AppError::Internal(
        "ab-av1 crf-search lieferte kein abschließendes JSON-Ergebnis".to_string(),
    ))
}

fn fps_eq_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\bfps\s*=\s*([0-9]+(?:\.[0-9]+)?)").expect("Gültige FPS-Eq-Regex")
    })
}

fn fps_suffix_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)([0-9]+(?:\.[0-9]+)?)\s*fps\b").expect("Gültige FPS-Suffix-Regex")
    })
}

fn time_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"time=\s*(\d{2}):(\d{2}):(\d{2}(?:\.\d+)?)").expect("Gültige Time-Regex")
    })
}

fn speed_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"speed=\s*([0-9]+(?:\.[0-9]+)?)x").expect("Gültige Speed-Regex")
    })
}

fn percent_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(\d+(?:\.\d+)?)\s*%").expect("Gültige Prozent-Regex"))
}

fn eta_anchor_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:eta|remaining)\b[:=\s]*(.+)$").expect("Gültige ETA-Anchor-Regex")
    })
}

fn eta_hms_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?:(\d+):)?(\d{1,2}):(\d{2})\b").expect("Gültige ETA-HMS-Regex")
    })
}

fn eta_units_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b(\d+)\s*(hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s)\b")
            .expect("Gültige ETA-Units-Regex")
    })
}

fn parse_eta_text(line: &str) -> Option<i64> {
    let tail = eta_anchor_regex()
        .captures(line)?
        .get(1)?
        .as_str()
        .trim_start();

    if let Some(caps) = eta_hms_regex().captures(tail) {
        let h: i64 = caps
            .get(1)
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(0);
        let m: i64 = caps[2].parse().ok()?;
        let s: i64 = caps[3].parse().ok()?;
        return Some(h * 3600 + m * 60 + s);
    }

    let mut total = 0_i64;
    let mut matched = false;
    let mut expected_pos = 0usize;
    for caps in eta_units_regex().captures_iter(tail) {
        let full = caps.get(0)?;
        if !tail[expected_pos..full.start()].trim().is_empty() {
            break;
        }
        let val: i64 = caps[1].parse().ok()?;
        let unit = caps[2].to_ascii_lowercase();
        let mult = if unit.starts_with('h') {
            3600
        } else if unit.starts_with('m') {
            60
        } else {
            1
        };
        total += val * mult;
        matched = true;
        expected_pos = full.end();
    }

    matched.then_some(total)
}

/// Schätzt die verbleibende Dauer in Sekunden aus FPS/Video-Dauer oder bisheriger Laufzeit + Prozentfortschritt.
pub fn estimate_eta_secs(
    progress_pct: Option<f64>,
    elapsed_secs: f64,
    fps: Option<f64>,
    video_fps: Option<f64>,
    total_duration_secs: f64,
) -> Option<i64> {
    let pct = progress_pct?;
    if !pct.is_finite() || !(0.0..100.0).contains(&pct) {
        return None;
    }

    if let (Some(enc_fps), Some(src_fps)) = (fps, video_fps)
        && enc_fps > 0.5
        && src_fps > 0.5
        && total_duration_secs > 1.0
    {
        let remaining_video = total_duration_secs * (1.0 - pct / 100.0);
        let speed = enc_fps / src_fps;
        return Some((remaining_video / speed).round().max(0.0) as i64);
    }

    if pct >= 1.0 && elapsed_secs >= 2.0 {
        return Some((elapsed_secs * (100.0 - pct) / pct).round().max(0.0) as i64);
    }

    None
}

/// Parst Fortschritt, FPS und ETA aus einer `ab-av1`- / `ffmpeg`-`stderr`-Zeile.
pub fn parse_encode_progress_line(line: &str, total_duration_secs: f64) -> Option<EncodeProgress> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    let fps = fps_eq_regex()
        .captures(trimmed)
        .or_else(|| fps_suffix_regex().captures(trimmed))
        .and_then(|caps| caps.get(1).and_then(|m| m.as_str().parse::<f64>().ok()));

    let encoded_secs = time_regex().captures(trimmed).and_then(|caps| {
        let h: f64 = caps[1].parse().ok()?;
        let m: f64 = caps[2].parse().ok()?;
        let s: f64 = caps[3].parse().ok()?;
        Some(h * 3600.0 + m * 60.0 + s)
    });

    let pct_from_bar = percent_regex()
        .captures(trimmed)
        .and_then(|c| c[1].parse::<f64>().ok())
        .map(|p| p.clamp(0.0, 100.0));

    let progress_pct = pct_from_bar.or_else(|| {
        if total_duration_secs > 0.0 {
            encoded_secs.map(|sec| ((sec / total_duration_secs) * 100.0).clamp(0.0, 100.0))
        } else {
            None
        }
    });

    let speed = speed_regex()
        .captures(trimmed)
        .and_then(|c| c[1].parse::<f64>().ok())
        .filter(|s| *s > 0.0);

    let eta_secs = match (encoded_secs, speed) {
        (Some(enc), Some(spd)) if total_duration_secs > enc => {
            Some(((total_duration_secs - enc) / spd).round() as i64)
        }
        _ => None,
    }
    .or_else(|| parse_eta_text(trimmed));

    if fps.is_none() && progress_pct.is_none() && eta_secs.is_none() {
        return None;
    }

    Some(EncodeProgress {
        fps,
        progress_pct,
        eta_secs,
    })
}

async fn wait_for_cancel(cancel_rx: &mut watch::Receiver<bool>) {
    while !*cancel_rx.borrow_and_update() {
        if cancel_rx.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

/// Führt `ab-av1 crf-search` abbrechbar aus, meldet Live-Stichproben und wertet NDJSON aus.
#[allow(clippy::too_many_arguments)]
pub async fn run_crf_search_cancellable_with_progress<F>(
    ab_av1_bin: &Path,
    input: &Path,
    temp_dir: &Path,
    encoder: ResolvedEncoder,
    settings: &AppSettings,
    interlaced: bool,
    probe: Option<&ProbeResult>,
    cancel_rx: &mut watch::Receiver<bool>,
    on_progress: F,
) -> Result<CrfSearchOutcome, AppError>
where
    F: Fn(CrfSearchProgress) + Send + Sync + 'static,
{
    if *cancel_rx.borrow() {
        return Err(AppError::Cancelled);
    }

    let args = build_crf_search_args(input, temp_dir, encoder, settings, interlaced, probe);
    let mut cmd = silent_command(ab_av1_bin);
    cmd.args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd.spawn()?;
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let state = Arc::new(StdMutex::new(CrfSearchProgress::default()));
    let cb = Arc::new(on_progress);

    let state_stdout = Arc::clone(&state);
    let cb_stdout = Arc::clone(&cb);
    let stdout_task = tokio::spawn(async move {
        let mut collected = String::new();
        if let Some(pipe) = stdout_pipe {
            let mut lines = BufReader::new(pipe).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                collected.push_str(&line);
                collected.push('\n');

                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Ok(parsed) = serde_json::from_str::<RawNdjsonLine>(trimmed)
                    && parsed.event_type == "sample-encode-done"
                    && let Ok(attempt) = to_sample_attempt(&parsed)
                {
                    let snap = {
                        let mut guard = state_stdout.lock().expect("CRF-Search-Mutex");
                        guard.completed_samples += 1;
                        guard.latest_sample = Some(attempt);
                        guard.sample_pct = Some(0.0);
                        guard.clone()
                    };
                    cb_stdout(snap);
                }
            }
        }
        collected
    });

    let state_stderr = Arc::clone(&state);
    let cb_stderr = Arc::clone(&cb);
    let stderr_task = tokio::spawn(async move {
        let mut collected = String::new();
        if let Some(mut pipe) = stderr_pipe {
            let mut pending = String::new();
            let mut buf = [0_u8; 2048];
            while let Ok(read_len) = pipe.read(&mut buf).await {
                if read_len == 0 {
                    break;
                }
                let chunk = String::from_utf8_lossy(&buf[..read_len]);
                collected.push_str(&chunk);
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

                pending.push_str(&chunk);
                while let Some(pos) = pending.find(['\r', '\n']) {
                    let line: String = pending.drain(..=pos).collect();
                    if let Some(prog) = parse_encode_progress_line(&line, 0.0)
                        && (prog.progress_pct.is_some() || prog.fps.is_some())
                    {
                        let snap = {
                            let mut guard = state_stderr.lock().expect("CRF-Search-Mutex");
                            if prog.progress_pct.is_some() {
                                guard.sample_pct = prog.progress_pct;
                            }
                            if prog.fps.is_some() {
                                guard.fps = prog.fps;
                            }
                            guard.clone()
                        };
                        cb_stderr(snap);
                    }
                }
            }
        }
        collected
    });

    let status = tokio::select! {
        res = child.wait() => res?,
        _ = wait_for_cancel(cancel_rx) => {
            crate::media::tools::kill_child_process_tree(&mut child).await;
            stdout_task.abort();
            stderr_task.abort();
            return Err(AppError::Cancelled);
        }
    };

    let stdout = stdout_task.await.unwrap_or_default();
    let stderr = stderr_task.await.unwrap_or_default();

    if !stdout.trim().is_empty() {
        match parse_crf_search_ndjson(&stdout) {
            Ok(outcome) => return Ok(outcome),
            Err(parse_err) if status.success() => return Err(parse_err),
            Err(_) => {}
        }
    }

    if crate::media::tools::is_os_termination_exit_status(status) {
        return Err(AppError::Cancelled);
    }

    Err(AppError::Internal(format!(
        "ab-av1 crf-search fehlgeschlagen ({status}): {}",
        stderr.trim()
    )))
}

/// Führt `ab-av1 crf-search` abbrechbar aus und wertet NDJSON aus.
#[allow(clippy::too_many_arguments)]
pub async fn run_crf_search_cancellable(
    ab_av1_bin: &Path,
    input: &Path,
    temp_dir: &Path,
    encoder: ResolvedEncoder,
    settings: &AppSettings,
    interlaced: bool,
    probe: Option<&ProbeResult>,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<CrfSearchOutcome, AppError> {
    run_crf_search_cancellable_with_progress(
        ab_av1_bin,
        input,
        temp_dir,
        encoder,
        settings,
        interlaced,
        probe,
        cancel_rx,
        |_| {},
    )
    .await
}

/// Führt `ab-av1 crf-search` aus und wertet NDJSON auch bei Abbruch durch Mindestersparnis aus.
pub async fn run_crf_search(
    ab_av1_bin: &Path,
    input: &Path,
    temp_dir: &Path,
    encoder: ResolvedEncoder,
    settings: &AppSettings,
    interlaced: bool,
    probe: Option<&ProbeResult>,
) -> Result<CrfSearchOutcome, AppError> {
    let (_tx, mut rx) = watch::channel(false);
    run_crf_search_cancellable(
        ab_av1_bin,
        input,
        temp_dir,
        encoder,
        settings,
        interlaced,
        probe,
        &mut rx,
    )
    .await
}

/// Führt das finale Encoding via `ab-av1 encode` abbrechbar und mit Live-Fortschritt aus.
#[allow(clippy::too_many_arguments)]
pub async fn run_encode_cancellable<F>(
    ab_av1_bin: &Path,
    input: &Path,
    output_path: &Path,
    crf: f64,
    total_duration_secs: f64,
    encoder: ResolvedEncoder,
    settings: &AppSettings,
    interlaced: bool,
    probe: Option<&ProbeResult>,
    cancel_rx: &mut watch::Receiver<bool>,
    on_progress: F,
) -> Result<String, AppError>
where
    F: Fn(EncodeProgress) + Send + Sync + 'static,
{
    if *cancel_rx.borrow() {
        return Err(AppError::Cancelled);
    }

    let args = build_encode_args(input, output_path, crf, encoder, settings, interlaced, probe);
    let mut cmd = silent_command(ab_av1_bin);
    cmd.args(&args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd.spawn()?;
    let mut stderr_pipe = child.stderr.take();
    let mut tail_log = String::new();
    let mut pending = String::new();
    let mut buf = [0_u8; 2048];
    let mut last_fps: Option<f64> = None;
    let mut last_pct: Option<f64> = None;
    let mut last_eta: Option<i64> = None;

    if let Some(ref mut pipe) = stderr_pipe {
        loop {
            let read_len = tokio::select! {
                res = pipe.read(&mut buf) => res?,
                _ = wait_for_cancel(cancel_rx) => {
                    crate::media::tools::kill_child_process_tree(&mut child).await;
                    return Err(AppError::Cancelled);
                }
            };

            if read_len == 0 {
                break;
            }

            let chunk = String::from_utf8_lossy(&buf[..read_len]);
            tail_log.push_str(&chunk);
            if tail_log.len() > 16_384 {
                let drop_at = tail_log.len() - 16_384;
                if let Some(idx) = tail_log.char_indices().find(|(i, _)| *i >= drop_at).map(|(i, _)| i) {
                    tail_log.drain(..idx);
                }
            }

            pending.push_str(&chunk);
            while let Some(pos) = pending.find(['\r', '\n']) {
                let line: String = pending.drain(..=pos).collect();
                if let Some(progress) = parse_encode_progress_line(&line, total_duration_secs) {
                    if progress.fps.is_some() {
                        last_fps = progress.fps;
                    }
                    if progress.progress_pct.is_some() {
                        last_pct = progress.progress_pct;
                    }
                    if progress.eta_secs.is_some() {
                        last_eta = progress.eta_secs;
                    }
                    on_progress(EncodeProgress {
                        fps: last_fps,
                        progress_pct: last_pct,
                        eta_secs: last_eta,
                    });
                }
            }
        }
    }

    if !pending.trim().is_empty()
        && let Some(progress) = parse_encode_progress_line(&pending, total_duration_secs)
    {
        if progress.fps.is_some() {
            last_fps = progress.fps;
        }
        if progress.progress_pct.is_some() {
            last_pct = progress.progress_pct;
        }
        if progress.eta_secs.is_some() {
            last_eta = progress.eta_secs;
        }
        on_progress(EncodeProgress {
            fps: last_fps,
            progress_pct: last_pct,
            eta_secs: last_eta,
        });
    }

    let status = tokio::select! {
        res = child.wait() => res?,
        _ = wait_for_cancel(cancel_rx) => {
            crate::media::tools::kill_child_process_tree(&mut child).await;
            return Err(AppError::Cancelled);
        }
    };

    if !status.success() {
        if crate::media::tools::is_os_termination_exit_status(status) {
            return Err(AppError::Cancelled);
        }
        return Err(AppError::Internal(format!(
            "ab-av1 encode fehlgeschlagen ({status}): {}",
            tail_log.trim()
        )));
    }

    Ok(tail_log)
}

/// Führt das finale Encoding via `ab-av1 encode` inkl. `--verify` und `--fail-fast` aus.
#[allow(clippy::too_many_arguments)]
pub async fn run_encode(
    ab_av1_bin: &Path,
    input: &Path,
    output_path: &Path,
    crf: f64,
    encoder: ResolvedEncoder,
    settings: &AppSettings,
    interlaced: bool,
    probe: Option<&ProbeResult>,
) -> Result<String, AppError> {
    let (_tx, mut rx) = watch::channel(false);
    run_encode_cancellable(
        ab_av1_bin,
        input,
        output_path,
        crf,
        0.0,
        encoder,
        settings,
        interlaced,
        probe,
        &mut rx,
        |_| {},
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::SmartAudioSurround;

    #[test]
    fn parses_successful_crf_search_ndjson() {
        let ndjson = r#"
{"crf":37.5,"from_cache":false,"predicted_encode_percent":30.0,"predicted_encode_seconds":9.0,"predicted_encode_size":19469845,"type":"sample-encode-done","vmaf":90.38}
{"crf":29.75,"from_cache":true,"predicted_encode_percent":42.5,"predicted_encode_seconds":13.0,"predicted_encode_size":68549279,"type":"sample-encode-done","vmaf":95.62}
{"type":"future-progress-hint","percent":100}
{"crf":29.75,"from_cache":true,"predicted_encode_percent":42.5,"predicted_encode_seconds":13.0,"predicted_encode_size":68549279,"type":"crf-search-done","vmaf":95.62}
"#;

        let outcome = parse_crf_search_ndjson(ndjson).expect("NDJSON sollte gültig sein");
        match outcome {
            CrfSearchOutcome::Found(res) => {
                assert!((res.best.crf - 29.75).abs() < 0.001);
                assert_eq!(res.attempts.len(), 2);
                assert!((res.predicted_savings_pct - 57.5).abs() < 0.001);
                assert!(res.best.from_cache);
            }
            _ => panic!("Erwartet wurde CrfSearchOutcome::Found"),
        }
    }

    #[test]
    fn parses_insufficient_savings_crf_search_ndjson() {
        let ndjson = r#"
{"crf":18.0,"from_cache":false,"predicted_encode_percent":93.5,"predicted_encode_seconds":18.0,"predicted_encode_size":289016681,"type":"sample-encode-done","xpsnr":42.1}
{"message":"Failed to find a suitable crf","type":"crf-search-error"}
"#;

        let outcome = parse_crf_search_ndjson(ndjson).expect("Fehler-NDJSON sollte geparst werden");
        match outcome {
            CrfSearchOutcome::InsufficientSavings {
                message,
                last_attempt,
                predicted_savings_pct,
                attempts,
            } => {
                assert_eq!(message, "Failed to find a suitable crf");
                assert_eq!(attempts.len(), 1);
                assert!(last_attempt.is_some());
                assert!((predicted_savings_pct.unwrap() - 6.5).abs() < 0.001);
            }
            _ => panic!("Erwartet wurde CrfSearchOutcome::InsufficientSavings"),
        }
    }

    fn enc(codec: VideoCodec, backend: EncoderBackend) -> ResolvedEncoder {
        ResolvedEncoder {
            ffmpeg_name: crate::media::encoders::ffmpeg_encoder_name(codec, backend),
            codec,
            backend,
        }
    }

    #[test]
    fn builds_nvenc_10bit_args_with_valid_pix_format_flag() {
        let mut settings = AppSettings::default();
        settings.encoder_profile = EncoderProfile::Uhq;
        settings.quality_metric = QualityMetric::Vmaf;
        settings.vmaf_target = 95.5;
        settings.min_savings_percent = 12.0;
        settings.aq_strength = 8;

        let args = build_crf_search_args(
            Path::new(r"R:\Temp_Encode\job\in.mkv"),
            Path::new(r"R:\Temp_Encode\job"),
            enc(VideoCodec::Av1, EncoderBackend::Nvenc),
            &settings,
            true,
            None,
        );

        assert!(args.contains(&"--pix-format".to_string()));
        assert!(args.contains(&"yuv420p10le".to_string()));
        assert!(!args.contains(&"pix_fmt=p010le".to_string()));
        assert!(args.contains(&"tune=uhq".to_string()));
        assert!(args.contains(&"p7".to_string()));
        assert!(args.contains(&"bwdif=mode=0:parity=-1:deint=1".to_string()));
        assert!(args.contains(&"--min-vmaf".to_string()));
        // Minimum 12 % mit 10 Punkten Puffer für die Vorhersage: bis 98 % der Originalgröße
        assert!(args.contains(&"98.00".to_string()));
    }

    #[test]
    fn builds_encode_args_with_hq_xpsnr_and_passthrough() {
        let mut settings = AppSettings::default();
        settings.encoder_profile = EncoderProfile::Hq;
        settings.audio_mode = AudioMode::Passthrough;

        let args = build_encode_args(
            Path::new(r"C:\Temp_Encode\in.mkv"),
            Path::new(r"C:\Temp_Encode\out.mkv"),
            31.0,
            enc(VideoCodec::Av1, EncoderBackend::Nvenc),
            &settings,
            false,
            None,
        );

        assert!(args.contains(&"p6".to_string()));
        assert!(args.contains(&"tune=hq".to_string()));
        assert!(args.contains(&"--verify".to_string()));
        assert!(args.contains(&"--fail-fast".to_string()));
        assert!(args.contains(&"--acodec".to_string()));
        assert!(args.contains(&"copy".to_string()));
        assert!(!args.contains(&"af=aresample=async=1".to_string()));
        assert!(!args.contains(&"--vfilter".to_string()));
    }

    fn sample_probe_with_audio(streams: Vec<crate::media::ffprobe::AudioStreamInfo>, is_hdr: bool) -> ProbeResult {
        ProbeResult {
            path: "test.mkv".to_string(),
            file_size_bytes: 1_000_000,
            duration_secs: 60.0,
            bitrate: Some(8_000_000),
            width: 3840,
            height: 2160,
            video_stream_index: 0,
            has_attached_pic: false,
            video_codec: "hevc".to_string(),
            pix_fmt: Some("yuv420p10le".to_string()),
            fps: Some(24.0),
            audio_streams: streams,
            subtitle_count: 0,
            subtitle_streams: vec![],
            has_bitmap_subtitles: false,
            is_hdr,
            color_primaries: is_hdr.then(|| "bt2020".to_string()),
            color_transfer: is_hdr.then(|| "smpte2084".to_string()),
            color_space: is_hdr.then(|| "bt2020nc".to_string()),
            format_name: None,
            trim_to_secs: None,
            has_attachments: false,
            dolby_vision_profile: None,
        }
    }

    #[test]
    fn preserves_hdr_color_metadata_only_when_enabled() {
        let probe = sample_probe_with_audio(vec![], true);
        let mut settings = AppSettings::default();
        settings.preserve_hdr_metadata = true;

        let hdr_on = build_encode_args(
            Path::new("in.mkv"),
            Path::new("out.mkv"),
            28.0,
            enc(VideoCodec::Av1, EncoderBackend::Nvenc),
            &settings,
            false,
            Some(&probe),
        );
        assert!(hdr_on.contains(&"color_primaries=bt2020".to_string()));
        assert!(hdr_on.contains(&"color_trc=smpte2084".to_string()));
        assert!(hdr_on.contains(&"colorspace=bt2020nc".to_string()));

        settings.preserve_hdr_metadata = false;
        let hdr_off = build_encode_args(
            Path::new("in.mkv"),
            Path::new("out.mkv"),
            28.0,
            enc(VideoCodec::Av1, EncoderBackend::Nvenc),
            &settings,
            false,
            Some(&probe),
        );
        assert!(!hdr_off.iter().any(|a| a.starts_with("color_primaries=")));
        assert!(!hdr_off.iter().any(|a| a.starts_with("color_trc=")));
        assert!(!hdr_off.iter().any(|a| a.starts_with("colorspace=")));
    }

    #[test]
    fn smart_audio_selects_optimal_strategy_per_stream() {
        use crate::media::ffprobe::AudioStreamInfo;

        let mut settings = AppSettings::default();
        settings.audio_mode = AudioMode::Auto;
        settings.smart_audio_surround = SmartAudioSurround::Copy;

        // 1. Bereits Opus / kleines AAC (<= 128k Stereo) -> 1:1 kopieren
        let p_opus = sample_probe_with_audio(
            vec![AudioStreamInfo {
                index: 1,
                codec: "aac".to_string(),
                channels: Some(2),
                bitrate: Some(96_000),
                language: None,
            }],
            false,
        );
        let mut args = Vec::new();
        push_audio_args(&mut args, &settings, Some(&p_opus));
        assert_eq!(args, vec!["--acodec", "copy"]);
        assert!(!args.contains(&"af=aresample=async=1".to_string()));

        // 2. Mono MP3 -> Opus 64k Mono
        let p_mono = sample_probe_with_audio(
            vec![AudioStreamInfo {
                index: 1,
                codec: "mp3".to_string(),
                channels: Some(1),
                bitrate: Some(128_000),
                language: None,
            }],
            false,
        );
        let mut args = Vec::new();
        push_audio_args(&mut args, &settings, Some(&p_mono));
        assert!(args.contains(&"libopus".to_string()));
        assert!(args.contains(&"b:a=64k".to_string()));
        assert!(args.contains(&"ac=1".to_string()));
        assert!(args.contains(&"af=aresample=async=1".to_string()));

        // 3. Stereo AC3 -> Opus 112k Stereo
        let p_stereo = sample_probe_with_audio(
            vec![AudioStreamInfo {
                index: 1,
                codec: "ac3".to_string(),
                channels: Some(2),
                bitrate: Some(384_000),
                language: None,
            }],
            false,
        );
        let mut args = Vec::new();
        push_audio_args(&mut args, &settings, Some(&p_stereo));
        assert!(args.contains(&"b:a=112k".to_string()));
        assert!(args.contains(&"ac=2".to_string()));
        assert!(args.contains(&"af=aresample=async=1".to_string()));

        // 4. 5.1 DTS mit SmartAudioSurround::Copy -> 1:1 kopieren
        let p_51 = sample_probe_with_audio(
            vec![AudioStreamInfo {
                index: 1,
                codec: "dts".to_string(),
                channels: Some(6),
                bitrate: Some(1_536_000),
                language: None,
            }],
            false,
        );
        let mut args = Vec::new();
        push_audio_args(&mut args, &settings, Some(&p_51));
        assert_eq!(args, vec!["--acodec", "copy"]);
        assert!(!args.contains(&"af=aresample=async=1".to_string()));

        // 5. 5.1 DTS mit SmartAudioSurround::Opus -> Opus 256k ohne Stereo-Downmix
        settings.smart_audio_surround = SmartAudioSurround::Opus;
        let mut args = Vec::new();
        push_audio_args(&mut args, &settings, Some(&p_51));
        assert!(args.contains(&"libopus".to_string()));
        assert!(args.contains(&"b:a=256k".to_string()));
        assert!(args.contains(&"af=aresample=async=1".to_string()));
        assert!(!args.iter().any(|a| a.starts_with("ac=")));

        // 6. 7.1 TrueHD mit SmartAudioSurround::Opus -> Opus 320k
        let p_71 = sample_probe_with_audio(
            vec![AudioStreamInfo {
                index: 1,
                codec: "truehd".to_string(),
                channels: Some(8),
                bitrate: Some(4_500_000),
                language: None,
            }],
            false,
        );
        let mut args = Vec::new();
        push_audio_args(&mut args, &settings, Some(&p_71));
        assert!(args.contains(&"b:a=320k".to_string()));
        assert!(args.contains(&"af=aresample=async=1".to_string()));
    }

    #[test]
    fn parses_ffmpeg_and_ab_av1_progress_lines() {
        let ffmpeg_line =
            "frame= 1200 fps=142.5 q=-0.0 size=  12288kB time=00:00:50.00 bitrate=2013.3kbits/s speed=5.94x";
        let p1 = parse_encode_progress_line(ffmpeg_line, 100.0).expect("FFmpeg-Zeile parsen");
        assert!((p1.fps.unwrap() - 142.5).abs() < 0.01);
        assert!((p1.progress_pct.unwrap() - 50.0).abs() < 0.1);
        assert!(p1.eta_secs.is_some());

        let ab_line = "  42.3% [====>     ] 118.2 fps, eta 2m 15s";
        let p2 = parse_encode_progress_line(ab_line, 100.0).expect("ab-av1-Zeile parsen");
        assert!((p2.progress_pct.unwrap() - 42.3).abs() < 0.01);
        assert!((p2.fps.unwrap() - 118.2).abs() < 0.01);
        assert_eq!(p2.eta_secs, Some(135));

        let p3 = parse_encode_progress_line("eta 45s", 0.0).expect("eta 45s");
        assert_eq!(p3.eta_secs, Some(45));

        let p4 = parse_encode_progress_line("eta 01:23", 0.0).expect("eta 01:23");
        assert_eq!(p4.eta_secs, Some(83));

        let p5 = parse_encode_progress_line("eta 2 minutes", 0.0).expect("eta 2 minutes");
        assert_eq!(p5.eta_secs, Some(120));

        let p6 = parse_encode_progress_line("eta 1h 2m 3s", 0.0).expect("eta 1h 2m 3s");
        assert_eq!(p6.eta_secs, Some(3723));

        assert!(parse_encode_progress_line("Encoder ready.", 100.0).is_none());
    }

    #[test]
    fn builds_crf_search_args_for_search_speed_modes() {
        let mut probe_4k = sample_probe_with_audio(vec![], false);
        probe_4k.duration_secs = 2700.0; // 45 Min.

        // 1. Balanced (Standard) bei 4K
        let mut settings = AppSettings::default();
        settings.search_speed = SearchSpeed::Balanced;
        let balanced = build_crf_search_args(
            Path::new("in.mkv"),
            Path::new("tmp"),
            enc(VideoCodec::Av1, EncoderBackend::Nvenc),
            &settings,
            false,
            Some(&probe_4k),
        );
        assert!(balanced.windows(2).any(|w| w == ["--samples", "4"]));
        assert!(balanced.windows(2).any(|w| w == ["--sample-duration", "10s"]));
        assert!(balanced.windows(2).any(|w| w == ["--min-crf", "18"]));
        assert!(balanced.windows(2).any(|w| w == ["--max-crf", "44"]));
        assert!(balanced.windows(2).any(|w| w == ["--score-tolerance", "0.3"]));
        assert!(balanced.windows(2).any(|w| w == ["--vmaf", "n_subsample=3"]));
        // NVENC kennt Viertelstufen, SVT-AV1 nur ganze
        assert!(balanced.windows(2).any(|w| w == ["--crf-increment", "0.25"]));
        let svt = build_crf_search_args(
            Path::new("in.mkv"),
            Path::new("tmp"),
            enc(VideoCodec::Av1, EncoderBackend::Cpu),
            &settings,
            false,
            Some(&probe_4k),
        );
        assert!(!svt.contains(&"--crf-increment".to_string()));

        // 2. Fast bei 4K
        settings.search_speed = SearchSpeed::Fast;
        let fast = build_crf_search_args(
            Path::new("in.mkv"),
            Path::new("tmp"),
            enc(VideoCodec::Av1, EncoderBackend::Nvenc),
            &settings,
            false,
            Some(&probe_4k),
        );
        assert!(fast.windows(2).any(|w| w == ["--samples", "3"]));
        assert!(fast.windows(2).any(|w| w == ["--sample-duration", "8s"]));
        assert!(fast.windows(2).any(|w| w == ["--vmaf", "n_subsample=5"]));
        assert!(!fast.contains(&"--crf-increment".to_string()));

        // 3. Thorough -> klassischer ab-av1-Standard ohne Beschleunigungs-Flags
        settings.search_speed = SearchSpeed::Thorough;
        let thorough = build_crf_search_args(
            Path::new("in.mkv"),
            Path::new("tmp"),
            enc(VideoCodec::Av1, EncoderBackend::Nvenc),
            &settings,
            false,
            Some(&probe_4k),
        );
        assert!(!thorough.contains(&"--samples".to_string()));
        assert!(!thorough.iter().any(|a| a.starts_with("n_subsample")));
        assert!(!thorough.contains(&"--min-crf".to_string()));
        // Gleiches VMAF-Modell wie die RAM-Voranalyse, ohne Hochskalieren
        assert!(thorough.windows(2).any(|w| w == ["--vmaf", "model=version=vmaf_4k_v0.6.1"]));
        assert!(thorough.windows(2).any(|w| w == ["--vmaf-scale", "none"]));

        let probe_sd = ProbeResult {
            width: 640,
            height: 480,
            ..probe_4k.clone()
        };
        let sd = build_crf_search_args(
            Path::new("in.mkv"),
            Path::new("tmp"),
            enc(VideoCodec::Av1, EncoderBackend::Nvenc),
            &settings,
            false,
            Some(&probe_sd),
        );
        assert!(sd.windows(2).any(|w| w == ["--vmaf", "model=version=vmaf_v0.6.1"]));
        // SD in echter Größe messen, wie die RAM-Voranalyse
        assert!(sd.windows(2).any(|w| w == ["--vmaf-scale", "none"]));

        let probe_720 = ProbeResult {
            width: 1280,
            height: 720,
            ..probe_4k.clone()
        };
        let hd720 = build_crf_search_args(
            Path::new("in.mkv"),
            Path::new("tmp"),
            enc(VideoCodec::Av1, EncoderBackend::Nvenc),
            &settings,
            false,
            Some(&probe_720),
        );
        // 720p rechnet ab-av1 selbst auf 1080p hoch (auto)
        assert!(!hd720.contains(&"--vmaf-scale".to_string()));
    }

    #[test]
    fn builds_universal_encoder_args_for_nvenc_qsv_amf_and_cpu() {
        let probe_hdr = sample_probe_with_audio(vec![], true);
        let mut settings = AppSettings::default();
        settings.encoder_profile = EncoderProfile::Uhq;
        settings.search_speed = SearchSpeed::Balanced;

        // 1. hevc_nvenc -> tune=hq (uhq existiert nur für av1_nvenc), 10-bit & HDR
        let hevc_nv = build_crf_search_args(
            Path::new("in.mkv"),
            Path::new("tmp"),
            enc(VideoCodec::Hevc, EncoderBackend::Nvenc),
            &settings,
            false,
            Some(&probe_hdr),
        );
        assert!(hevc_nv.windows(2).any(|w| w == ["-e", "hevc_nvenc"]));
        assert!(hevc_nv.contains(&"tune=hq".to_string()));
        assert!(!hevc_nv.contains(&"tune=uhq".to_string()));
        assert!(hevc_nv.windows(2).any(|w| w == ["--pix-format", "yuv420p10le"]));
        assert!(hevc_nv.windows(2).any(|w| w == ["--min-crf", "18"]));
        assert!(hevc_nv.windows(2).any(|w| w == ["--max-crf", "40"]));
        assert!(hevc_nv.contains(&"color_primaries=bt2020".to_string()));

        // 2. h264_nvenc -> 8-bit yuv420p, kein HDR
        let h264_nv = build_encode_args(
            Path::new("in.mkv"),
            Path::new("out.mkv"),
            22.0,
            enc(VideoCodec::H264, EncoderBackend::Nvenc),
            &settings,
            false,
            Some(&probe_hdr),
        );
        assert!(h264_nv.windows(2).any(|w| w == ["-e", "h264_nvenc"]));
        assert!(h264_nv.windows(2).any(|w| w == ["--pix-format", "yuv420p"]));
        assert!(!h264_nv.iter().any(|a| a.starts_with("color_primaries=")));

        // 3. av1_qsv -> Intel preset slow + extbrc=1 + look_ahead_depth=32
        let av1_qsv = build_encode_args(
            Path::new("in.mkv"),
            Path::new("out.mkv"),
            28.0,
            enc(VideoCodec::Av1, EncoderBackend::Qsv),
            &settings,
            false,
            None,
        );
        assert!(av1_qsv.windows(2).any(|w| w == ["-e", "av1_qsv"]));
        assert!(av1_qsv.windows(2).any(|w| w == ["--preset", "slow"]));
        assert!(av1_qsv.contains(&"extbrc=1".to_string()));
        assert!(av1_qsv.contains(&"look_ahead_depth=32".to_string()));
        assert!(!av1_qsv.contains(&"hwaccel=cuda".to_string()));

        // 4. av1_amf -> AMD preset quality
        let av1_amf = build_encode_args(
            Path::new("in.mkv"),
            Path::new("out.mkv"),
            28.0,
            enc(VideoCodec::Av1, EncoderBackend::Amf),
            &settings,
            false,
            None,
        );
        assert!(av1_amf.windows(2).any(|w| w == ["-e", "av1_amf"]));
        assert!(av1_amf.windows(2).any(|w| w == ["--preset", "quality"]));
        assert!(av1_amf.windows(2).any(|w| w == ["--pix-format", "yuv420p10le"]));

        // 5. libsvtav1, libx265, libx264 (CPU)
        let svt = build_crf_search_args(
            Path::new("in.mkv"),
            Path::new("tmp"),
            enc(VideoCodec::Av1, EncoderBackend::Cpu),
            &settings,
            false,
            None,
        );
        assert!(svt.windows(2).any(|w| w == ["-e", "libsvtav1"]));
        assert!(svt.windows(2).any(|w| w == ["--preset", "4"]));
        assert!(svt.windows(2).any(|w| w == ["--min-crf", "20"]));
        assert!(svt.windows(2).any(|w| w == ["--max-crf", "48"]));

        let x265 = build_crf_search_args(
            Path::new("in.mkv"),
            Path::new("tmp"),
            enc(VideoCodec::Hevc, EncoderBackend::Cpu),
            &settings,
            false,
            None,
        );
        assert!(x265.windows(2).any(|w| w == ["-e", "libx265"]));
        assert!(x265.windows(2).any(|w| w == ["--preset", "slow"]));
        assert!(x265.windows(2).any(|w| w == ["--max-crf", "34"]));

        settings.encoder_profile = EncoderProfile::Hq;
        let x264 = build_crf_search_args(
            Path::new("in.mkv"),
            Path::new("tmp"),
            enc(VideoCodec::H264, EncoderBackend::Cpu),
            &settings,
            false,
            None,
        );
        assert!(x264.windows(2).any(|w| w == ["-e", "libx264"]));
        assert!(x264.windows(2).any(|w| w == ["--preset", "medium"]));
        assert!(x264.windows(2).any(|w| w == ["--pix-format", "yuv420p"]));
        assert!(x264.windows(2).any(|w| w == ["--min-crf", "16"]));
        assert!(x264.windows(2).any(|w| w == ["--max-crf", "30"]));
    }

    #[test]
    fn adds_mp4_compatibility_and_subtitle_flags() {
        let mut probe = sample_probe_with_audio(vec![], false);
        probe.subtitle_count = 1;
        probe.has_bitmap_subtitles = false;

        let mut settings = AppSettings::default();
        settings.output_format = OutputFormat::Mp4;

        // Text-Untertitel -> movflags=+faststart + c:s=mov_text
        let mp4_av1 = build_encode_args(
            Path::new("in.mkv"),
            Path::new("out.mp4"),
            28.0,
            enc(VideoCodec::Av1, EncoderBackend::Nvenc),
            &settings,
            false,
            Some(&probe),
        );
        assert!(mp4_av1.contains(&"movflags=+faststart".to_string()));
        assert!(mp4_av1.contains(&"c:s=mov_text".to_string()));
        assert!(!mp4_av1.contains(&"tag:v=hvc1".to_string()));
        assert!(!mp4_av1.contains(&"sn".to_string()));

        // HEVC + Bild-Untertitel -> tag:v=hvc1 + sn
        probe.has_bitmap_subtitles = true;
        let mp4_hevc_pgs = build_encode_args(
            Path::new("in.mkv"),
            Path::new("out.mp4"),
            26.0,
            enc(VideoCodec::Hevc, EncoderBackend::Qsv),
            &settings,
            false,
            Some(&probe),
        );
        assert!(mp4_hevc_pgs.contains(&"movflags=+faststart".to_string()));
        assert!(mp4_hevc_pgs.contains(&"tag:v=hvc1".to_string()));
        assert!(mp4_hevc_pgs.contains(&"sn".to_string()));
        assert!(!mp4_hevc_pgs.contains(&"c:s=mov_text".to_string()));

        // MKV -> keine MP4-Flags
        settings.output_format = OutputFormat::Mkv;
        let mkv = build_encode_args(
            Path::new("in.mkv"),
            Path::new("out.mkv"),
            26.0,
            enc(VideoCodec::Hevc, EncoderBackend::Qsv),
            &settings,
            false,
            Some(&probe),
        );
        assert!(!mkv.contains(&"movflags=+faststart".to_string()));
        assert!(!mkv.contains(&"tag:v=hvc1".to_string()));
    }

    #[test]
    fn estimates_eta_from_fps_and_elapsed_fallback() {
        // 50 % von 1000s-25fps-Video bei 50 fps -> 500s Video bei 2x -> 250s Restzeit
        assert_eq!(
            estimate_eta_secs(Some(50.0), 100.0, Some(50.0), Some(25.0), 1000.0),
            Some(250)
        );
        // Elapsed-Fallback: 25 % nach 30s -> 30 * (75 / 25) = 90s
        assert_eq!(
            estimate_eta_secs(Some(25.0), 30.0, None, None, 0.0),
            Some(90)
        );
        assert_eq!(estimate_eta_secs(Some(0.5), 1.0, None, None, 0.0), None);
    }

    #[test]
    fn estimates_smooth_crf_search_progress() {
        assert!((estimate_crf_search_progress_pct(0, None) - 0.0).abs() < 0.01);
        assert!((estimate_crf_search_progress_pct(0, Some(50.0)) - 11.0).abs() < 0.01);
        assert!((estimate_crf_search_progress_pct(1, Some(0.0)) - 22.0).abs() < 0.01);
        assert!((estimate_crf_search_progress_pct(2, Some(50.0)) - 51.0).abs() < 0.01);
        assert!(estimate_crf_search_progress_pct(10, Some(100.0)) <= 95.0);
    }

    #[test]
    fn diagnoses_failed_crf_search_without_contradictions() {
        let mut settings = AppSettings::default();
        settings.quality_metric = QualityMetric::Vmaf;
        settings.vmaf_target = 95.5;
        settings.min_savings_percent = 5.0;

        // Szenario A: Binäre Suche endet auf einem Versuch mit 13,5 % Ersparnis,
        // der aber VMAF 95,5 verfehlt. Nur CQ 21 hat VMAF >= 95,5 (mit 2,0 % Ersparnis).
        let attempts_a = vec![
            SampleAttempt {
                crf: 21.0,
                from_cache: false,
                predicted_encode_percent: 98.0,
                predicted_encode_seconds: 10.0,
                predicted_encode_size: 980,
                vmaf: Some(95.7),
                xpsnr: None,
            },
            SampleAttempt {
                crf: 22.0,
                from_cache: false,
                predicted_encode_percent: 86.5,
                predicted_encode_seconds: 10.0,
                predicted_encode_size: 865,
                vmaf: Some(94.9),
                xpsnr: None,
            },
        ];
        match diagnose_failed_crf_search(&attempts_a, &settings) {
            CrfSearchSkipDiagnosis::InsufficientSavings {
                predicted_savings_pct,
                best_qualifying_attempt,
            } => {
                assert!((predicted_savings_pct.unwrap() - 2.0).abs() < 0.001);
                assert!((best_qualifying_attempt.unwrap().crf - 21.0).abs() < 0.001);
            }
            other => panic!("Erwartet InsufficientSavings, erhalten: {other:?}"),
        }

        // Szenario B: Kein einziger Versuch erreicht VMAF 95,5.
        let attempts_b = vec![
            SampleAttempt {
                crf: 22.0,
                from_cache: false,
                predicted_encode_percent: 80.0,
                predicted_encode_seconds: 10.0,
                predicted_encode_size: 800,
                vmaf: Some(93.9),
                xpsnr: None,
            },
            SampleAttempt {
                crf: 18.0,
                from_cache: false,
                predicted_encode_percent: 86.5,
                predicted_encode_seconds: 10.0,
                predicted_encode_size: 865,
                vmaf: Some(94.8),
                xpsnr: None,
            },
        ];
        match diagnose_failed_crf_search(&attempts_b, &settings) {
            CrfSearchSkipDiagnosis::QualityTargetUnreachable {
                best_attempt,
                best_score,
            } => {
                assert!((best_attempt.crf - 18.0).abs() < 0.001);
                assert!((best_score - 94.8).abs() < 0.001);
            }
            other => panic!("Erwartet QualityTargetUnreachable, erhalten: {other:?}"),
        }

        // Szenario B2: Ziel verfehlt, aber schon größer als erlaubt. Dann liegt es an der Ersparnis.
        let mut too_big = attempts_b.clone();
        too_big[1].predicted_encode_percent = 120.0;
        match diagnose_failed_crf_search(&too_big, &settings) {
            CrfSearchSkipDiagnosis::InsufficientSavings { predicted_savings_pct, .. } => {
                assert!((predicted_savings_pct.unwrap() + 20.0).abs() < 0.001);
            }
            other => panic!("Erwartet InsufficientSavings, erhalten: {other:?}"),
        }

        // Szenario C: Leere Versuchsliste.
        match diagnose_failed_crf_search(&[], &settings) {
            CrfSearchSkipDiagnosis::InsufficientSavings {
                predicted_savings_pct,
                best_qualifying_attempt,
            } => {
                assert!(predicted_savings_pct.is_none());
                assert!(best_qualifying_attempt.is_none());
            }
            other => panic!("Erwartet InsufficientSavings(None), erhalten: {other:?}"),
        }
    }
}
