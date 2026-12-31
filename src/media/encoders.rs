//! Hardware-/Software-Encoder-Erkennung (NVIDIA NVENC, Intel QSV, AMD AMF, CPU) und Auswahl.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tokio::task::JoinSet;

use crate::error::AppError;
use crate::media::tools::silent_command;
use crate::models::{
    AppLanguage, AppSettings, EncoderBackend, EncoderCapabilities, EncoderProbeInfo,
    EncoderProfile, VideoCodec,
};

const ALL_CODECS: [VideoCodec; 3] = [VideoCodec::Av1, VideoCodec::Hevc, VideoCodec::H264];
const CONCRETE_BACKENDS: [EncoderBackend; 4] = [
    EncoderBackend::Nvenc,
    EncoderBackend::Qsv,
    EncoderBackend::Amf,
    EncoderBackend::Cpu,
];

/// Aufgelöster konkreter FFmpeg-Encoder für den laufenden Job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedEncoder {
    pub ffmpeg_name: &'static str,
    pub codec: VideoCodec,
    pub backend: EncoderBackend,
}

/// Ordnet Ziel-Codec + Backend dem zugehörigen FFmpeg-Encoder-Namen zu.
pub fn ffmpeg_encoder_name(codec: VideoCodec, backend: EncoderBackend) -> &'static str {
    match (codec, backend) {
        (VideoCodec::Av1, EncoderBackend::Nvenc) => "av1_nvenc",
        (VideoCodec::Hevc, EncoderBackend::Nvenc) => "hevc_nvenc",
        (VideoCodec::H264, EncoderBackend::Nvenc) => "h264_nvenc",
        (VideoCodec::Av1, EncoderBackend::Qsv) => "av1_qsv",
        (VideoCodec::Hevc, EncoderBackend::Qsv) => "hevc_qsv",
        (VideoCodec::H264, EncoderBackend::Qsv) => "h264_qsv",
        (VideoCodec::Av1, EncoderBackend::Amf) => "av1_amf",
        (VideoCodec::Hevc, EncoderBackend::Amf) => "hevc_amf",
        (VideoCodec::H264, EncoderBackend::Amf) => "h264_amf",
        (VideoCodec::Av1, EncoderBackend::Cpu | EncoderBackend::Auto) => "libsvtav1",
        (VideoCodec::Hevc, EncoderBackend::Cpu | EncoderBackend::Auto) => "libx265",
        (VideoCodec::H264, EncoderBackend::Cpu | EncoderBackend::Auto) => "libx264",
    }
}

fn probe_cache() -> &'static Mutex<HashMap<PathBuf, Vec<EncoderProbeInfo>>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Vec<EncoderProbeInfo>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Testet per 1-Frame-Null-Encode (5 s Timeout), ob ein FFmpeg-Encoder auf dieser Maschine funktioniert.
pub async fn probe_encoder(ffmpeg_bin: &Path, encoder_name: &str) -> bool {
    let null_sink = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut cmd = silent_command(ffmpeg_bin);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "lavfi",
        "-i",
        "color=c=black:s=256x256:d=0.1",
        "-frames:v",
        "1",
        "-c:v",
        encoder_name,
        "-f",
        "null",
        null_sink,
    ])
    .kill_on_drop(true);

    matches!(
        tokio::time::timeout(Duration::from_secs(5), cmd.output()).await,
        Ok(Ok(output)) if output.status.success()
    )
}

fn codec_rank(codec: VideoCodec) -> usize {
    match codec {
        VideoCodec::Av1 => 0,
        VideoCodec::Hevc => 1,
        VideoCodec::H264 => 2,
    }
}

fn backend_rank(backend: EncoderBackend) -> usize {
    match backend {
        EncoderBackend::Nvenc => 0,
        EncoderBackend::Qsv => 1,
        EncoderBackend::Amf => 2,
        EncoderBackend::Cpu => 3,
        EncoderBackend::Auto => 4,
    }
}

