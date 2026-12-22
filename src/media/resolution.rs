//! Einstufung der Auflösung nach langer und kurzer Seite.
//!
//! Hochkant-Videos (1080x1920) sind genauso „1080p“ wie querformatige. Wer nur Breite und Höhe
//! einzeln prüft, hält sie wegen der Höhe von 1920 für 4K.

fn at_least(width: i32, height: i32, long: i32, short: i32) -> bool {
    width.max(height) >= long || width.min(height) >= short
}

/// Echtes 4K (3840x2160 und breiter).
pub fn is_uhd(width: i32, height: i32) -> bool {
    at_least(width, height, 3840, 2160)
}

/// Ab hier misst VMAF mit dem 4K-Modell.
pub fn uses_4k_vmaf_model(width: i32, height: i32) -> bool {
    at_least(width, height, 3000, 1600)
}

/// Ab hier werden bei der VMAF-Messung Bilder ausgelassen (nur schnelle Suchstufen).
pub fn is_hd_for_vmaf(width: i32, height: i32) -> bool {
    at_least(width, height, 1600, 900)
}

/// Name der Auflösungsklasse für die Anzeige, `None` unter 720p.
pub fn label(width: i32, height: i32) -> Option<&'static str> {
    if is_uhd(width, height) {
        Some("4K")
    } else if at_least(width, height, 1920, 1080) {
        Some("1080p")
    } else if at_least(width, height, 1280, 720) {
        Some("720p")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portrait_videos_rank_like_landscape_ones() {
        for (w, h, uhd, vmaf_4k, hd, name) in [
            (3840, 2160, true, true, true, Some("4K")),
            (4096, 1716, true, true, true, Some("4K")),
            (3840, 1600, true, true, true, Some("4K")),
            (2560, 1440, false, false, true, Some("1080p")),
            (1920, 1080, false, false, true, Some("1080p")),
            (2340, 1080, false, false, true, Some("1080p")),
            (1280, 720, false, false, false, Some("720p")),
            (854, 480, false, false, false, None),
        ] {
            for (w, h) in [(w, h), (h, w)] {
                assert_eq!(is_uhd(w, h), uhd, "{w}x{h}");
                assert_eq!(uses_4k_vmaf_model(w, h), vmaf_4k, "{w}x{h}");
                assert_eq!(is_hd_for_vmaf(w, h), hd, "{w}x{h}");
                assert_eq!(label(w, h), name, "{w}x{h}");
            }
        }
    }
}
