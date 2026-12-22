use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::media::tools::silent_command;

/// Ausgelesene Tonspur-Information aus `ffprobe`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AudioStreamInfo {
    pub index: usize,
    pub codec: String,
    pub channels: Option<i32>,
    #[serde(default)]
    pub bitrate: Option<i64>,
    pub language: Option<String>,
}

/// Ausgelesene Untertitel-Information aus `ffprobe`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleStreamInfo {
    pub index: usize,
    pub codec: String,
    pub language: Option<String>,
}

/// Strukturierte Mediendaten aus dem `ffprobe`-Schnellscan.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub path: String,
    pub file_size_bytes: u64,
    pub duration_secs: f64,
    pub bitrate: Option<i64>,
    pub width: i32,
    pub height: i32,
    #[serde(default)]
    pub video_stream_index: usize,
    #[serde(default)]
    pub has_attached_pic: bool,
    pub video_codec: String,
    pub pix_fmt: Option<String>,
    pub fps: Option<f64>,
    pub audio_streams: Vec<AudioStreamInfo>,
    pub subtitle_count: usize,
    #[serde(default)]
    pub subtitle_streams: Vec<SubtitleStreamInfo>,
    #[serde(default)]
    pub has_bitmap_subtitles: bool,
    pub is_hdr: bool,
    #[serde(default)]
    pub color_primaries: Option<String>,
    #[serde(default)]
    pub color_transfer: Option<String>,
    #[serde(default)]
    pub color_space: Option<String>,
    #[serde(default)]
    pub format_name: Option<String>,
    /// Gesetzt, wenn Ton- oder Untertitelspuren weit über das Bild hinauslaufen (kaputte
    /// Zeitstempel oder Kopfdaten): Länge des Bildes in Sekunden, auf die gekürzt werden darf.
    /// `duration_secs` ist dann schon die Bildlänge.
    #[serde(default)]
    pub trim_to_secs: Option<f64>,
    /// Anhänge (Schriften), die sich in eine neue MKV übernehmen lassen. Ohne MIME-Typ lehnt
    /// der Matroska-Muxer die ganze Datei ab, dann bleibt das hier `false`.
    #[serde(default)]
    pub has_attachments: bool,
    /// Dolby-Vision-Profil der Videospur. AV1-/HEVC-Encodes verlieren diese Daten.
    #[serde(default)]
    pub dolby_vision_profile: Option<i32>,
}