/// Prüft alle 12 Codec-/Backend-Kombinationen parallel und cached das Ergebnis im RAM pro `ffmpeg`-Pfad.
pub async fn detect_all_encoders(
    ffmpeg_bin: &Path,
    force_refresh: bool,
) -> Vec<EncoderProbeInfo> {
    let cache_key = ffmpeg_bin.to_path_buf();
    if !force_refresh
        && let Ok(guard) = probe_cache().lock()
        && let Some(cached) = guard.get(&cache_key)
    {
        return cached.clone();
    }

    let mut set = JoinSet::new();
    for codec in ALL_CODECS {
        for backend in CONCRETE_BACKENDS {
            let bin = cache_key.clone();
            let encoder_name = ffmpeg_encoder_name(codec, backend);
            set.spawn(async move {
                let available = probe_encoder(&bin, encoder_name).await;
                EncoderProbeInfo {
                    encoder: encoder_name.to_string(),
                    codec,
                    backend,
                    available,
                }
            });
        }
    }

    let mut results = Vec::with_capacity(ALL_CODECS.len() * CONCRETE_BACKENDS.len());
    while let Some(joined) = set.join_next().await {
        if let Ok(info) = joined {
            results.push(info);
        }
    }

    results.sort_by_key(|info| (codec_rank(info.codec), backend_rank(info.backend)));

    if let Ok(mut guard) = probe_cache().lock() {
        guard.insert(cache_key, results.clone());
    }

    results
}

/// Wählt anhand vorhandener Probe-Ergebnisse den passenden konkreten Encoder (`Auto`: NVIDIA → Intel → AMD → CPU).
pub fn resolve_encoder_from_probes(
    codec: VideoCodec,
    requested_backend: EncoderBackend,
    probes: &[EncoderProbeInfo],
) -> (ResolvedEncoder, bool) {
    if requested_backend == EncoderBackend::Auto {
        for backend in CONCRETE_BACKENDS {
            if probes
                .iter()
                .any(|p| p.codec == codec && p.backend == backend && p.available)
            {
                return (
                    ResolvedEncoder {
                        ffmpeg_name: ffmpeg_encoder_name(codec, backend),
                        codec,
                        backend,
                    },
                    true,
                );
            }
        }
        return (
            ResolvedEncoder {
                ffmpeg_name: ffmpeg_encoder_name(codec, EncoderBackend::Cpu),
                codec,
                backend: EncoderBackend::Cpu,
            },
            false,
        );
    }

    let available = probes
        .iter()
        .any(|p| p.codec == codec && p.backend == requested_backend && p.available);

    (
        ResolvedEncoder {
            ffmpeg_name: ffmpeg_encoder_name(codec, requested_backend),
            codec,
            backend: requested_backend,
        },
        available,
    )
}

/// Liefert alle erkannten Encoder sowie den für die aktuellen Einstellungen aufgelösten Encoder.
pub async fn detect_capabilities(
    ffmpeg_bin: &Path,
    settings: &AppSettings,
    force_refresh: bool,
) -> EncoderCapabilities {
    let encoders = detect_all_encoders(ffmpeg_bin, force_refresh).await;
    let (resolved, available) =
        resolve_encoder_from_probes(settings.video_codec, settings.encoder_backend, &encoders);

    EncoderCapabilities {
        encoders,
        resolved_encoder: resolved.ffmpeg_name.to_string(),
        resolved_backend: resolved.backend,
        resolved_available: available,
    }
}

/// Löst den aktiven Encoder für einen Pipeline-Job auf oder meldet verständlich, wenn er fehlt.
pub async fn resolve_active_encoder(
    ffmpeg_bin: &Path,
    settings: &AppSettings,
) -> Result<ResolvedEncoder, AppError> {
    let probes = detect_all_encoders(ffmpeg_bin, false).await;
    let (resolved, available) =
        resolve_encoder_from_probes(settings.video_codec, settings.encoder_backend, &probes);

    if available {
        return Ok(resolved);
    }

    let codec_label = settings.video_codec.display_label();
    let backend_label = settings.encoder_backend.display_label();
    let msg = match settings.language {
        AppLanguage::De => format!(
            "Encoder '{}' ({} über {}) wird auf diesem System nicht unterstützt oder hat keinen passenden Treiber. Stelle in den Einstellungen das Backend auf „Automatisch“ oder wähle einen anderen Ziel-Codec (z. B. HEVC / H.264).",
            resolved.ffmpeg_name, codec_label, backend_label
        ),
        AppLanguage::En => format!(
            "Encoder '{}' ({} via {}) is not supported on this system or lacks a compatible driver. Switch the encoder backend to 'Auto' or pick another target codec (e.g. HEVC / H.264) in Settings.",
            resolved.ffmpeg_name, codec_label, backend_label
        ),
    };
    Err(AppError::InvalidConfig(msg))
}

/// Kleinster Schritt, in dem der Encoder seinen Qualitätswert annimmt. NVENC, x264 und x265 können
/// Kommastellen, SVT-AV1, Quick Sync und AMF nur ganze Zahlen.
pub fn crf_step(encoder: ResolvedEncoder) -> f64 {
    match (encoder.backend, encoder.codec) {
        (EncoderBackend::Nvenc, _) => 0.25,
        (EncoderBackend::Cpu | EncoderBackend::Auto, VideoCodec::Hevc | VideoCodec::H264) => 0.25,
        _ => 1.0,
    }
}

