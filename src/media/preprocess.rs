//! Container-Bereinigung & Sprachfilter vor `ab-av1` (entfernt `attached_pic`, glättet Legacy-Container, filtert Audio-/Untertitelspuren).

use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::io::AsyncReadExt;
use tokio::sync::watch;

use crate::error::AppError;
use crate::media::ffprobe::ProbeResult;
use crate::media::staging::StagingLease;
use crate::media::tools::silent_command;
use crate::models::AppSettings;

const LEGACY_REMUX_EXTENSIONS: &[&str] = &["wmv", "asf", "avi", "flv", "mpg", "mpeg", "vob"];

/// Berechnete Stream-Auswahl für den verlustfreien Container-Remux.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamSelection {
    /// `None` = alle Tonspuren behalten (`-map 0:a?`), `Some(ids)` = nur diese Stream-Indizes.
    pub audio_indices: Option<Vec<usize>>,
    /// `None` = alle Untertitel behalten (`-map 0:s?`), `Some(ids)` = nur diese (leer = keine).
    pub subtitle_indices: Option<Vec<usize>>,
    /// `true`, wenn mindestens eine Ton- oder Untertitelspur herausgefiltert wird.
    pub drops_any_stream: bool,
}

/// Normalisiert ISO-639-1/-2-Codes und gängige Sprachnamen auf einheitliche 3-Buchstaben-Kürzel.
pub fn normalize_language_code(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return String::new();
    }
    let base = trimmed.split(['-', '_']).next().unwrap_or(trimmed.as_str());
    match base {
        "de" | "deu" | "ger" | "deutsch" | "german" => "deu".to_string(),
        "en" | "eng" | "english" | "englisch" => "eng".to_string(),
        "ja" | "jpn" | "japanese" | "japanisch" => "jpn".to_string(),
        "fr" | "fra" | "fre" | "french" | "franzoesisch" | "französisch" => "fra".to_string(),
        "es" | "spa" | "spanish" | "spanisch" => "spa".to_string(),
        "it" | "ita" | "italian" | "italienisch" => "ita".to_string(),
        "tr" | "tur" | "turkish" | "tuerkisch" | "türkisch" => "tur".to_string(),
        "ru" | "rus" | "russian" | "russisch" => "rus".to_string(),
        "pl" | "pol" | "polish" | "polnisch" => "pol".to_string(),
        "ko" | "kor" | "korean" | "koreanisch" => "kor".to_string(),
        "zh" | "zho" | "chi" | "chinese" | "chinesisch" => "zho".to_string(),
        "none" | "keine" | "off" => "none".to_string(),
        "und" | "unknown" => "und".to_string(),
        other => other.to_string(),
    }
}

fn normalize_filter_list(raw: &[String]) -> Vec<String> {
    raw.iter()
        .map(|s| normalize_language_code(s))
        .filter(|s| !s.is_empty())
        .collect()
}

/// Ermittelt aus den Spracheinstellungen und den `ffprobe`-Spuren, welche Streams behalten werden.
pub fn compute_stream_selection(probe: &ProbeResult, settings: &AppSettings) -> StreamSelection {
    let mut drops_any_stream = false;

    let audio_filter = normalize_filter_list(&settings.keep_audio_languages);
    let audio_indices = if audio_filter.is_empty() || probe.audio_streams.is_empty() {
        None
    } else {
        let matched: Vec<usize> = probe
            .audio_streams
            .iter()
            .filter(|s| {
                s.language
                    .as_deref()
                    .map(normalize_language_code)
                    .is_some_and(|code| audio_filter.contains(&code))
            })
            .map(|s| s.index)
            .collect();

        // Stumm-Schutz: Wenn keine Spur zur Wunschsprache passt, alle Tonspuren behalten.
        if matched.is_empty() || matched.len() == probe.audio_streams.len() {
            None
        } else {
            drops_any_stream = true;
            Some(matched)
        }
    };

    let sub_filter = normalize_filter_list(&settings.keep_subtitle_languages);
    let subtitle_indices = if sub_filter.iter().any(|l| l == "none") {
        if probe.subtitle_count > 0 || !probe.subtitle_streams.is_empty() {
            drops_any_stream = true;
            Some(Vec::new())
        } else {
            None
        }
    } else if sub_filter.is_empty() || probe.subtitle_streams.is_empty() {
        None
    } else {
        let matched: Vec<usize> = probe
            .subtitle_streams
            .iter()
            .filter(|s| {
                s.language
                    .as_deref()
                    .map(normalize_language_code)
                    .is_some_and(|code| sub_filter.contains(&code))
            })
            .map(|s| s.index)
            .collect();

        if matched.len() < probe.subtitle_streams.len() {
            drops_any_stream = true;
            Some(matched)
        } else {
            None
        }
    };

    StreamSelection {
        audio_indices,
        subtitle_indices,
        drops_any_stream,
    }
}

