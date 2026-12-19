//! Dynamischer RAM-Quellpuffer & direktes Pipe-Encoding über `ffmpeg` (ohne SSD-Quellkopie).
//!
//! Wenn nach bestandener RAM-Qualitätsmessung genug freier System-RAM vorhanden ist,
//! wird die Quelldatei unter dem `NasIoLock` direkt in einen Rust-Speicherblock (`Vec<u8>`)
//! geladen (bei Bedarf inkl. verlustfreier Container-Bereinigung im selben Durchgang)
//! und per `pipe:0` direkt an `ffmpeg` gestreamt. Die SSD sieht nur noch die fertige,
//! geschrumpfte Ausgabedatei.

use std::io::Read;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::watch;

use crate::error::AppError;
use crate::media::ab_av1::{EncodeProgress, parse_encode_progress_line};
use crate::media::encoders::ResolvedEncoder;
use crate::media::ffprobe::ProbeResult;
use crate::media::nas_lock::NasIoLock;
use crate::media::preprocess::{
    StreamSelection, compute_stream_selection, filter_probe_for_selection, needs_input_remux,
};
use crate::media::tools::{is_os_termination_exit_status, kill_child_process_tree, silent_command};
use crate::models::{
    AppSettings, AudioMode, EncoderBackend, EncoderProfile, OutputFormat, SmartAudioSurround,
    VideoCodec,
};

/// Mindestens freizuhaltender System-RAM für Windows & andere Apps (8 GiB).
pub const RAM_SOURCE_BUFFER_RESERVE_BYTES: u64 = 8 * 1024 * 1024 * 1024;

/// Container-Endungen, die FFmpeg ohne Rückwärts-Seek zuverlässig über `pipe:0` demuxt.
const PIPE_FRIENDLY_EXTENSIONS: &[&str] = &["mkv", "ts", "m2ts", "webm", "flv", "mpg", "mpeg", "vob"];

/// Prüft anhand der Magic-Bytes (`0x1A 0x45 0xDF 0xA3`), ob der Puffer tatsächlich mit einem Matroska/EBML-Header beginnt.
pub fn has_matroska_ebml_header(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3])
}

/// Prüft, ob ein Container direkt (ohne Remux) über `pipe:0` eingelesen werden kann (Fallback anhand Dateiendung).
pub fn is_pipe_friendly_container(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| PIPE_FRIENDLY_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Prüft anhand des echten Container-Formats aus `ffprobe` (oder Endungs-Fallback),
/// ob die Datei ohne vorherigen Remux direkt über `pipe:0` gelesen werden kann.
pub fn is_pipe_friendly_container_for_probe(path: &Path, probe: &ProbeResult) -> bool {
    if probe.format_name.is_some() {
        return probe.is_pipe_friendly_format();
    }
    is_pipe_friendly_container(path)
}

/// Prüft, ob eine MP4/MOV-Datei ohne Untertitel verlustfrei beim Einlesen nach Matroska gestreamt werden kann
/// (erkennt auch MP4-Container mit falscher Dateiendung wie `.mkv`).
fn is_stream_remuxable_mp4(path: &Path, probe: &ProbeResult) -> bool {
    if probe.subtitle_count != 0 {
        return false;
    }
    if probe.format_name.is_some() {
        return probe.is_mp4_mov_container();
    }
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "mp4" | "m4v" | "mov"))
}

/// Entscheidet, ob die Quelldatei sicher im System-RAM gepuffert werden kann.
pub fn can_buffer_source_in_ram(
    source_path: &Path,
    probe: &ProbeResult,
    settings: &AppSettings,
    free_ram_bytes: u64,
) -> bool {
    if probe.file_size_bytes == 0 {
        return false;
    }

    // Sicherheitsreserve einhalten: Datei + 8 GiB Reserve müssen in den freien RAM passen.
    let needed = probe
        .file_size_bytes
        .saturating_add(RAM_SOURCE_BUFFER_RESERVE_BYTES);
    if free_ram_bytes < needed {
        return false;
    }

    // Direkt pipe-fähig, ohnehin remux-pflichtig oder untertitelfreies MP4/MOV -> ab in den RAM!
    is_pipe_friendly_container_for_probe(source_path, probe)
        || needs_input_remux(source_path, probe, settings)
        || is_stream_remuxable_mp4(source_path, probe)
}