/// Qualitätswert als Encoder-Argument, auf die erlaubte Schrittweite gerundet.
pub fn crf_arg(crf: f64, encoder: ResolvedEncoder) -> String {
    let step = crf_step(encoder);
    format!("{}", ((crf / step).round() * step).clamp(1.0, 63.0))
}

/// Tempo- und Qualitätsstufe für NVENC. Eine Stelle für Probe und Encode, damit der gemessene
/// Qualitätswert immer zum fertigen Video passt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NvencTuning {
    pub preset: &'static str,
    pub tune: &'static str,
    pub multipass: &'static str,
}

/// AV1 läuft mit einfachem Durchlauf, `uhq` dazu mit p4: an 4 echten Videos (RTX 5080) rund 2,5-mal
/// so schnell wie p7 mit `fullres`, bei gleichem VMAF höchstens 3 % größer. HEVC und H.264 wurden
/// nicht gemessen und bleiben beim doppelten Durchlauf.
pub fn nvenc_tuning(codec: VideoCodec, profile: EncoderProfile) -> NvencTuning {
    match (codec, profile) {
        (VideoCodec::Av1, EncoderProfile::Uhq) => {
            NvencTuning { preset: "p4", tune: "uhq", multipass: "disabled" }
        }
        (VideoCodec::Av1, EncoderProfile::Hq) => {
            NvencTuning { preset: "p6", tune: "hq", multipass: "disabled" }
        }
        (_, EncoderProfile::Uhq) => NvencTuning { preset: "p7", tune: "hq", multipass: "fullres" },
        (_, EncoderProfile::Hq) => NvencTuning { preset: "p6", tune: "hq", multipass: "fullres" },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probes_with(available: &[(VideoCodec, EncoderBackend)]) -> Vec<EncoderProbeInfo> {
        let mut out = Vec::new();
        for codec in ALL_CODECS {
            for backend in CONCRETE_BACKENDS {
                out.push(EncoderProbeInfo {
                    encoder: ffmpeg_encoder_name(codec, backend).to_string(),
                    codec,
                    backend,
                    available: available.contains(&(codec, backend)),
                });
            }
        }
        out
    }

    #[test]
    fn maps_all_codec_and_backend_combinations_to_ffmpeg_names() {
        assert_eq!(ffmpeg_encoder_name(VideoCodec::Av1, EncoderBackend::Nvenc), "av1_nvenc");
        assert_eq!(ffmpeg_encoder_name(VideoCodec::Hevc, EncoderBackend::Nvenc), "hevc_nvenc");
        assert_eq!(ffmpeg_encoder_name(VideoCodec::H264, EncoderBackend::Nvenc), "h264_nvenc");

        assert_eq!(ffmpeg_encoder_name(VideoCodec::Av1, EncoderBackend::Qsv), "av1_qsv");
        assert_eq!(ffmpeg_encoder_name(VideoCodec::Hevc, EncoderBackend::Qsv), "hevc_qsv");
        assert_eq!(ffmpeg_encoder_name(VideoCodec::H264, EncoderBackend::Qsv), "h264_qsv");

        assert_eq!(ffmpeg_encoder_name(VideoCodec::Av1, EncoderBackend::Amf), "av1_amf");
        assert_eq!(ffmpeg_encoder_name(VideoCodec::Hevc, EncoderBackend::Amf), "hevc_amf");
        assert_eq!(ffmpeg_encoder_name(VideoCodec::H264, EncoderBackend::Amf), "h264_amf");

        assert_eq!(ffmpeg_encoder_name(VideoCodec::Av1, EncoderBackend::Cpu), "libsvtav1");
        assert_eq!(ffmpeg_encoder_name(VideoCodec::Hevc, EncoderBackend::Cpu), "libx265");
        assert_eq!(ffmpeg_encoder_name(VideoCodec::H264, EncoderBackend::Cpu), "libx264");
    }

    #[test]
    fn resolves_auto_and_explicit_encoders_across_gpus() {
        // Fall 1: RTX 40er mit AV1 NVENC
        let rtx40 = probes_with(&[
            (VideoCodec::Av1, EncoderBackend::Nvenc),
            (VideoCodec::Hevc, EncoderBackend::Nvenc),
            (VideoCodec::Av1, EncoderBackend::Cpu),
        ]);
        let (res, ok) = resolve_encoder_from_probes(VideoCodec::Av1, EncoderBackend::Auto, &rtx40);
        assert!(ok);
        assert_eq!(res.ffmpeg_name, "av1_nvenc");
        assert_eq!(res.backend, EncoderBackend::Nvenc);

        // Fall 2: Ältere NVIDIA (GTX/RTX 30) ohne AV1 NVENC -> Auto fällt für AV1 auf CPU zurück, nutzt für HEVC aber NVENC
        let rtx30 = probes_with(&[
            (VideoCodec::Hevc, EncoderBackend::Nvenc),
            (VideoCodec::H264, EncoderBackend::Nvenc),
            (VideoCodec::Av1, EncoderBackend::Cpu),
            (VideoCodec::Hevc, EncoderBackend::Cpu),
        ]);
        let (av1_res, av1_ok) = resolve_encoder_from_probes(VideoCodec::Av1, EncoderBackend::Auto, &rtx30);
        assert!(av1_ok);
        assert_eq!(av1_res.ffmpeg_name, "libsvtav1");
        assert_eq!(av1_res.backend, EncoderBackend::Cpu);

        let (hevc_res, hevc_ok) = resolve_encoder_from_probes(VideoCodec::Hevc, EncoderBackend::Auto, &rtx30);
        assert!(hevc_ok);
        assert_eq!(hevc_res.ffmpeg_name, "hevc_nvenc");
        assert_eq!(hevc_res.backend, EncoderBackend::Nvenc);

        // Fall 3: Intel Arc / iGPU (QSV)
        let intel = probes_with(&[
            (VideoCodec::Av1, EncoderBackend::Qsv),
            (VideoCodec::Hevc, EncoderBackend::Qsv),
            (VideoCodec::Av1, EncoderBackend::Cpu),
        ]);
        let (qsv_res, qsv_ok) = resolve_encoder_from_probes(VideoCodec::Av1, EncoderBackend::Auto, &intel);
        assert!(qsv_ok);
        assert_eq!(qsv_res.ffmpeg_name, "av1_qsv");
        assert_eq!(qsv_res.backend, EncoderBackend::Qsv);

        // Fall 4: AMD Radeon (AMF)
        let amd = probes_with(&[
            (VideoCodec::Av1, EncoderBackend::Amf),
            (VideoCodec::Hevc, EncoderBackend::Amf),
        ]);
        let (amf_res, amf_ok) = resolve_encoder_from_probes(VideoCodec::Hevc, EncoderBackend::Auto, &amd);
        assert!(amf_ok);
        assert_eq!(amf_res.ffmpeg_name, "hevc_amf");
        assert_eq!(amf_res.backend, EncoderBackend::Amf);

        // Fall 5: Manuelle Auswahl eines fehlenden Backends meldet available = false
        let (missing_res, missing_ok) =
            resolve_encoder_from_probes(VideoCodec::Av1, EncoderBackend::Nvenc, &amd);
        assert!(!missing_ok);
        assert_eq!(missing_res.ffmpeg_name, "av1_nvenc");
    }

    #[test]
    fn decimal_quality_values_only_where_supported() {
        let encoder = |codec, backend| ResolvedEncoder {
            ffmpeg_name: ffmpeg_encoder_name(codec, backend),
            codec,
            backend,
        };
        let nvenc = encoder(VideoCodec::Av1, EncoderBackend::Nvenc);
        assert_eq!(crf_arg(29.25, nvenc), "29.25");
        assert_eq!(crf_arg(29.0, nvenc), "29");
        assert_eq!(crf_arg(23.5, encoder(VideoCodec::Hevc, EncoderBackend::Cpu)), "23.5");
        for ganz in [
            encoder(VideoCodec::Av1, EncoderBackend::Cpu),
            encoder(VideoCodec::Av1, EncoderBackend::Qsv),
            encoder(VideoCodec::Hevc, EncoderBackend::Amf),
        ] {
            assert_eq!(crf_arg(29.25, ganz), "29");
        }
    }

    #[test]
    fn nvenc_av1_uses_single_pass_and_other_codecs_stay_unchanged() {
        let t = |codec, profile| {
            let t = nvenc_tuning(codec, profile);
            (t.preset, t.tune, t.multipass)
        };
        assert_eq!(t(VideoCodec::Av1, EncoderProfile::Uhq), ("p4", "uhq", "disabled"));
        assert_eq!(t(VideoCodec::Av1, EncoderProfile::Hq), ("p6", "hq", "disabled"));
        for codec in [VideoCodec::Hevc, VideoCodec::H264] {
            assert_eq!(t(codec, EncoderProfile::Uhq), ("p7", "hq", "fullres"));
            assert_eq!(t(codec, EncoderProfile::Hq), ("p6", "hq", "fullres"));
        }
    }
}