/// Reduziert `ProbeResult` für `ab-av1` auf die nach dem Remux übrig gebliebenen Spuren.
pub fn filter_probe_for_selection(probe: &ProbeResult, selection: &StreamSelection) -> ProbeResult {
    let mut filtered = probe.clone();
    filtered.video_stream_index = 0;
    filtered.has_attached_pic = false;

    if let Some(ref keep_audio) = selection.audio_indices {
        filtered
            .audio_streams
            .retain(|s| keep_audio.contains(&s.index));
    }

    if let Some(ref keep_subs) = selection.subtitle_indices {
        filtered
            .subtitle_streams
            .retain(|s| keep_subs.contains(&s.index));
        filtered.subtitle_count = filtered.subtitle_streams.len();
        filtered.has_bitmap_subtitles = filtered.subtitle_streams.iter().any(|s| {
            matches!(
                s.codec.trim().to_ascii_lowercase().as_str(),
                "hdmv_pgs_subtitle" | "dvd_subtitle" | "dvb_subtitle" | "xsub"
            )
        });
    }

    filtered
}

/// Prüft, ob die Eingabedatei vor `ab-av1` sauber in MKV umgepackt werden muss.
pub fn needs_input_remux(path: &Path, probe: &ProbeResult, settings: &AppSettings) -> bool {
    if settings.repair_audio && !probe.audio_streams.is_empty() {
        return true;
    }

    if probe.has_attached_pic {
        return true;
    }

    if compute_stream_selection(probe, settings).drops_any_stream {
        return true;
    }

    if probe.format_name.is_some() {
        return probe.is_legacy_remux_format();
    }

    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| LEGACY_REMUX_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Erkennt Fehler, bei denen `ffmpeg` (mit `-xerror`) an kaputten Audio-Paketen abbricht,
/// z. B. `[mp3float] Header missing` oder `[aist#0:1/ac3] Invalid data found` in alten AVI-Dateien.
///
/// Bewusst allgemein: Jede Fehlerzeile eines Ton-Decoders zählt, egal welcher Codec (aac, mp3,
/// ac3 …) und welcher Fehlercode („Invalid data“, „Operation not permitted“ …). Dazu kommt der
/// Abbruch des Ton-Filters, wenn kaputte Pakete mitten im Film ein anderes Tonformat vortäuschen.
pub fn is_audio_decode_failure(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.lines().any(|line| {
        let audio_decoder_error = line.contains("[aist#")
            && (line.contains("[dec:")
                || line.contains("invalid data found")
                || line.contains("error submitting packet to decoder"))
            && line.contains("error");
        let audio_filter_error =
            line.contains("[af#") && line.contains("error reinitializing filters");
        let mp3_header = line.contains("[mp3float") && line.contains("header missing");
        audio_decoder_error || audio_filter_error || mp3_header
    })
}

/// Erkennt kaputte Bilddaten: Der Bild-Decoder selbst meldet ungültige Daten.
/// Reine Tonfehler erzeugen diese Zeilen nicht (geprüft an 75 echten Fällen).
pub fn is_video_decode_failure(message: &str) -> bool {
    message.to_ascii_lowercase().lines().any(|line| {
        line.contains("[vist#") && line.contains("[dec:") && line.contains("invalid data found")
    })
}

/// Eingabe-Optionen für den Reparatur-Modus: kaputte Audio-Pakete überspringen statt abbrechen.
/// `-drop_changed:a` verwirft Ton-Bilder, die nach einem kaputten Paket plötzlich ein anderes
/// Format melden (Kanäle, Abtastrate). Sonst bricht ffmpeg beim Neuaufbau des Ton-Filters ab.
pub fn push_repair_input_args(args: &mut Vec<String>, repair_audio: bool) {
    if repair_audio {
        args.extend([
            "-err_detect".to_string(),
            "ignore_err".to_string(),
            "-drop_changed:a".to_string(),
            "1".to_string(),
        ]);
    }
}

/// Codec-Optionen fürs Umpacken. Im Reparatur-Modus wird der Ton fehlertolerant dekodiert und
/// verlustfrei als FLAC zwischengespeichert, damit der spätere Encode (mit `-xerror`) nicht abbricht.
pub fn push_remux_codec_args(args: &mut Vec<String>, convert_subs_to_srt: bool, repair_audio: bool) {
    if !convert_subs_to_srt && !repair_audio {
        args.extend(["-c".to_string(), "copy".to_string()]);
        return;
    }
    args.extend([
        "-c:v".to_string(),
        "copy".to_string(),
        "-c:a".to_string(),
        if repair_audio { "flac" } else { "copy" }.to_string(),
        "-c:s".to_string(),
        if convert_subs_to_srt { "srt" } else { "copy" }.to_string(),
    ]);
}

/// Nimmt Anhänge (Schriften für ASS-Untertitel) unverändert mit. Nur verwenden, wenn
/// `ProbeResult::has_attachments` gesetzt ist, und nur für Matroska.
pub fn attachment_args() -> [String; 4] {
    ["-map", "0:t?", "-c:t", "copy"].map(str::to_string)
}

/// Baut die `ffmpeg`-Argumente für das verlustfreie Umpacken (Remux) nach Matroska.
pub fn build_remux_args(
    input: &Path,
    output: &Path,
    video_stream_index: usize,
    selection: &StreamSelection,
    convert_subs_to_srt: bool,
    repair_audio: bool,
    has_attachments: bool,
) -> Vec<String> {
    let mut args = vec![
        "-hide_banner".to_string(),
        "-nostdin".to_string(),
        "-y".to_string(),
        "-fflags".to_string(),
        "+genpts".to_string(),
    ];
    push_repair_input_args(&mut args, repair_audio);
    args.extend([
        "-i".to_string(),
        input.to_string_lossy().into_owned(),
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

    if has_attachments {
        args.extend(attachment_args());
    }

    args.extend([
        "-map_chapters".to_string(),
        "0".to_string(),
        "-dn".to_string(),
        "-max_muxing_queue_size".to_string(),
        "4096".to_string(),
    ]);

    push_remux_codec_args(&mut args, convert_subs_to_srt, repair_audio);

    args.push(output.to_string_lossy().into_owned());
    args
}

async fn wait_for_cancel(cancel_rx: &mut watch::Receiver<bool>) {
    while !*cancel_rx.borrow_and_update() {
        if cancel_rx.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_remux_once(
    ffmpeg_bin: &Path,
    input: &Path,
    output: &Path,
    video_stream_index: usize,
    selection: &StreamSelection,
    convert_subs_to_srt: bool,
    repair_audio: bool,
    has_attachments: bool,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<Result<(), String>, AppError> {
    if *cancel_rx.borrow() {
        return Err(AppError::Cancelled);
    }

    let args = build_remux_args(
        input,
        output,
        video_stream_index,
        selection,
        convert_subs_to_srt,
        repair_audio,
        has_attachments,
    );
    let mut cmd = silent_command(ffmpeg_bin);
    cmd.args(&args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd.spawn()?;
    let stderr_pipe = child.stderr.take();
    let stderr_task = tokio::spawn(async move {
        let mut collected = String::new();
        if let Some(mut pipe) = stderr_pipe {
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
            }
        }
        collected
    });

    let status = tokio::select! {
        res = child.wait() => res?,
        _ = wait_for_cancel(cancel_rx) => {
            crate::media::tools::kill_child_process_tree(&mut child).await;
            stderr_task.abort();
            let _ = std::fs::remove_file(output);
            return Err(AppError::Cancelled);
        }
    };

    let stderr = stderr_task.await.unwrap_or_default();
    let non_empty_output = output.exists()
        && std::fs::metadata(output)
            .map(|m| m.len() > 0)
            .unwrap_or(false);

    if status.success() && non_empty_output {
        Ok(Ok(()))
    } else {
        let _ = std::fs::remove_file(output);
        if crate::media::tools::is_os_termination_exit_status(status) {
            return Err(AppError::Cancelled);
        }
        Ok(Err(format!(
            "ffmpeg remux ({status}): {}",
            stderr.trim()
        )))
    }
}

/// Bereinigt Eingabecontainer, entfernt `attached_pic` oder filtert Ton-/Untertitelspuren nach Sprache.
pub async fn remux_input_if_needed(
    ffmpeg_bin: &Path,
    staged_input: &Path,
    lease: &StagingLease,
    probe: &ProbeResult,
    settings: &AppSettings,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<(PathBuf, ProbeResult), AppError> {
    if !needs_input_remux(staged_input, probe, settings) {
        return Ok((staged_input.to_path_buf(), probe.clone()));
    }

    let selection = compute_stream_selection(probe, settings);
    let stem = staged_input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("input");
    let clean_path = lease.staged_clean_input_path(stem);

    let first_attempt = run_remux_once(
        ffmpeg_bin,
        staged_input,
        &clean_path,
        probe.video_stream_index,
        &selection,
        false,
        settings.repair_audio,
        probe.has_attachments,
        cancel_rx,
    )
    .await?;

    if first_attempt.is_ok() {
        lease.remove_staged_input(staged_input);
        return Ok((clean_path, filter_probe_for_selection(probe, &selection)));
    }

    let mut last_err = first_attempt.expect_err("Fehlerzweig geprüft");

    let has_kept_subtitles = match &selection.subtitle_indices {
        None => probe.subtitle_count > 0,
        Some(v) => !v.is_empty(),
    };

    if has_kept_subtitles {
        let second_attempt = run_remux_once(
            ffmpeg_bin,
            staged_input,
            &clean_path,
            probe.video_stream_index,
            &selection,
            true,
            settings.repair_audio,
            probe.has_attachments,
            cancel_rx,
        )
        .await?;

        if second_attempt.is_ok() {
            lease.remove_staged_input(staged_input);
            return Ok((clean_path, filter_probe_for_selection(probe, &selection)));
        }
        last_err = second_attempt.expect_err("Fehlerzweig geprüft");
    }

    let _ = std::fs::remove_file(&clean_path);
    if settings.repair_audio && !probe.audio_streams.is_empty() {
        // Ohne die Reparatur liefe das Encode mit demselben kaputten Ton erneut in den Fehler.
        return Err(AppError::Internal(format!(
            "Ton-Reparatur fehlgeschlagen ({last_err})"
        )));
    }
    if probe.has_attached_pic {
        return Err(AppError::Internal(format!(
            "Container-Bereinigung für eingebettetes Vorschaubild fehlgeschlagen ({last_err})"
        )));
    }

    Ok((staged_input.to_path_buf(), probe.clone()))
}

/// Bereinigt eine Quelldatei in einem einzigen Durchgang direkt nach `clean_<stem>.mkv`
/// (spart im SSD-Fallback das doppelte Schreiben von `src_...` + `clean_...`).
pub async fn remux_direct_from_source(
    ffmpeg_bin: &Path,
    source_path: &Path,
    lease: &StagingLease,
    probe: &ProbeResult,
    settings: &AppSettings,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<Option<(PathBuf, ProbeResult)>, AppError> {
    if !needs_input_remux(source_path, probe, settings) {
        return Ok(None);
    }

    let selection = compute_stream_selection(probe, settings);
    let stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("input");
    let clean_path = lease.staged_clean_input_path(stem);

    let first_attempt = run_remux_once(
        ffmpeg_bin,
        source_path,
        &clean_path,
        probe.video_stream_index,
        &selection,
        false,
        settings.repair_audio,
        probe.has_attachments,
        cancel_rx,
    )
    .await?;

    if first_attempt.is_ok() {
        return Ok(Some((clean_path, filter_probe_for_selection(probe, &selection))));
    }

    let has_kept_subtitles = match &selection.subtitle_indices {
        None => probe.subtitle_count > 0,
        Some(v) => !v.is_empty(),
    };

    if has_kept_subtitles {
        let second_attempt = run_remux_once(
            ffmpeg_bin,
            source_path,
            &clean_path,
            probe.video_stream_index,
            &selection,
            true,
            settings.repair_audio,
            probe.has_attachments,
            cancel_rx,
        )
        .await?;

        if second_attempt.is_ok() {
            return Ok(Some((clean_path, filter_probe_for_selection(probe, &selection))));
        }
    }

    let _ = std::fs::remove_file(&clean_path);
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::ffprobe::{AudioStreamInfo, SubtitleStreamInfo};

    fn probe_fixture(has_attached_pic: bool, video_stream_index: usize) -> ProbeResult {
        ProbeResult {
            path: "sample.mkv".to_string(),
            file_size_bytes: 1024,
            duration_secs: 60.0,
            bitrate: Some(2_000_000),
            width: 1920,
            height: 1080,
            video_stream_index,
            has_attached_pic,
            video_codec: "h264".to_string(),
            pix_fmt: Some("yuv420p".to_string()),
            fps: Some(29.97),
            audio_streams: vec![],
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
    fn normalizes_language_codes_consistently() {
        assert_eq!(normalize_language_code("de"), "deu");
        assert_eq!(normalize_language_code("GER"), "deu");
        assert_eq!(normalize_language_code("Deutsch"), "deu");
        assert_eq!(normalize_language_code("de-DE"), "deu");
        assert_eq!(normalize_language_code("en"), "eng");
        assert_eq!(normalize_language_code("English"), "eng");
        assert_eq!(normalize_language_code("ja"), "jpn");
        assert_eq!(normalize_language_code("keine"), "none");
        assert_eq!(normalize_language_code("  "), "");
    }

    #[test]
    fn detects_when_input_remux_is_needed() {
        let settings = AppSettings::default();
        let normal_probe = probe_fixture(false, 0);
        assert!(!needs_input_remux(
            Path::new("movie.mkv"),
            &normal_probe,
            &settings
        ));
        assert!(!needs_input_remux(
            Path::new("clip.MP4"),
            &normal_probe,
            &settings
        ));

        let cover_probe = probe_fixture(true, 2);
        assert!(needs_input_remux(
            Path::new("movie.mkv"),
            &cover_probe,
            &settings
        ));
        assert!(needs_input_remux(
            Path::new("clip.mp4"),
            &cover_probe,
            &settings
        ));

        assert!(needs_input_remux(
            Path::new("old.wmv"),
            &normal_probe,
            &settings
        ));
        assert!(needs_input_remux(
            Path::new("old.WMV"),
            &normal_probe,
            &settings
        ));
        assert!(needs_input_remux(
            Path::new("old.asf"),
            &normal_probe,
            &settings
        ));
        assert!(needs_input_remux(
            Path::new("old.avi"),
            &normal_probe,
            &settings
        ));
        assert!(needs_input_remux(
            Path::new("old.flv"),
            &normal_probe,
            &settings
        ));
        assert!(needs_input_remux(
            Path::new("old.mpg"),
            &normal_probe,
            &settings
        ));
        assert!(needs_input_remux(
            Path::new("old.mpeg"),
            &normal_probe,
            &settings
        ));
        assert!(needs_input_remux(
            Path::new("old.vob"),
            &normal_probe,
            &settings
        ));

        // Echter Container-Typ aus ffprobe hat Vorrang vor einer irreführenden Dateiendung
        let mut disguised_avi = probe_fixture(false, 0);
        disguised_avi.format_name = Some("avi".to_string());
        assert!(needs_input_remux(
            Path::new("disguised.mkv"),
            &disguised_avi,
            &settings
        ));
    }

    #[test]
    fn computes_stream_selection_with_mute_guard_and_none_subtitles() {
        let mut probe = probe_fixture(false, 0);
        probe.audio_streams = vec![
            AudioStreamInfo {
                index: 1,
                codec: "dts".to_string(),
                channels: Some(6),
                bitrate: Some(1_536_000),
                language: Some("ger".to_string()),
            },
            AudioStreamInfo {
                index: 2,
                codec: "ac3".to_string(),
                channels: Some(6),
                bitrate: Some(640_000),
                language: Some("eng".to_string()),
            },
            AudioStreamInfo {
                index: 3,
                codec: "aac".to_string(),
                channels: Some(2),
                bitrate: Some(192_000),
                language: Some("fra".to_string()),
            },
        ];
        probe.subtitle_count = 2;
        probe.has_bitmap_subtitles = true;
        probe.subtitle_streams = vec![
            SubtitleStreamInfo {
                index: 4,
                codec: "subrip".to_string(),
                language: Some("deu".to_string()),
            },
            SubtitleStreamInfo {
                index: 5,
                codec: "hdmv_pgs_subtitle".to_string(),
                language: Some("eng".to_string()),
            },
        ];

        // 1. Deutsch behalten -> nur Audio #1 und Sub #4, PGS wird dadurch ebenfalls aussortiert
        let mut settings = AppSettings::default();
        settings.keep_audio_languages = vec!["de".to_string()];
        settings.keep_subtitle_languages = vec!["deutsch".to_string()];

        assert!(needs_input_remux(Path::new("movie.mkv"), &probe, &settings));
        let sel = compute_stream_selection(&probe, &settings);
        assert!(sel.drops_any_stream);
        assert_eq!(sel.audio_indices, Some(vec![1]));
        assert_eq!(sel.subtitle_indices, Some(vec![4]));

        let filtered = filter_probe_for_selection(&probe, &sel);
        assert_eq!(filtered.audio_streams.len(), 1);
        assert_eq!(filtered.audio_streams[0].index, 1);
        assert_eq!(filtered.subtitle_count, 1);
        assert!(!filtered.has_bitmap_subtitles);

        // 2. Stumm-Schutz: Wenn gewünschte Audiosprache (jpn) fehlt, bleiben alle Tonspuren erhalten
        settings.keep_audio_languages = vec!["ja".to_string()];
        settings.keep_subtitle_languages = vec!["none".to_string()];
        let sel_mute_guard = compute_stream_selection(&probe, &settings);
        assert_eq!(sel_mute_guard.audio_indices, None);
        assert_eq!(sel_mute_guard.subtitle_indices, Some(vec![]));
        assert!(sel_mute_guard.drops_any_stream);
    }

    #[test]
    fn builds_remux_args_for_copy_subtitle_fallback_and_filtered_streams() {
        let input = Path::new(r"R:\Temp\src_clip.wmv");
        let output = Path::new(r"R:\Temp\clean_src_clip.mkv");
        let keep_all = StreamSelection {
            audio_indices: None,
            subtitle_indices: None,
            drops_any_stream: false,
        };

        let copy_args = build_remux_args(input, output, 2, &keep_all, false, false, false);
        assert!(copy_args.windows(2).any(|w| w == ["-fflags", "+genpts"]));
        assert!(copy_args.windows(2).any(|w| w == ["-map", "0:2"]));
        assert!(copy_args.windows(2).any(|w| w == ["-map", "0:a?"]));
        assert!(copy_args.windows(2).any(|w| w == ["-map", "0:s?"]));
        assert!(copy_args.windows(2).any(|w| w == ["-map_chapters", "0"]));
        assert!(copy_args.contains(&"-dn".to_string()));
        assert!(copy_args.windows(2).any(|w| w == ["-max_muxing_queue_size", "4096"]));
        assert!(copy_args.windows(2).any(|w| w == ["-c", "copy"]));
        assert!(!copy_args.contains(&"srt".to_string()));
        assert_eq!(copy_args.last().unwrap(), r"R:\Temp\clean_src_clip.mkv");

        let srt_args = build_remux_args(input, output, 1, &keep_all, true, false, false);
        assert!(srt_args.windows(2).any(|w| w == ["-map", "0:1"]));
        assert!(srt_args.windows(2).any(|w| w == ["-c:v", "copy"]));
        assert!(srt_args.windows(2).any(|w| w == ["-c:a", "copy"]));
        assert!(srt_args.windows(2).any(|w| w == ["-c:s", "srt"]));
        assert!(!srt_args.windows(2).any(|w| w == ["-c", "copy"]));

        // Gefilterte Streams: nur Audio #1, keine Untertitel
        let filtered_sel = StreamSelection {
            audio_indices: Some(vec![1]),
            subtitle_indices: Some(vec![]),
            drops_any_stream: true,
        };
        let filtered_args = build_remux_args(input, output, 0, &filtered_sel, false, false, false);
        assert!(filtered_args.windows(2).any(|w| w == ["-map", "0:1"]));
        assert!(!filtered_args.contains(&"0:a?".to_string()));
        assert!(!filtered_args.contains(&"0:s?".to_string()));
    }

    #[test]
    fn repair_mode_decodes_audio_tolerantly_to_flac() {
        let input = Path::new(r"R:\Temp\old.avi");
        let output = Path::new(r"R:\Temp\clean_old.mkv");
        let keep_all = StreamSelection {
            audio_indices: None,
            subtitle_indices: None,
            drops_any_stream: false,
        };

        let args = build_remux_args(input, output, 0, &keep_all, false, true, false);
        let err_pos = args.iter().position(|a| a == "-err_detect").expect("-err_detect");
        let input_pos = args.iter().position(|a| a == "-i").expect("-i");
        assert!(err_pos < input_pos, "-err_detect muss vor -i stehen");
        assert!(args.windows(2).any(|w| w == ["-c:v", "copy"]));
        assert!(args.windows(2).any(|w| w == ["-c:a", "flac"]));
        assert!(args.windows(2).any(|w| w == ["-c:s", "copy"]));
        assert!(!args.windows(2).any(|w| w == ["-c", "copy"]));

        let normal = build_remux_args(input, output, 0, &keep_all, false, false, false);
        assert!(!normal.contains(&"-err_detect".to_string()));
        assert!(normal.windows(2).any(|w| w == ["-c", "copy"]));
    }

    #[test]
    fn detects_audio_decode_failures_from_real_logs() {
        let mp3 = "RAM-Pipe-Encode fehlgeschlagen (exit code: 0xbebbb1b7): [mp3float @ 000001fdd9e23d40] Header missing\n\
                   [aist#0:1/mp3 @ 000001fdd9e23f40] [dec:mp3float @ 000001fddc2a15c0] Error submitting packet to decoder: Invalid data found when processing input";
        let ac3 = "ab-av1 encode fehlgeschlagen (exit code: 1)\n\
                   [aist#0:1/ac3 @ 000001811bcafa00] [dec:ac3 @ 0000018106d7ffc0] Error submitting packet to decoder: Invalid data found when processing input";
        let video = "[vist#0:0/h264 @ 00000148b4e99c80] [dec:h264 @ 00000148b4e9f980] Error submitting packet to decoder: Invalid data found when processing input";
        assert!(is_audio_decode_failure(mp3));
        assert!(is_audio_decode_failure(ac3));
        assert!(!is_audio_decode_failure(video));
        assert!(is_video_decode_failure(video));
        assert!(!is_video_decode_failure(mp3));
        assert!(!is_video_decode_failure(ac3));
        assert!(!is_audio_decode_failure("ffprobe fehlgeschlagen: No such file or directory"));

        // Anderer Fehlercode, gleiche Fehlerart: wurde früher nicht erkannt, darum keine Reparatur.
        let eperm = "RAM-Pipe-Encode fehlgeschlagen (exit code: 0xffffffff): 0:01:08.56\n\
                     [aist#0:1/aac @ 000001] [dec:aac @ 000002] Decoding error: Operation not permitted";
        assert!(is_audio_decode_failure(eperm));
        // Kaputter Ton täuscht ein neues Tonformat vor, der Ton-Filter bricht ab.
        let reinit = "[af#0:1 @ 0000028973b56c40] Error reinitializing filters!";
        assert!(is_audio_decode_failure(reinit));
        // Zeitstempel-Fehler im Video ist kein Ton-Fehler.
        let dts = "[vost#0:0/av1_nvenc @ 01] Non-monotonic DTS; previous: 1, current: 0; Error submitting a packet to the muxer: Invalid argument";
        assert!(!is_audio_decode_failure(dts));
    }

    #[test]
    fn repair_mode_drops_audio_frames_with_changed_format() {
        let mut args = Vec::new();
        push_repair_input_args(&mut args, true);
        assert!(args.windows(2).any(|w| w == ["-err_detect", "ignore_err"]));
        assert!(args.windows(2).any(|w| w == ["-drop_changed:a", "1"]));
        let mut none = Vec::new();
        push_repair_input_args(&mut none, false);
        assert!(none.is_empty());
    }
}
