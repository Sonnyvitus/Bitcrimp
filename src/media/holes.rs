//! Findet unvollständige Videos (abgebrochene Downloads) vor dem Kodieren.
//!
//! Download-Programme reservieren den Platz vorab. Fehlende Stücke bleiben Nullbytes, während
//! der Dateikopf heil ist: `ffprobe` meldet dann keinen Fehler, und erst der Encode bricht nach
//! Minuten ab. Hier werden darum wenige, gleichmäßig verteilte Stellen gelesen (höchstens 64 × 4 KB,
//! nur bei einem Verdacht mehr).
//!
//! Als Loch zählt nur ein zusammenhängender Nullbereich ab 1 MiB, und es braucht zwei getrennte
//! Treffer. Ein einzelner reservierter Bereich im Container (`free`, `Void`) reicht also nicht.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

const MIB: u64 = 1024 * 1024;
const PROBE_LEN: usize = 4096;
const MIN_HOLE: u64 = MIB;
const MAX_POINTS: u64 = 64;
/// Kleinster Abstand der Stellen, damit zwei Treffer nie denselben Nullbereich von 1 MiB meinen.
const MIN_SPACING: u64 = 4 * MIB;
const MIN_POINTS: u64 = 8;
const MIN_HITS: u64 = 2;

/// Nur komprimierte Formate: Bei unkomprimiertem oder verlustfreiem Bild ist Schwarz oft echt Null.
fn is_compressed_codec(codec: &str) -> bool {
    matches!(
        codec.to_ascii_lowercase().as_str(),
        "h264" | "hevc" | "av1" | "vp8" | "vp9" | "mpeg1video" | "mpeg2video" | "mpeg4"
            | "msmpeg4v1" | "msmpeg4v2" | "msmpeg4v3" | "wmv1" | "wmv2" | "wmv3" | "vc1"
            | "h263" | "flv1" | "vp6" | "vp6f" | "rv30" | "rv40" | "theora"
    )
}

fn read_at(file: &mut File, pos: u64, buf: &mut [u8]) -> io::Result<()> {
    file.seek(SeekFrom::Start(pos))?;
    file.read_exact(buf)
}

/// Liegt `pos` in einem Nullbereich von mindestens `MIN_HOLE`?
fn is_hole_at(file: &mut File, size: u64, pos: u64) -> io::Result<bool> {
    let start = pos.saturating_sub(MIN_HOLE);
    let end = (pos + MIN_HOLE).min(size);
    let mut buf = vec![0_u8; (end - start) as usize];
    read_at(file, start, &mut buf)?;
    let at = (pos - start) as usize;
    let before = buf[..at].iter().rev().take_while(|&&b| b == 0).count();
    let after = buf[at..].iter().take_while(|&&b| b == 0).count();
    Ok((before + after) as u64 >= MIN_HOLE)
}

/// Geschätzter Anteil fehlender Daten in Prozent; `None`, wenn nichts Auffälliges gefunden wurde.
pub fn missing_data_pct(path: &Path, video_codec: &str) -> io::Result<Option<f64>> {
    if !is_compressed_codec(video_codec) {
        return Ok(None);
    }
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let points = (size / MIN_SPACING).min(MAX_POINTS);
    if points < MIN_POINTS {
        return Ok(None);
    }
    let spacing = size / points;
    let mut hits = 0_u64;
    let mut buf = [0_u8; PROBE_LEN];
    for i in 0..points {
        let pos = i * spacing + spacing / 2;
        read_at(&mut file, pos, &mut buf)?;
        if buf.iter().all(|&b| b == 0) && is_hole_at(&mut file, size, pos)? {
            hits += 1;
        }
    }
    Ok((hits >= MIN_HITS).then(|| hits as f64 * 100.0 / points as f64))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 64 MB ohne Nullbytes, danach die angegebenen Bereiche (Start, Länge in MiB) genullt.
    fn file_with_holes(holes: &[(usize, usize)]) -> tempfile::NamedTempFile {
        let mib = MIB as usize;
        let mut data = vec![0xA5_u8; 64 * mib];
        for &(start, len) in holes {
            data[start * mib..(start + len) * mib].fill(0);
        }
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), data).unwrap();
        file
    }

    #[test]
    fn finds_missing_pieces_but_not_single_padding() {
        let intact = file_with_holes(&[]);
        assert_eq!(missing_data_pct(intact.path(), "h264").unwrap(), None);

        // Ein einzelner reservierter Bereich ist kein Beweis.
        let padding = file_with_holes(&[(1, 3)]);
        assert_eq!(missing_data_pct(padding.path(), "h264").unwrap(), None);

        let broken = file_with_holes(&[(17, 4), (40, 16)]);
        let pct = missing_data_pct(broken.path(), "h264").unwrap().expect("Löcher");
        assert!((20.0..45.0).contains(&pct), "{pct}");
        // Unkomprimiertes Schwarz ist echt Null.
        assert_eq!(missing_data_pct(broken.path(), "rawvideo").unwrap(), None);
    }

    #[test]
    fn ignores_short_zero_runs_and_small_files() {
        // Kurze Nullbereiche (64 KB) genau an jeder Prüfstelle.
        let mut data = vec![0xA5_u8; 64 * MIB as usize];
        for i in 0..16_usize {
            let mid = (i * 4 + 2) * MIB as usize;
            data[mid - 32 * 1024..mid + 32 * 1024].fill(0);
        }
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), &data).unwrap();
        assert_eq!(missing_data_pct(file.path(), "hevc").unwrap(), None);

        std::fs::write(file.path(), vec![0_u8; 8 * MIB as usize]).unwrap();
        assert_eq!(missing_data_pct(file.path(), "hevc").unwrap(), None);
    }

    /// `BITCRIMP_TEST_HOLES=<Datei>;<Datei>` zeigt Ergebnis und Dauer für echte Videos.
    #[test]
    #[ignore = "braucht echte Videos in BITCRIMP_TEST_HOLES"]
    fn live_missing_data() {
        for path in std::env::var("BITCRIMP_TEST_HOLES").expect("Dateien").split(';') {
            let t = std::time::Instant::now();
            let res = missing_data_pct(Path::new(path), "h264");
            println!("{res:?} in {:.2?}: {path}", t.elapsed());
        }
    }
}