impl ProbeResult {
    fn format_tokens(&self) -> impl Iterator<Item = &str> {
        self.format_name
            .as_deref()
            .into_iter()
            .flat_map(|s| s.split(','))
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    /// True, wenn der echte Container laut `ffprobe` Matroska oder WebM ist.
    pub fn is_matroska_container(&self) -> bool {
        self.format_tokens()
            .any(|t| matches!(t, "matroska" | "webm"))
    }

    /// True, wenn der echte Container laut `ffprobe` MP4/MOV/M4V/3GP ist (auch bei falscher Dateiendung wie `.mkv`).
    pub fn is_mp4_mov_container(&self) -> bool {
        self.format_tokens()
            .any(|t| matches!(t, "mp4" | "mov" | "m4v" | "3gp" | "3g2"))
    }

    /// True, wenn der echte Container ohne Rückwärts-Seek zuverlässig über `pipe:0` gelesen werden kann.
    pub fn is_pipe_friendly_format(&self) -> bool {
        self.format_tokens()
            .any(|t| matches!(t, "matroska" | "webm" | "mpegts" | "flv" | "mpeg" | "mpegvideo"))
    }

    /// True, wenn der echte Container ein Legacy-Format ist, das vorab sauber nach Matroska gemuxt werden sollte.
    pub fn is_legacy_remux_format(&self) -> bool {
        self.format_tokens()
            .any(|t| matches!(t, "asf" | "avi" | "flv" | "mpeg" | "mpegvideo"))
    }
}

#[derive(Debug, Deserialize)]
struct RawFfprobeOutput {
    #[serde(default)]
    streams: Vec<RawStream>,
    format: Option<RawFormat>,
}

#[derive(Debug, Deserialize)]
struct RawStream {
    index: Option<usize>,
    duration: Option<String>,
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<i32>,
    height: Option<i32>,
    pix_fmt: Option<String>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    bit_rate: Option<String>,
    channels: Option<i32>,
    color_transfer: Option<String>,
    color_primaries: Option<String>,
    color_space: Option<String>,
    disposition: Option<RawDisposition>,
    #[serde(default)]
    tags: HashMap<String, String>,
    #[serde(default)]
    side_data_list: Vec<RawSideData>,
}

#[derive(Debug, Deserialize)]
struct RawSideData {
    dv_profile: Option<i32>,
}

#[derive(Debug, Deserialize)]
struct RawDisposition {
    attached_pic: Option<i32>,
}

#[derive(Debug, Deserialize)]
struct RawFormat {
    format_name: Option<String>,
    duration: Option<String>,
    bit_rate: Option<String>,
    size: Option<String>,
}

fn normalize_color_tag(raw: Option<&str>) -> Option<String> {
    raw.map(|v| v.trim().to_ascii_lowercase())
        .filter(|v| !v.is_empty() && v != "unknown")
}

/// Liest Matroska-Zeitangaben wie `00:39:50.760000000` (Tag `DURATION` je Spur).
fn parse_hms(raw: &str) -> Option<f64> {
    let mut parts = raw.trim().split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let sec: f64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// Länge der Videospur: eigene Angabe der Spur, sonst der Matroska-Tag `DURATION`.
fn video_stream_duration(stream: &RawStream) -> Option<f64> {
    stream
        .duration
        .as_deref()
        .and_then(|d| d.parse::<f64>().ok())
        .or_else(|| {
            stream
                .tags
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("duration"))
                .and_then(|(_, v)| parse_hms(v))
        })
        .filter(|d| d.is_finite() && *d > 0.0)
}

/// Wählt die verlässliche Laufzeit. Die Container-Laufzeit richtet sich nach der längsten Spur.
/// Läuft eine Ton- oder Untertitelspur weit über das Bild hinaus (kaputte Zeitstempel oder
/// Kopfdaten, z. B. AVI mit 122 Stunden Ton bei 21 Minuten Bild), zählt die Bildlänge, und
/// `trim_to_secs` meldet, dass die übrigen Spuren auf sie gekürzt werden dürfen.
/// „Weit“ heißt: mehr als die Toleranz der Laufzeitprüfung (3 %, mindestens 5 s).
pub fn plausible_duration(container_secs: f64, video_secs: Option<f64>) -> (f64, Option<f64>) {
    let Some(video) = video_secs else {
        return (container_secs.max(0.0), None);
    };
    if !container_secs.is_finite() || container_secs <= 0.0 {
        return (video, None);
    }
    let tolerance = (video * crate::media::safe_replace::MAX_DURATION_DRIFT_PCT)
        .max(crate::media::safe_replace::MAX_DURATION_DRIFT_SECS);
    if container_secs - video > tolerance {
        (video, Some(video))
    } else {
        (container_secs, None)
    }
}

fn parse_fraction(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "0/0" {
        return None;
    }
    if let Some((num_s, den_s)) = trimmed.split_once('/') {
        let num: f64 = num_s.parse().ok()?;
        let den: f64 = den_s.parse().ok()?;
        if den <= 0.0 || num <= 0.0 {
            return None;
        }
        Some(num / den)
    } else {
        let val: f64 = trimmed.parse().ok()?;
        (val > 0.0).then_some(val)
    }
}

/// Parst die JSON-Ausgabe von `ffprobe` in ein typisiertes `ProbeResult`.
pub fn parse_ffprobe_json(
    json_str: &str,
    path: &Path,
    file_size_bytes: u64,
) -> Result<ProbeResult, AppError> {
    let raw: RawFfprobeOutput = serde_json::from_str(json_str)?;

    let has_attached_pic = raw.streams.iter().any(|s| {
        s.codec_type.as_deref() == Some("video")
            && s.disposition
                .as_ref()
                .and_then(|d| d.attached_pic)
                .unwrap_or(0)
                != 0
    });

    let (fallback_video_idx, video_stream) = raw
        .streams
        .iter()
        .enumerate()
        .find(|(_, s)| {
            s.codec_type.as_deref() == Some("video")
                && s.disposition
                    .as_ref()
                    .and_then(|d| d.attached_pic)
                    .unwrap_or(0)
                    == 0
        })
        .ok_or_else(|| {
            AppError::InvalidConfig(format!(
                "Keine gültige Videospur in '{}' gefunden",
                path.display()
            ))
        })?;
    let video_stream_index = video_stream.index.unwrap_or(fallback_video_idx);

    let width = video_stream.width.unwrap_or(0);
    let height = video_stream.height.unwrap_or(0);
    if width <= 0 || height <= 0 {
        return Err(AppError::InvalidConfig(format!(
            "Ungültige Video-Auflösung ({width}x{height}) in '{}'",
            path.display()
        )));
    }

    let video_codec = video_stream
        .codec_name
        .clone()
        .unwrap_or_else(|| "unknown".to_string())
        .to_ascii_lowercase();

    let fps = video_stream
        .avg_frame_rate
        .as_deref()
        .and_then(parse_fraction)
        .or_else(|| video_stream.r_frame_rate.as_deref().and_then(parse_fraction));

    let format_name = raw
        .format
        .as_ref()
        .and_then(|f| f.format_name.as_deref())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let format_duration = raw
        .format
        .as_ref()
        .and_then(|f| f.duration.as_deref())
        .and_then(|d| d.parse::<f64>().ok())
        .unwrap_or(0.0);

    let (duration_secs, trim_to_secs) =
        plausible_duration(format_duration, video_stream_duration(video_stream));

    let effective_size = if file_size_bytes > 0 {
        file_size_bytes
    } else {
        raw.format
            .as_ref()
            .and_then(|f| f.size.as_deref())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0)
    };