async fn wait_for_cancel(cancel_rx: &mut watch::Receiver<bool>) {
    while !*cancel_rx.borrow_and_update() {
        if cancel_rx.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

/// Lädt die Quelldatei unter dem `NasIoLock` direkt in einen Rust-RAM-Puffer (`Vec<u8>`).
/// Falls eine Container-Bereinigung / Sprachfilterung nötig ist, erledigt `ffmpeg` das
/// direkt im selben Durchgang nach Matroska in den RAM (0 Bytes auf der SSD).
pub async fn load_source_to_ram_with_progress<F>(
    ffmpeg_bin: &Path,
    source_path: &Path,
    probe: &ProbeResult,
    settings: &AppSettings,
    nas_lock: &NasIoLock,
    cancel_rx: &mut watch::Receiver<bool>,
    on_progress: F,
) -> Result<(Vec<u8>, bool, ProbeResult), AppError>
where
    F: Fn(u64, u64) + Send + Sync + 'static,
{
    if *cancel_rx.borrow() {
        return Err(AppError::Cancelled);
    }

    let total_bytes = probe.file_size_bytes;

    if needs_input_remux(source_path, probe, settings) || is_stream_remuxable_mp4(source_path, probe) {
        let selection = compute_stream_selection(probe, settings);
        let filtered_probe = filter_probe_for_selection(probe, &selection);
        let _guard = nas_lock.acquire().await;

        let data = stream_remux_to_ram(
            ffmpeg_bin,
            source_path,
            probe.video_stream_index,
            &selection,
            settings.repair_audio,
            total_bytes,
            cancel_rx,
            on_progress,
        )
        .await?;

        return Ok((data, true, filtered_probe));
    }

    // Direktes Einlesen der Datei unter dem NAS-Lock in einen `Vec<u8>` im RAM.
    let src_owned = source_path.to_path_buf();
    let _guard = nas_lock.acquire().await;

    let read_task = tokio::task::spawn_blocking(move || -> std::io::Result<Vec<u8>> {
        let mut file = std::fs::File::open(&src_owned)?;
        let len = file.metadata()?.len();
        let mut out = Vec::with_capacity(len as usize);
        let mut buf = vec![0_u8; 2 * 1024 * 1024];
        let mut copied = 0_u64;
        let mut last_emit = Instant::now();
        on_progress(0, len);

        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n]);
            copied += n as u64;
            if last_emit.elapsed() >= Duration::from_millis(150) {
                last_emit = Instant::now();
                on_progress(copied, len);
            }
        }
        on_progress(copied, len.max(copied));
        Ok(out)
    });

    let data = tokio::select! {
        res = read_task => res.map_err(|e| AppError::Internal(format!("RAM-Lese-Task fehlgeschlagen: {e}")))??,
        _ = wait_for_cancel(cancel_rx) => return Err(AppError::Cancelled),
    };

    // Nur `-f matroska` setzen, wenn der RAM-Puffer tatsächlich mit einem EBML-Header beginnt!
    let is_mkv = has_matroska_ebml_header(&data);

    Ok((data, is_mkv, probe.clone()))
}

