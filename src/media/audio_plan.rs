//! Gemeinsame Ton-Regel für den Modus „Automatisch“.
//!
//! Encode (RAM-Weg und ab-av1) und Größen-Vorhersage nutzen dieselbe Entscheidung, damit die
//! Vorhersage „wäre größer“ den Ton genau so rechnet, wie er später kodiert wird.

use crate::media::ffprobe::ProbeResult;
use crate::models::{AppSettings, SmartAudioSurround};

/// Höchste Opus-Bitrate für Stereo (bit/s).
pub const OPUS_STEREO_MAX_BPS: u32 = 112_000;
/// Niedrigste Opus-Bitrate für Stereo (bit/s).
pub const OPUS_STEREO_MIN_BPS: u32 = 48_000;
/// Höchste Opus-Bitrate für Mono (bit/s).
pub const OPUS_MONO_MAX_BPS: u32 = 64_000;
/// Niedrigste Opus-Bitrate für Mono (bit/s).
pub const OPUS_MONO_MIN_BPS: u32 = 32_000;

/// Was mit dem Ton im Modus „Automatisch“ passiert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoAudioPlan {
    /// Ton 1:1 übernehmen.
    Copy,
    /// Nach Opus umwandeln; `channels` = `-ac` (None: Kanäle behalten).
    Opus { bitrate_bps: u32, channels: Option<u8> },
}

impl AutoAudioPlan {
    /// Bitrate als ffmpeg-Wert, z. B. `64k`.
    pub fn bitrate_arg(bitrate_bps: u32) -> String {
        format!("{}k", bitrate_bps / 1000)
    }
}

/// Darf diese Spur ohne Umwandlung übernommen werden? Effiziente Formate (Opus) immer, AAC und
/// MP3 bis zu der Bitrate, die eine Opus-Umwandlung ohnehin hätte: Umwandeln würde dann nur
/// Qualität kosten, aber keinen Platz sparen.
fn is_copy_friendly(codec: &str, channels: Option<i32>, bitrate: Option<i64>) -> bool {
    let codec = codec.trim().to_ascii_lowercase();
    if codec == "opus" {
        return true;
    }
    if codec != "aac" && codec != "mp3" {
        return false;
    }
    let ch = channels.unwrap_or(2);
    let limit: i64 = match ch {
        1 => i64::from(OPUS_MONO_MAX_BPS),
        2 => 128_000,
        _ => return false,
    };
    bitrate.is_some_and(|b| b > 0 && b <= limit)
}

/// Entscheidet für den Modus „Automatisch“, ob der Ton kopiert oder nach Opus umgewandelt wird.
///
/// Opus bekommt nie mehr Bitrate als das Original (z. B. WMA 64k → Opus 64k statt 112k), aber
/// mindestens 48k Stereo bzw. 32k Mono. Ist eine Bitrate unbekannt, gilt der Höchstwert.
pub fn auto_audio_plan(probe: &ProbeResult, settings: &AppSettings) -> AutoAudioPlan {
    let streams = &probe.audio_streams;
    if streams.is_empty() {
        return AutoAudioPlan::Copy;
    }

    // Im Reparatur-Modus liegt der Ton als FLAC vor: nie 1:1 kopieren.
    let all_copy_friendly = streams
        .iter()
        .all(|s| is_copy_friendly(&s.codec, s.channels, s.bitrate));
    if all_copy_friendly && !settings.repair_audio {
        return AutoAudioPlan::Copy;
    }

    let max_channels = streams.iter().filter_map(|s| s.channels).max().unwrap_or(2);
    if max_channels >= 5 {
        return match settings.smart_audio_surround {
            SmartAudioSurround::Copy if !settings.repair_audio => AutoAudioPlan::Copy,
            _ => AutoAudioPlan::Opus {
                bitrate_bps: if max_channels >= 7 { 320_000 } else { 256_000 },
                channels: None,
            },
        };
    }

    let (min, max, channels) = if max_channels == 1 {
        (OPUS_MONO_MIN_BPS, OPUS_MONO_MAX_BPS, 1)
    } else {
        (OPUS_STEREO_MIN_BPS, OPUS_STEREO_MAX_BPS, 2)
    };
    // Höchste bekannte Bitrate aller Spuren; fehlt eine, nicht nach unten begrenzen.
    let source_bps = if streams.iter().all(|s| s.bitrate.is_some_and(|b| b > 0)) {
        streams.iter().filter_map(|s| s.bitrate).max().unwrap_or(i64::from(max))
    } else {
        i64::from(max)
    };
    let source_bps = u32::try_from(source_bps.clamp(0, i64::from(u32::MAX))).unwrap_or(max);
    // auf ganze kbit/s abrunden
    let bitrate_bps = (source_bps.clamp(min, max) / 1000) * 1000;
    AutoAudioPlan::Opus {
        bitrate_bps,
        channels: Some(channels),
    }
}