    let format_bitrate = raw
        .format
        .as_ref()
        .and_then(|f| f.bit_rate.as_deref())
        .and_then(|b| b.parse::<i64>().ok());
    // Die Container-Bitrate ist Größe ÷ Container-Laufzeit. Stimmt die Laufzeit nicht,
    // stimmt auch sie nicht: dann aus Größe und Bildlänge neu rechnen.
    let format_bitrate = match trim_to_secs {
        Some(_) if effective_size > 0 && duration_secs > 0.0 => {
            Some((effective_size as f64 * 8.0 / duration_secs) as i64)
        }
        _ => format_bitrate,
    };
    let bitrate = format_bitrate.or_else(|| {
        video_stream
            .bit_rate
            .as_deref()
            .and_then(|b| b.parse::<i64>().ok())
    });

    let color_transfer = normalize_color_tag(video_stream.color_transfer.as_deref());
    let color_primaries = normalize_color_tag(video_stream.color_primaries.as_deref());
    let color_space = normalize_color_tag(video_stream.color_space.as_deref());
    let is_hdr = matches!(
        color_transfer.as_deref(),
        Some("smpte2084" | "arib-std-b67")
    ) || color_primaries.as_deref() == Some("bt2020");

    let mut audio_streams = Vec::new();
    let mut subtitle_streams = Vec::new();
    let mut subtitle_count = 0usize;
    let mut has_bitmap_subtitles = false;