#[allow(clippy::too_many_arguments)]
async fn stream_remux_to_ram<F>(
    ffmpeg_bin: &Path,
    source_path: &Path,
    video_stream_index: usize,
    selection: &StreamSelection,
    repair_audio: bool,
    estimated_total_bytes: u64,
    cancel_rx: &mut watch::Receiver<bool>,
    on_progress: F,
) -> Result<Vec<u8>, AppError>
where
    F: Fn(u64, u64) + Send + Sync + 'static,
{
    let mut args = vec![
        "-hide_banner".to_string(),
        "-nostdin".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-fflags".to_string(),
        "+genpts".to_string(),
    ];
    crate::media::preprocess::push_repair_input_args(&mut args, repair_audio);
    args.extend([
        "-i".to_string(),
        source_path.to_string_lossy().into_owned(),
        "-map".to_string(),
        format!("0:{video_stream_index}"),
    ]);

    match &selection.audio_indices {
        None => args.extend(["-map".to_string(), "0:a?".to_string()]),
        Some(indices) => {
            for idx in indices {
                args.extend(["-map".to_string(), format!("0:{idx}")]);
            }
        }
    }

    match &selection.subtitle_indices {
        None => args.extend(["-map".to_string(), "0:s?".to_string()]),
        Some(indices) => {
            for idx in indices {
                args.extend(["-map".to_string(), format!("0:{idx}")]);
            }
        }
    }

    args.extend([
        "-map_chapters".to_string(),
        "0".to_string(),
        "-dn".to_string(),
        "-max_muxing_queue_size".to_string(),
        "4096".to_string(),
    ]);
    crate::media::preprocess::push_remux_codec_args(&mut args, false, repair_audio);
    args.extend([
        "-f".to_string(),
        "matroska".to_string(),
        "pipe:1".to_string(),
    ]);

    let mut cmd = silent_command(ffmpeg_bin);
    cmd.args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd.spawn()?;
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let stdout_task = tokio::spawn(async move {
        let mut out = Vec::new();
        let mut last_emit = Instant::now();
        on_progress(0, estimated_total_bytes);
        if let Some(mut pipe) = stdout_pipe {
            let mut chunk = vec![0_u8; 512 * 1024];
            while let Ok(n) = pipe.read(&mut chunk).await {
                if n == 0 {
                    break;
                }
                out.extend_from_slice(&chunk[..n]);
                if last_emit.elapsed() >= Duration::from_millis(150) {
                    last_emit = Instant::now();
                    on_progress(out.len() as u64, estimated_total_bytes.max(out.len() as u64));
                }
            }
        }
        on_progress(out.len() as u64, out.len() as u64);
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
            stdout_task.abort();
            stderr_task.abort();
            return Err(AppError::Cancelled);
        }
    };

    let data = stdout_task.await.unwrap_or_default();
    let stderr = stderr_task.await.unwrap_or_default();

    if !status.success() || data.is_empty() {
        if is_os_termination_exit_status(status) {
            return Err(AppError::Cancelled);
        }
        return Err(AppError::Internal(format!(
            "RAM-Remux fehlgeschlagen ({status}): {}",
            stderr.trim()
        )));
    }

    Ok(data)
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

/// Baut die vollständigen `ffmpeg`-Argumente für das finale Encoding aus dem RAM-Puffer (`pipe:0`).
#[allow(clippy::too_many_arguments)]
pub fn build_ffmpeg_pipe_encode_args(
    is_matroska_input: bool,
    output_path: &Path,
    crf: f64,
    encoder: ResolvedEncoder,
    settings: &AppSettings,
    interlaced: bool,
    probe: &ProbeResult,
) -> Vec<String> {
    let mut args = vec![
        "-hide_banner".to_string(),
        "-nostdin".to_string(),
        "-y".to_string(),
        "-xerror".to_string(),
    ];

    if encoder.backend == EncoderBackend::Nvenc && !interlaced {
        args.extend(["-hwaccel".to_string(), "cuda".to_string()]);
    }

    if is_matroska_input {
        args.extend(["-f".to_string(), "matroska".to_string()]);
    }

    args.extend([
        "-i".to_string(),
        "pipe:0".to_string(),
        "-map".to_string(),
        format!("0:{}", probe.video_stream_index),
        "-map".to_string(),
        "0:a?".to_string(),
    ]);

    if settings.output_format == OutputFormat::Mp4 && probe.has_bitmap_subtitles {
        // Bild-Untertitel (PGS/VobSub) in MP4 auslassen, wie im ab-av1-Pfad.
    } else {
        args.extend(["-map".to_string(), "0:s?".to_string()]);
    }

    args.extend([
        "-map_chapters".to_string(),
        "0".to_string(),
        "-dn".to_string(),
        "-max_muxing_queue_size".to_string(),
        "4096".to_string(),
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

    args.extend([
        // Jedes dekodierte Bild 1:1 durchreichen. Ohne das nimmt ffmpeg für Matroska eine feste
        // Bildrate aus `r_frame_rate` an und verwirft bzw. verdoppelt Bilder, wenn die Quelle davon
        // abweicht (alte WMV/ASF: 29/1 gemeldet, echt 29,97). Das verschiebt die VMAF-Paarung
        // (Werte um 15) und kostet im fertigen Encode Bilder. ab-av1 macht es genauso.
        "-fps_mode".to_string(),
        "passthrough".to_string(),
        "-c:v".to_string(),
        encoder.ffmpeg_name.to_string(),
        "-pix_fmt".to_string(),
        pix_fmt.to_string(),
    ]);

    let crf_int = crf.round().clamp(1.0, 63.0) as i32;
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
                crf_int.to_string(),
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
                crf_int.to_string(),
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
                crf_int.to_string(),
                "-qp_p".to_string(),
                crf_int.to_string(),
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
                crf_int.to_string(),
            ]);
        }
    }

    if settings.preserve_hdr_metadata && encoder.codec.supports_10bit() && probe.is_hdr {
        let primaries =
            sanitize_color_primaries(probe.color_primaries.as_deref()).unwrap_or("bt2020");
        let space = sanitize_color_space(probe.color_space.as_deref()).unwrap_or("bt2020nc");

        args.extend(["-color_primaries".to_string(), primaries.to_string()]);
        if let Some(trc) = sanitize_color_transfer(probe.color_transfer.as_deref()) {
            args.extend(["-color_trc".to_string(), trc.to_string()]);
        }
        args.extend(["-colorspace".to_string(), space.to_string()]);
    }

    // Audio-Argumente (identisch zu `ab_av1::push_audio_args`)
    push_ffmpeg_audio_args(&mut args, settings, probe);

    // Untertitel & Container-Optionen
    if settings.output_format == OutputFormat::Mp4 {
        args.extend(["-movflags".to_string(), "+faststart".to_string()]);
        if encoder.codec == VideoCodec::Hevc {
            args.extend(["-tag:v".to_string(), "hvc1".to_string()]);
        }
        if probe.subtitle_count > 0 && !probe.has_bitmap_subtitles {
            args.extend(["-c:s".to_string(), "mov_text".to_string()]);
        }
    } else if probe.subtitle_count > 0 {
        args.extend(["-c:s".to_string(), "copy".to_string()]);
    }

    args.push(output_path.to_string_lossy().into_owned());
    args
}