/// Geschätzte Ton-Bitrate der Ausgabe (bit/s, alle Spuren) für die Größen-Vorhersage.
pub fn auto_audio_output_bps(probe: &ProbeResult, settings: &AppSettings) -> u64 {
    match auto_audio_plan(probe, settings) {
        AutoAudioPlan::Copy => probe
            .audio_streams
            .iter()
            .map(|s| s.bitrate.unwrap_or(192_000).max(32_000) as u64)
            .sum(),
        AutoAudioPlan::Opus { bitrate_bps, .. } => {
            u64::from(bitrate_bps) * probe.audio_streams.len() as u64
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::ffprobe::AudioStreamInfo;

    fn probe(streams: &[(&str, i32, Option<i64>)]) -> ProbeResult {
        ProbeResult {
            path: "test.wmv".to_string(),
            file_size_bytes: 50_000_000,
            duration_secs: 600.0,
            bitrate: Some(700_000),
            width: 320,
            height: 240,
            video_stream_index: 1,
            has_attached_pic: false,
            video_codec: "mpeg4".to_string(),
            pix_fmt: Some("yuv420p".to_string()),
            fps: Some(29.97),
            audio_streams: streams
                .iter()
                .enumerate()
                .map(|(i, (codec, ch, br))| AudioStreamInfo {
                    index: i,
                    codec: (*codec).to_string(),
                    channels: Some(*ch),
                    bitrate: *br,
                    language: None,
                })
                .collect(),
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

    fn opus(bps: u32, ch: u8) -> AutoAudioPlan {
        AutoAudioPlan::Opus { bitrate_bps: bps, channels: Some(ch) }
    }

    #[test]
    fn never_encodes_above_source_bitrate() {
        let s = AppSettings::default();
        // alte WMV: WMA 64k Stereo → Opus 64k statt 112k
        assert_eq!(auto_audio_plan(&probe(&[("wmav2", 2, Some(64_000))]), &s), opus(64_000, 2));
        // sehr niedrige Bitrate → Untergrenze 48k
        assert_eq!(auto_audio_plan(&probe(&[("wmav2", 2, Some(32_000))]), &s), opus(48_000, 2));
        // hohe Bitrate → Obergrenze 112k
        assert_eq!(auto_audio_plan(&probe(&[("ac3", 2, Some(384_000))]), &s), opus(112_000, 2));
        // unbekannte Bitrate → Obergrenze
        assert_eq!(auto_audio_plan(&probe(&[("wmav2", 2, None)]), &s), opus(112_000, 2));
        // Mono: höchstens 64k, mindestens 32k
        assert_eq!(auto_audio_plan(&probe(&[("mp3", 1, Some(128_000))]), &s), opus(64_000, 1));
        assert_eq!(auto_audio_plan(&probe(&[("wmav2", 1, Some(22_000))]), &s), opus(32_000, 1));
        // krumme Bitraten auf ganze kbit/s
        assert_eq!(auto_audio_plan(&probe(&[("wmav2", 2, Some(64_040))]), &s), opus(64_000, 2));
    }

    #[test]
    fn copies_efficient_low_bitrate_audio() {
        let s = AppSettings::default();
        assert_eq!(auto_audio_plan(&probe(&[("mp3", 2, Some(128_000))]), &s), AutoAudioPlan::Copy);
        assert_eq!(auto_audio_plan(&probe(&[("aac", 2, Some(96_000))]), &s), AutoAudioPlan::Copy);
        assert_eq!(auto_audio_plan(&probe(&[("aac", 1, Some(48_000))]), &s), AutoAudioPlan::Copy);
        assert_eq!(auto_audio_plan(&probe(&[("opus", 2, None)]), &s), AutoAudioPlan::Copy);
        // zu hohe Bitrate oder unbekannt → umwandeln
        assert_eq!(auto_audio_plan(&probe(&[("mp3", 2, Some(192_000))]), &s), opus(112_000, 2));
        assert_eq!(auto_audio_plan(&probe(&[("aac", 2, None)]), &s), opus(112_000, 2));
        // WMA wird nie kopiert (in MKV unüblich)
        assert_eq!(auto_audio_plan(&probe(&[("wmav2", 2, Some(48_000))]), &s), opus(48_000, 2));
        // Reparatur-Modus: nie kopieren
        let r = AppSettings {
            repair_audio: true,
            ..AppSettings::default()
        };
        assert_eq!(auto_audio_plan(&probe(&[("mp3", 2, Some(128_000))]), &r), opus(112_000, 2));
    }

    #[test]
    fn surround_and_estimate() {
        let s = AppSettings::default();
        let p = probe(&[("dts", 6, Some(1_500_000))]);
        if s.smart_audio_surround == SmartAudioSurround::Copy {
            assert_eq!(auto_audio_plan(&p, &s), AutoAudioPlan::Copy);
        }
        // Vorhersage nutzt dieselbe Regel
        assert_eq!(auto_audio_output_bps(&probe(&[("wmav2", 2, Some(64_000))]), &s), 64_000);
        assert_eq!(auto_audio_output_bps(&probe(&[("aac", 2, Some(96_000))]), &s), 96_000);
        assert_eq!(auto_audio_output_bps(&probe(&[("mp3", 1, Some(128_000))]), &s), 64_000);
    }
}