    for (fallback_idx, stream) in raw.streams.iter().enumerate() {
        match stream.codec_type.as_deref() {
            Some("audio") => {
                let lang = stream
                    .tags
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("language"))
                    .map(|(_, v)| v.clone());
                let audio_bitrate = stream
                    .bit_rate
                    .as_deref()
                    .and_then(|b| b.parse::<i64>().ok());
                audio_streams.push(AudioStreamInfo {
                    index: stream.index.unwrap_or(fallback_idx),
                    codec: stream
                        .codec_name
                        .clone()
                        .unwrap_or_else(|| "unknown".to_string()),
                    channels: stream.channels,
                    bitrate: audio_bitrate,
                    language: lang,
                });
            }
            Some("subtitle") => {
                subtitle_count += 1;
                let lang = stream
                    .tags
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("language"))
                    .map(|(_, v)| v.clone());
                let sub_codec = stream
                    .codec_name
                    .clone()
                    .unwrap_or_else(|| "unknown".to_string());
                if matches!(
                    sub_codec.trim().to_ascii_lowercase().as_str(),
                    "hdmv_pgs_subtitle" | "dvd_subtitle" | "dvb_subtitle" | "xsub"
                ) {
                    has_bitmap_subtitles = true;
                }
                subtitle_streams.push(SubtitleStreamInfo {
                    index: stream.index.unwrap_or(fallback_idx),
                    codec: sub_codec,
                    language: lang,
                });
            }
            _ => {}
        }
    }

    let mut attachments = raw
        .streams
        .iter()
        .filter(|s| s.codec_type.as_deref() == Some("attachment"))
        .peekable();
    let has_attachments = attachments.peek().is_some()
        && attachments.all(|s| {
            s.tags
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case("mimetype") && !v.trim().is_empty())
        });
    let dolby_vision_profile = video_stream.side_data_list.iter().find_map(|d| d.dv_profile);

    Ok(ProbeResult {
        path: path.to_string_lossy().into_owned(),
        file_size_bytes: effective_size,
        duration_secs,
        bitrate,
        width,
        height,
        video_stream_index,
        has_attached_pic,
        video_codec,
        pix_fmt: video_stream.pix_fmt.clone(),
        fps,
        audio_streams,
        subtitle_count,
        subtitle_streams,
        has_bitmap_subtitles,
        is_hdr,
        color_primaries,
        color_transfer,
        color_space,
        format_name,
        trim_to_secs,
        has_attachments,
        dolby_vision_profile,
    })
}

fn format_ffprobe_failure_message(path: &Path, stderr: &str, exit_code: Option<i32>) -> String {
    let trimmed = stderr.trim();
    if !trimmed.is_empty() {
        format!("ffprobe fehlgeschlagen für '{}': {}", path.display(), trimmed)
    } else {
        let code_label = exit_code
            .map(|c| c.to_string())
            .unwrap_or_else(|| "unbekannt".to_string());
        format!(
            "ffprobe fehlgeschlagen für '{}': Exit-Code {}",
            path.display(),
            code_label
        )
    }
}

/// Erkennt an der `ffprobe`-Fehlerausgabe, dass die Datei selbst kaputt ist
/// (fehlender MP4-Index, kaputter Matroska-Kopf, abgeschnittene Datei …).
/// Zugriffsfehler wie „No such file“, „Permission denied“ oder „Input/output error“
/// zählen bewusst nicht dazu: Die Datei kann dort heil sein, nur das Laufwerk hakt.
pub(crate) fn is_corrupt_media_stderr(stderr: &str) -> bool {
    const SIGNATURES: &[&str] = &[
        "moov atom not found",
        "invalid data found when processing input",
        "ebml header parsing failed",
        "file ended prematurely",
        "error reading header",
        "end of file",
    ];
    let lower = stderr.to_ascii_lowercase();
    let access_problem = lower.contains("no such file")
        || lower.contains("permission denied")
        || lower.contains("input/output error");
    !access_problem && SIGNATURES.iter().any(|sig| lower.contains(sig))
}

/// Prüft die ersten 64 KiB: Bestehen sie nur aus Nullbytes, wurde die Datei nie fertig
/// geschrieben (vorab reservierter Platz eines abgebrochenen Downloads oder einer Kopie).
pub(crate) fn starts_with_only_zero_bytes(path: &Path) -> bool {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let mut buf = Vec::with_capacity(64 * 1024);
    if file.take(64 * 1024).read_to_end(&mut buf).is_err() || buf.is_empty() {
        return false;
    }
    buf.iter().all(|&b| b == 0)
}