fn push_ffmpeg_audio_args(args: &mut Vec<String>, settings: &AppSettings, probe: &ProbeResult) {
    match settings.audio_mode {
        AudioMode::Passthrough => {
            args.extend(["-c:a".to_string(), "copy".to_string()]);
        }
        AudioMode::Opus96 => {
            args.extend([
                "-c:a".to_string(),
                "libopus".to_string(),
                "-b:a".to_string(),
                "96k".to_string(),
                "-ac".to_string(),
                "2".to_string(),
                "-af".to_string(),
                "aresample=async=1".to_string(),
            ]);
        }
        AudioMode::Auto => {
            if probe.audio_streams.is_empty() {
                args.extend(["-c:a".to_string(), "copy".to_string()]);
                return;
            }

            let all_efficient = probe.audio_streams.iter().all(|s| {
                let codec = s.codec.trim().to_ascii_lowercase();
                if codec == "opus" {
                    return true;
                }
                if codec == "aac" {
                    let ch_ok = s.channels.unwrap_or(2) <= 2;
                    let br_ok = s.bitrate.is_some_and(|b| b <= 128_000);
                    return ch_ok && br_ok;
                }
                false
            });
            // Im Reparatur-Modus liegt der Ton als FLAC vor: nie 1:1 kopieren.
            if all_efficient && !settings.repair_audio {
                args.extend(["-c:a".to_string(), "copy".to_string()]);
                return;
            }

            let max_channels = probe
                .audio_streams
                .iter()
                .filter_map(|s| s.channels)
                .max()
                .unwrap_or(2);

            if max_channels >= 5 {
                match settings.smart_audio_surround {
                    SmartAudioSurround::Copy if !settings.repair_audio => {
                        args.extend(["-c:a".to_string(), "copy".to_string()]);
                    }
                    _ => {
                        let bitrate = if max_channels >= 7 { "320k" } else { "256k" };
                        args.extend([
                            "-c:a".to_string(),
                            "libopus".to_string(),
                            "-b:a".to_string(),
                            bitrate.to_string(),
                            "-af".to_string(),
                            "aresample=async=1".to_string(),
                        ]);
                    }
                }
            } else if max_channels == 1 {
                args.extend([
                    "-c:a".to_string(),
                    "libopus".to_string(),
                    "-b:a".to_string(),
                    "64k".to_string(),
                    "-ac".to_string(),
                    "1".to_string(),
                    "-af".to_string(),
                    "aresample=async=1".to_string(),
                ]);
            } else {
                args.extend([
                    "-c:a".to_string(),
                    "libopus".to_string(),
                    "-b:a".to_string(),
                    "112k".to_string(),
                    "-ac".to_string(),
                    "2".to_string(),
                    "-af".to_string(),
                    "aresample=async=1".to_string(),
                ]);
            }
        }
    }
}

