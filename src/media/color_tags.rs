//! Farbangaben für SDR-Encodes.
//!
//! Viele Quellen haben keine Farbangabe. Der Player muss dann raten, welche Umrechnung gilt, und rät
//! bei H.264 und AV1 nicht gleich: Ein AV1-Encode ohne Angabe sah in Tests blasser aus als das
//! Original (19.12.2026). Darum bekommt jedes SDR-Encode eine vollständige Angabe: die der Quelle,
//! fehlende Werte nach Auflösung (HD: BT.709, SD: BT.601), wie Player es bei der Quelle annehmen.
//!
//! Gesetzt wird sie mit dem Filter `setparams`. Ausgabe-Optionen wie `-colorspace` würden ffmpeg
//! die Bilddaten umrechnen lassen (Quelle „unbekannt“ → BT.601-Annahme), `setparams` ändert nur
//! die Angabe.

use crate::media::ffprobe::ProbeResult;

fn sdr_primaries(raw: Option<&str>) -> Option<&'static str> {
    match raw?.trim().to_ascii_lowercase().as_str() {
        "bt709" => Some("bt709"),
        "smpte170m" => Some("smpte170m"),
        "bt470bg" => Some("bt470bg"),
        _ => None,
    }
}

fn sdr_transfer(raw: Option<&str>) -> Option<&'static str> {
    match raw?.trim().to_ascii_lowercase().as_str() {
        "bt709" => Some("bt709"),
        "smpte170m" => Some("smpte170m"),
        _ => None,
    }
}

fn sdr_matrix(raw: Option<&str>) -> Option<&'static str> {
    match raw?.trim().to_ascii_lowercase().as_str() {
        "bt709" => Some("bt709"),
        "smpte170m" => Some("smpte170m"),
        "bt470bg" => Some("bt470bg"),
        _ => None,
    }
}

/// `setparams`-Filter mit vollständiger Farbangabe für ein SDR-Encode, `None` bei HDR
/// (dort gelten die HDR-Angaben der Quelle).
pub fn sdr_color_filter(probe: &ProbeResult) -> Option<String> {
    if probe.is_hdr {
        return None;
    }
    let hd = probe.width >= 1280 || probe.height >= 720;
    let pal = !hd && matches!(probe.height, 576 | 288);
    let (dp, dt, dm) = if hd {
        ("bt709", "bt709", "bt709")
    } else if pal {
        ("bt470bg", "smpte170m", "bt470bg")
    } else {
        ("smpte170m", "smpte170m", "smpte170m")
    };
    let p = sdr_primaries(probe.color_primaries.as_deref()).unwrap_or(dp);
    let t = sdr_transfer(probe.color_transfer.as_deref()).unwrap_or(dt);
    let m = sdr_matrix(probe.color_space.as_deref()).unwrap_or(dm);
    Some(format!("setparams=color_primaries={p}:color_trc={t}:colorspace={m}"))
}

/// Videofilter-Kette aus Deinterlacer (falls nötig) und Farbangabe.
pub fn video_filter_chain(interlaced: bool, probe: Option<&ProbeResult>) -> Option<String> {
    let mut parts = Vec::new();
    if interlaced {
        parts.push("bwdif=mode=0:parity=-1:deint=1".to_string());
    }
    if let Some(f) = probe.and_then(sdr_color_filter) {
        parts.push(f);
    }
    (!parts.is_empty()).then(|| parts.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(w: i32, h: i32, prim: Option<&str>, space: Option<&str>, hdr: bool) -> ProbeResult {
        ProbeResult {
            path: String::new(),
            file_size_bytes: 0,
            duration_secs: 60.0,
            bitrate: None,
            width: w,
            height: h,
            video_stream_index: 0,
            has_attached_pic: false,
            video_codec: "h264".to_string(),
            pix_fmt: Some("yuv420p".to_string()),
            fps: Some(30.0),
            audio_streams: Vec::new(),
            subtitle_count: 0,
            subtitle_streams: Vec::new(),
            has_bitmap_subtitles: false,
            is_hdr: hdr,
            color_primaries: prim.map(str::to_string),
            color_transfer: None,
            color_space: space.map(str::to_string),
            format_name: None,
            trim_to_secs: None,
            has_attachments: false,
            dolby_vision_profile: None,
        }
    }

    #[test]
    fn untagged_sources_get_the_standard_for_their_resolution() {
        let hd = sdr_color_filter(&probe(1920, 1080, None, None, false)).unwrap();
        assert_eq!(hd, "setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709");
        let sd = sdr_color_filter(&probe(640, 480, None, None, false)).unwrap();
        assert_eq!(sd, "setparams=color_primaries=smpte170m:color_trc=smpte170m:colorspace=smpte170m");
        let pal = sdr_color_filter(&probe(720, 576, None, None, false)).unwrap();
        assert!(pal.contains("color_primaries=bt470bg") && pal.contains("colorspace=bt470bg"));
    }

    #[test]
    fn keeps_source_tags_and_skips_hdr() {
        let tagged = sdr_color_filter(&probe(1920, 1080, Some("smpte170m"), Some("smpte170m"), false)).unwrap();
        assert!(tagged.contains("color_primaries=smpte170m") && tagged.contains("colorspace=smpte170m"));
        assert!(tagged.contains("color_trc=bt709"));
        assert!(sdr_color_filter(&probe(3840, 2160, Some("bt2020"), Some("bt2020nc"), true)).is_none());
    }

    #[test]
    fn chains_deinterlace_and_color() {
        let p = probe(720, 480, None, None, false);
        let chain = video_filter_chain(true, Some(&p)).unwrap();
        assert!(chain.starts_with("bwdif=mode=0:parity=-1:deint=1,setparams="));
        assert_eq!(video_filter_chain(true, None).unwrap(), "bwdif=mode=0:parity=-1:deint=1");
        assert!(video_filter_chain(false, None).is_none());
    }
}