/// Führt einen schnellen `ffprobe`-Scan auf `path` aus.
pub async fn probe_file(ffprobe_bin: &Path, path: &Path) -> Result<ProbeResult, AppError> {
    let file_size_bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);

    let output = silent_command(ffprobe_bin)
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path)
        .output()
        .await?;

    if !output.status.success() {
        if crate::media::tools::is_os_termination_exit_status(output.status) {
            return Err(AppError::Cancelled);
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        let message = format_ffprobe_failure_message(path, &stderr, output.status.code());
        if is_corrupt_media_stderr(&stderr) {
            let hint = if starts_with_only_zero_bytes(path) {
                " – Hinweis: Der Dateianfang besteht nur aus Nullbytes, vermutlich ein \
                 abgebrochener Download oder eine unvollständige Kopie."
            } else {
                ""
            };
            return Err(AppError::CorruptMedia(format!("{message}{hint}")));
        }
        return Err(AppError::Internal(message));
    }

    let json_str = String::from_utf8_lossy(&output.stdout);
    parse_ffprobe_json(&json_str, path, file_size_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_1080p_h264_probe_json() {
        let json = r#"{
            "streams": [
                {
                    "index": 0,
                    "codec_type": "video",
                    "codec_name": "h264",
                    "width": 1920,
                    "height": 1080,
                    "pix_fmt": "yuv420p",
                    "avg_frame_rate": "24000/1001"
                },
                {
                    "index": 1,
                    "codec_type": "audio",
                    "codec_name": "dts",
                    "channels": 6,
                    "bit_rate": "1536000",
                    "tags": { "language": "ger" }
                },
                {
                    "index": 2,
                    "codec_type": "subtitle",
                    "codec_name": "subrip"
                }
            ],
            "format": {
                "duration": "5420.125",
                "bit_rate": "12500000",
                "size": "8468945000"
            }
        }"#;

        let res = parse_ffprobe_json(json, Path::new(r"\\NAS\Filme\Test.mkv"), 8_468_945_000)
            .expect("Probe-JSON sollte gültig sein");

        assert_eq!(res.width, 1920);
        assert_eq!(res.height, 1080);
        assert_eq!(res.video_stream_index, 0);
        assert!(!res.has_attached_pic);
        assert_eq!(res.video_codec, "h264");
        assert!(!res.is_hdr);
        assert!((res.duration_secs - 5420.125).abs() < 0.001);
        assert!((res.fps.unwrap() - 23.976).abs() < 0.01);
        assert_eq!(res.audio_streams.len(), 1);
        assert_eq!(res.audio_streams[0].bitrate, Some(1_536_000));
        assert_eq!(res.audio_streams[0].language.as_deref(), Some("ger"));
        assert_eq!(res.subtitle_count, 1);
        assert_eq!(res.subtitle_streams.len(), 1);
        assert_eq!(res.subtitle_streams[0].index, 2);
        assert_eq!(res.subtitle_streams[0].codec, "subrip");
        assert!(!res.has_bitmap_subtitles);
    }

    #[test]
    fn detects_bitmap_subtitles_for_mp4_safety() {
        let json = r#"{
            "streams": [
                {
                    "index": 0,
                    "codec_type": "video",
                    "codec_name": "h264",
                    "width": 1920,
                    "height": 1080
                },
                {
                    "index": 1,
                    "codec_type": "subtitle",
                    "codec_name": "hdmv_pgs_subtitle"
                }
            ],
            "format": { "duration": "90.0" }
        }"#;

        let res = parse_ffprobe_json(json, Path::new("bd.mkv"), 1024).expect("PGS JSON");
        assert_eq!(res.subtitle_count, 1);
        assert!(res.has_bitmap_subtitles);
    }

    #[test]
    fn detects_4k_hdr_and_skips_attached_cover() {
        let json = r#"{
            "streams": [
                {
                    "index": 0,
                    "codec_type": "video",
                    "codec_name": "mjpeg",
                    "width": 600,
                    "height": 900,
                    "disposition": { "attached_pic": 1 }
                },
                {
                    "index": 1,
                    "codec_type": "video",
                    "codec_name": "hevc",
                    "width": 3840,
                    "height": 2160,
                    "pix_fmt": "yuv420p10le",
                    "color_transfer": "smpte2084",
                    "color_primaries": "bt2020",
                    "color_space": "bt2020nc",
                    "avg_frame_rate": "24/1"
                }
            ],
            "format": { "duration": "120.0" }
        }"#;

        let res = parse_ffprobe_json(json, Path::new("movie.mkv"), 1024).expect("4K HDR JSON");
        assert_eq!(res.video_codec, "hevc");
        assert_eq!(res.video_stream_index, 1);
        assert!(res.has_attached_pic);
        assert_eq!(res.width, 3840);
        assert!(res.is_hdr);
        assert_eq!(res.color_primaries.as_deref(), Some("bt2020"));
        assert_eq!(res.color_transfer.as_deref(), Some("smpte2084"));
        assert_eq!(res.color_space.as_deref(), Some("bt2020nc"));
    }

    #[test]
    fn errors_when_no_video_stream_present() {
        let json = r#"{ "streams": [{ "index": 0, "codec_type": "audio", "codec_name": "aac" }], "format": {} }"#;
        let err = parse_ffprobe_json(json, Path::new("audio_only.m4a"), 512)
            .expect_err("Ohne Videospur muss Fehler kommen");
        assert!(err.to_string().contains("Videospur"));
    }

    #[test]
    fn detects_corrupt_media_but_not_access_problems() {
        let moov = "[mov,mp4,m4a,3gp,3g2,mj2 @ 0000016f3a4cdf00] moov atom not found\n\
                    x.mp4: Invalid data found when processing input";
        assert!(is_corrupt_media_stderr(moov));
        assert!(is_corrupt_media_stderr("[matroska,webm @ 0] EBML header parsing failed"));
        assert!(is_corrupt_media_stderr("File ended prematurely at pos. 575"));
        assert!(is_corrupt_media_stderr("x.avi: End of file"));

        assert!(!is_corrupt_media_stderr("x.mkv: No such file or directory"));
        assert!(!is_corrupt_media_stderr("x.mkv: Permission denied"));
        assert!(!is_corrupt_media_stderr("x.mkv: Input/output error"));
        assert!(!is_corrupt_media_stderr(""));
    }

    #[test]
    fn detects_zero_filled_file_start() {
        let dir = std::env::temp_dir().join(format!("bitcrimp-zero-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let zeros = dir.join("zeros.mp4");
        let real = dir.join("real.mp4");
        let empty = dir.join("empty.mp4");
        std::fs::write(&zeros, vec![0u8; 200 * 1024]).unwrap();
        let mut data = vec![0u8; 100 * 1024];
        data[4..8].copy_from_slice(b"ftyp");
        std::fs::write(&real, data).unwrap();
        std::fs::write(&empty, []).unwrap();

        assert!(starts_with_only_zero_bytes(&zeros));
        assert!(!starts_with_only_zero_bytes(&real));
        assert!(!starts_with_only_zero_bytes(&empty));
        assert!(!starts_with_only_zero_bytes(&dir.join("missing.mp4")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn formats_ffprobe_failure_message_with_and_without_stderr() {
        let path = Path::new(r"Z:\media\broken.mkv");

        let with_stderr = format_ffprobe_failure_message(
            path,
            "  File ended prematurely at pos. 575\n",
            Some(1),
        );
        assert_eq!(
            with_stderr,
            r"ffprobe fehlgeschlagen für 'Z:\media\broken.mkv': File ended prematurely at pos. 575"
        );

        let without_stderr_code = format_ffprobe_failure_message(path, "   \n", Some(1));
        assert_eq!(
            without_stderr_code,
            r"ffprobe fehlgeschlagen für 'Z:\media\broken.mkv': Exit-Code 1"
        );

        let without_stderr_none = format_ffprobe_failure_message(path, "", None);
        assert_eq!(
            without_stderr_none,
            r"ffprobe fehlgeschlagen für 'Z:\media\broken.mkv': Exit-Code unbekannt"
        );
    }

    #[test]
    fn parses_real_container_format_even_with_mismatched_extension() {
        let json = r#"{
            "streams": [
                {
                    "index": 0,
                    "codec_type": "video",
                    "codec_name": "h264",
                    "width": 1280,
                    "height": 720
                }
            ],
            "format": {
                "format_name": "mov,mp4,m4a,3gp,3g2,mj2",
                "duration": "1802.6"
            }
        }"#;

        let res = parse_ffprobe_json(json, Path::new("misnamed_mp4.mkv"), 144_635_649)
            .expect("Misnamed MP4 JSON sollte gültig sein");
        assert_eq!(res.format_name.as_deref(), Some("mov,mp4,m4a,3gp,3g2,mj2"));
        assert!(res.is_mp4_mov_container());
        assert!(!res.is_matroska_container());
        assert!(!res.is_pipe_friendly_format());
    }

    fn probe_with_durations(video: &str, format_duration: &str, size: u64) -> ProbeResult {
        let json = format!(
            r#"{{
            "streams": [
                {{ "index": 0, "codec_type": "video", "codec_name": "mpeg4",
                   "width": 640, "height": 480, "avg_frame_rate": "25/1", {video} }},
                {{ "index": 1, "codec_type": "audio", "codec_name": "aac", "channels": 2 }}
            ],
            "format": {{ "duration": "{format_duration}", "bit_rate": "8319", "size": "{size}" }}
        }}"#
        );
        parse_ffprobe_json(&json, Path::new("clip.avi"), size).expect("Probe-JSON gültig")
    }

    #[test]
    fn bogus_container_duration_falls_back_to_video_length() {
        // Echter Fall: AVI meldet 122 h (kaputte aac-Kopfdaten), das Bild ist 21,6 min lang.
        let res = probe_with_durations(r#""duration": "1293.520000""#, "441374.058667", 458_987_584);
        assert!((res.duration_secs - 1293.52).abs() < 0.01);
        assert_eq!(res.trim_to_secs, Some(1293.52));
        // Bitrate aus Größe und Bildlänge statt der unsinnigen 8 kbit/s des Containers
        let bitrate = res.bitrate.unwrap();
        assert!((2_800_000..2_900_000).contains(&bitrate), "{bitrate}");
    }

    #[test]
    fn matroska_duration_tag_detects_overlong_audio_in_output() {
        // Echter Fall: Ausgabe 16 917 s lang, weil der mp3-Ton weit über das Bild hinausläuft.
        let res = probe_with_durations(
            r#""tags": { "DURATION": "00:26:08.068000000" }"#,
            "16917.686",
            300_000_000,
        );
        assert!((res.duration_secs - 1568.068).abs() < 0.01);
        assert!(res.trim_to_secs.is_some());
    }

    #[test]
    fn normal_files_keep_container_duration() {
        // Ton 2 s länger als das Bild: normal, nichts kürzen.
        let res = probe_with_durations(r#""duration": "100.0""#, "102.0", 1_000_000);
        assert!((res.duration_secs - 102.0).abs() < 0.001);
        assert_eq!(res.trim_to_secs, None);
        assert_eq!(res.bitrate, Some(8319));
        // Ohne Angabe zur Videospur (häufig bei MKV) zählt der Container.
        assert_eq!(plausible_duration(5420.0, None), (5420.0, None));
        // Container ohne Laufzeit: Bildlänge nehmen, aber nichts kürzen.
        assert_eq!(plausible_duration(0.0, Some(60.0)), (60.0, None));
        assert_eq!(parse_hms("01:02:03.500000000"), Some(3723.5));
        assert_eq!(parse_hms("kaputt"), None);
    }

    #[test]
    fn detects_dolby_vision_and_usable_attachments() {
        let json = |mime: &str| {
            format!(
                r#"{{"streams":[
                {{"index":0,"codec_type":"video","codec_name":"hevc","width":3840,"height":2160,
                  "side_data_list":[{{"side_data_type":"DOVI configuration record","dv_profile":5}}]}},
                {{"index":1,"codec_type":"attachment","tags":{{"filename":"a.ttf"{mime}}}}}],
                "format":{{"duration":"100.0","size":"5000000"}}}}"#
            )
        };
        let probe = parse_ffprobe_json(&json(r#","mimetype":"font/ttf""#), Path::new("a.mkv"), 5_000_000).unwrap();
        assert_eq!(probe.dolby_vision_profile, Some(5));
        assert!(probe.has_attachments);
        // Ohne MIME-Typ würde der Matroska-Muxer die ganze Ausgabe ablehnen.
        assert!(!parse_ffprobe_json(&json(""), Path::new("a.mkv"), 5_000_000).unwrap().has_attachments);
    }
}