/// Kodiert die im RAM gepufferte Quelldatei per `pipe:0` direkt in die Zieldatei und meldet Live-Fortschritt.
#[allow(clippy::too_many_arguments)]
pub async fn run_encode_from_ram_cancellable<F>(
    ffmpeg_bin: &Path,
    ram_source: Vec<u8>,
    is_matroska_input: bool,
    output_path: &Path,
    crf: f64,
    encoder: ResolvedEncoder,
    settings: &AppSettings,
    interlaced: bool,
    probe: &ProbeResult,
    cancel_rx: &mut watch::Receiver<bool>,
    on_progress: F,
) -> Result<String, AppError>
where
    F: Fn(EncodeProgress) + Send + Sync + 'static,
{
    if *cancel_rx.borrow() {
        return Err(AppError::Cancelled);
    }

    let args = build_ffmpeg_pipe_encode_args(
        is_matroska_input,
        output_path,
        crf,
        encoder,
        settings,
        interlaced,
        probe,
    );

    let mut cmd = silent_command(ffmpeg_bin);
    cmd.args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd.spawn()?;
    let stdin_pipe = child.stdin.take();
    let mut stderr_pipe = child.stderr.take();

    // Streamt den kompletten RAM-Quellpuffer asynchron nach `pipe:0` und gibt den Speicher danach frei.
    let write_task = tokio::spawn(async move {
        if let Some(mut pipe) = stdin_pipe {
            const CHUNK: usize = 512 * 1024;
            for slice in ram_source.chunks(CHUNK) {
                if pipe.write_all(slice).await.is_err() {
                    break;
                }
            }
            let _ = pipe.shutdown().await;
        }
        drop(ram_source);
    });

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
                    kill_child_process_tree(&mut child).await;
                    write_task.abort();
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
                if let Some(idx) = tail_log
                    .char_indices()
                    .find(|(i, _)| *i >= drop_at)
                    .map(|(i, _)| i)
                {
                    tail_log.drain(..idx);
                }
            }

            pending.push_str(&chunk);
            while let Some(pos) = pending.find(['\r', '\n']) {
                let line: String = pending.drain(..=pos).collect();
                if let Some(progress) = parse_encode_progress_line(&line, probe.duration_secs) {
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

    let status = tokio::select! {
        res = child.wait() => res?,
        _ = wait_for_cancel(cancel_rx) => {
            kill_child_process_tree(&mut child).await;
            write_task.abort();
            return Err(AppError::Cancelled);
        }
    };

    write_task.abort();

    if !status.success() {
        if is_os_termination_exit_status(status) {
            return Err(AppError::Cancelled);
        }
        return Err(AppError::Internal(format!(
            "RAM-Pipe-Encode fehlgeschlagen ({status}): {}",
            tail_log.trim()
        )));
    }

    Ok(tail_log)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mkv_probe(size: u64) -> ProbeResult {
        ProbeResult {
            path: "film.mkv".to_string(),
            file_size_bytes: size,
            duration_secs: 3600.0,
            bitrate: Some(12_000_000),
            width: 1920,
            height: 1080,
            video_stream_index: 0,
            has_attached_pic: false,
            video_codec: "h264".to_string(),
            pix_fmt: Some("yuv420p".to_string()),
            fps: Some(23.976),
            audio_streams: vec![],
            subtitle_count: 0,
            subtitle_streams: vec![],
            has_bitmap_subtitles: false,
            is_hdr: false,
            color_primaries: None,
            color_transfer: None,
            color_space: None,
            format_name: None,
        }
    }

    #[test]
    fn checks_ram_source_buffer_eligibility_with_headroom() {
        let settings = AppSettings::default();
        let probe_10gb = mkv_probe(10 * 1024 * 1024 * 1024);

        // 40 GB frei -> 10 GB + 8 GB Reserve passt locker
        assert!(can_buffer_source_in_ram(
            Path::new("film.mkv"),
            &probe_10gb,
            &settings,
            40 * 1024 * 1024 * 1024
        ));

        // 12 GB frei -> 10 GB + 8 GB Reserve passt nicht -> SSD-Fallback
        assert!(!can_buffer_source_in_ram(
            Path::new("film.mkv"),
            &probe_10gb,
            &settings,
            12 * 1024 * 1024 * 1024
        ));

        // Untertitelfreie MP4 wird beim Einlesen verlustfrei als Matroska in den RAM gestreamt
        assert!(can_buffer_source_in_ram(
            Path::new("clip.mp4"),
            &probe_10gb,
            &settings,
            40 * 1024 * 1024 * 1024
        ));

        // MP4 mit Untertiteln fällt sicher auf Datei-Staging zurück (mov_text-Kompatibilität)
        let mut mp4_with_subs = probe_10gb.clone();
        mp4_with_subs.subtitle_count = 1;
        assert!(!can_buffer_source_in_ram(
            Path::new("clip.mp4"),
            &mp4_with_subs,
            &settings,
            40 * 1024 * 1024 * 1024
        ));

        // Legacy AVI braucht Remux -> wird beim Einlesen nach MKV im RAM gestreamt!
        assert!(can_buffer_source_in_ram(
            Path::new("old.avi"),
            &probe_10gb,
            &settings,
            40 * 1024 * 1024 * 1024
        ));
    }

    #[test]
    fn builds_pipe_encode_args_with_xerror_and_nvenc() {
        let settings = AppSettings::default();
        let probe = mkv_probe(2_000_000_000);
        let enc = ResolvedEncoder {
            ffmpeg_name: "av1_nvenc",
            codec: VideoCodec::Av1,
            backend: EncoderBackend::Nvenc,
        };
        let args = build_ffmpeg_pipe_encode_args(
            true,
            Path::new(r"C:\Temp_Encode\out.av1.mkv"),
            26.0,
            enc,
            &settings,
            false,
            &probe,
        );
        assert!(args.contains(&"-xerror".to_string()));
        assert!(args.windows(2).any(|w| w == ["-f", "matroska"]));
        assert!(args.windows(2).any(|w| w == ["-i", "pipe:0"]));
        assert!(args.windows(2).any(|w| w == ["-cq", "26"]));
        assert!(args.windows(2).any(|w| w == ["-fps_mode", "passthrough"]));
        assert_eq!(args.last().unwrap(), r"C:\Temp_Encode\out.av1.mkv");
    }

    #[test]
    fn detects_mp4_disguised_as_mkv_and_ebml_magic_bytes() {
        let settings = AppSettings::default();
        let mut fake_mkv = mkv_probe(150 * 1024 * 1024);
        fake_mkv.format_name = Some("mov,mp4,m4a,3gp,3g2,mj2".to_string());

        // MP4-Container mit `.mkv`-Endung darf NICHT roh als Matroska gepipt werden
        assert!(!is_pipe_friendly_container_for_probe(
            Path::new("misnamed.mkv"),
            &fake_mkv
        ));
        // Ohne Untertitel wird er stattdessen beim Einlesen verlustfrei als Matroska in den RAM gemuxt
        assert!(is_stream_remuxable_mp4(Path::new("misnamed.mkv"), &fake_mkv));
        assert!(can_buffer_source_in_ram(
            Path::new("misnamed.mkv"),
            &fake_mkv,
            &settings,
            40 * 1024 * 1024 * 1024
        ));

        // Mit Untertiteln fällt er sicher auf Datei-Staging zurück (kein Pipe-Crash)
        let mut fake_mkv_subs = fake_mkv.clone();
        fake_mkv_subs.subtitle_count = 1;
        assert!(!is_stream_remuxable_mp4(
            Path::new("misnamed.mkv"),
            &fake_mkv_subs
        ));
        assert!(!can_buffer_source_in_ram(
            Path::new("misnamed.mkv"),
            &fake_mkv_subs,
            &settings,
            40 * 1024 * 1024 * 1024
        ));

        // Echte Matroska-Datei bleibt direkt pipe-fähig
        let mut real_mkv = mkv_probe(150 * 1024 * 1024);
        real_mkv.format_name = Some("matroska,webm".to_string());
        assert!(is_pipe_friendly_container_for_probe(
            Path::new("real.mkv"),
            &real_mkv
        ));

        // EBML-Magic-Bytes-Prüfung
        assert!(has_matroska_ebml_header(&[0x1A, 0x45, 0xDF, 0xA3, 0x9F]));
        assert!(!has_matroska_ebml_header(&[0x00, 0x00, 0x00, 0x18, b'f', b't', b'y', b'p']));
        assert!(!has_matroska_ebml_header(&[]));
    }
}
