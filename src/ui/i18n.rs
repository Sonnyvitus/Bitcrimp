use chrono::{DateTime, Datelike, Local};

use crate::models::{AppLanguage, HistoryStatus, QueueStatus, SchedulerState, SkipReason};

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
const MIB: f64 = 1024.0 * 1024.0;

pub fn pick<'a>(lang: AppLanguage, de: &'a str, en: &'a str) -> &'a str {
    match lang {
        AppLanguage::De => de,
        AppLanguage::En => en,
    }
}

/// Formatiert eine Fließkommazahl sprachabhängig (Dezimalkomma auf Deutsch, Punkt auf Englisch)
/// mit optionalen Tausender-Trennzeichen.
pub fn format_decimal(value: f64, decimals: usize, lang: AppLanguage) -> String {
    if !value.is_finite() {
        return "—".to_string();
    }
    let negative = value.is_sign_negative() && value != 0.0;
    let abs_val = value.abs();
    let fixed = format!("{abs_val:.decimals$}");
    let (int_part, frac_part) = match fixed.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (fixed.as_str(), None),
    };

    let (thousands_sep, dec_sep) = match lang {
        AppLanguage::De => ('.', ','),
        AppLanguage::En => (',', '.'),
    };

    let mut grouped = String::with_capacity(int_part.len() + int_part.len() / 3);
    for (idx, ch) in int_part.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            grouped.push(thousands_sep);
        }
        grouped.push(ch);
    }
    let grouped_fwd: String = grouped.chars().rev().collect();

    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.push_str(&grouped_fwd);
    if let Some(frac) = frac_part
        && !frac.is_empty()
    {
        out.push(dec_sep);
        out.push_str(frac);
    }
    out
}

pub fn format_gb(bytes: i64, lang: AppLanguage) -> String {
    let gb = bytes as f64 / GIB;
    format!("{} GB", format_decimal(gb, 1, lang))
}

pub fn format_gb_u64(bytes: u64, lang: AppLanguage) -> String {
    let gb = bytes as f64 / GIB;
    format!("{} GB", format_decimal(gb, 1, lang))
}

pub fn format_gb_precise(bytes: i64, lang: AppLanguage) -> String {
    let gb = bytes as f64 / GIB;
    format!("{} GB", format_decimal(gb, 2, lang))
}

/// Größe mit höchstens drei bis vier Ziffern: „1,24 TB“, „410 GB“, „61,8 GB“.
pub fn format_size_short(bytes: i64, lang: AppLanguage) -> String {
    let gb = bytes as f64 / GIB;
    if gb.abs() >= 1000.0 {
        format!("{} TB", format_decimal(gb / 1024.0, 2, lang))
    } else {
        let decimals = usize::from(gb.abs() < 100.0);
        format!("{} GB", format_decimal(gb, decimals, lang))
    }
}

pub fn format_mb(bytes: i64, lang: AppLanguage) -> String {
    let mb = bytes as f64 / MIB;
    format!("{} MB", format_decimal(mb.round(), 0, lang))
}

pub fn format_duration_hms(total_secs: u64) -> String {
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

pub fn format_duration_f64_hms(total_secs: f64) -> String {
    if !total_secs.is_finite() || total_secs <= 0.0 {
        return "00:00:00".to_string();
    }
    format_duration_hms(total_secs.floor() as u64)
}

pub fn format_eta(secs: Option<i64>, lang: AppLanguage) -> String {
    let Some(raw) = secs else {
        return "—".to_string();
    };
    if raw < 0 {
        return "—".to_string();
    }
    let total = raw as u64;
    if total < 60 {
        return format!("{total} s");
    }
    if total < 3600 {
        let m = total / 60;
        let s = total % 60;
        return format!("{m} min {s:02} s");
    }
    let h = total / 3600;
    let m = (total % 3600) / 60;
    match lang {
        AppLanguage::En => format!("{h}h {m:02}m"),
        AppLanguage::De => format!("{h} Std. {m:02} min"),
    }
}

pub fn format_timestamp(iso: &str, lang: AppLanguage) -> String {
    let Ok(parsed) = DateTime::parse_from_rfc3339(iso) else {
        return iso.to_string();
    };
    let local: DateTime<Local> = parsed.with_timezone(&Local);
    match lang {
        AppLanguage::De => local.format("%d.%m.%y, %H:%M").to_string(),
        AppLanguage::En => local.format("%m/%d/%y, %H:%M").to_string(),
    }
}

/// Datum ohne Jahr für Tabellen: „21.12. 18:35“. Bei früheren Jahren steht das Jahr dabei.
pub fn format_date_short(iso: &str, lang: AppLanguage) -> String {
    let Ok(parsed) = DateTime::parse_from_rfc3339(iso) else {
        return iso.to_string();
    };
    let local: DateTime<Local> = parsed.with_timezone(&Local);
    let this_year = local.year() == Local::now().year();
    local
        .format(match (lang, this_year) {
            (AppLanguage::De, true) => "%d.%m. %H:%M",
            (AppLanguage::De, false) => "%d.%m.%Y",
            (AppLanguage::En, true) => "%m/%d %H:%M",
            (AppLanguage::En, false) => "%m/%d/%Y",
        })
        .to_string()
}

/// Kurze Dauer: „45 s“, „12 min“, „1:05 Std.“.
pub fn format_duration_short(secs: f64, lang: AppLanguage) -> String {
    if !secs.is_finite() || secs < 1.0 {
        return "—".to_string();
    }
    if secs < 60.0 {
        return format!("{secs:.0} s");
    }
    let minutes = (secs / 60.0).round() as u64;
    if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{}:{:02} {}", minutes / 60, minutes % 60, pick(lang, "Std.", "h"))
    }
}

pub fn format_resolution(width: Option<i32>, height: Option<i32>) -> String {
    match (width, height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => {
            match crate::media::resolution::label(w, h) {
                Some(name) => format!("{name} ({w}×{h})"),
                None => format!("{w}×{h}"),
            }
        }
        _ => "—".to_string(),
    }
}

pub fn format_step_label(status: QueueStatus, lang: AppLanguage) -> &'static str {
    match (lang, status) {
        (AppLanguage::En, QueueStatus::Pending) => "Queued",
        (AppLanguage::En, QueueStatus::Analyzing) => "Analyzing",
        (AppLanguage::En, QueueStatus::Staging) => "Staging",
        (AppLanguage::En, QueueStatus::Encoding) => "Encoding",
        (AppLanguage::En, QueueStatus::Verifying) => "Verifying",
        (AppLanguage::En, QueueStatus::CopyingBack) => "Saving",
        (AppLanguage::En, QueueStatus::Paused) => "Paused",
        (AppLanguage::En, QueueStatus::Completed) => "Completed",
        (AppLanguage::En, QueueStatus::Skipped) => "Skipped",
        (AppLanguage::En, QueueStatus::Failed) => "Failed",

        (AppLanguage::De, QueueStatus::Pending) => "Wartend",
        (AppLanguage::De, QueueStatus::Analyzing) => "Voranalyse",
        (AppLanguage::De, QueueStatus::Staging) => "Vorladen",
        (AppLanguage::De, QueueStatus::Encoding) => "Kodiere",
        (AppLanguage::De, QueueStatus::Verifying) => "Prüfe",
        (AppLanguage::De, QueueStatus::CopyingBack) => "Speichern",
        (AppLanguage::De, QueueStatus::Paused) => "Pausiert",
        (AppLanguage::De, QueueStatus::Completed) => "Fertig",
        (AppLanguage::De, QueueStatus::Skipped) => "Übersprungen",
        (AppLanguage::De, QueueStatus::Failed) => "Fehler",
    }
}

pub fn format_history_status(status: HistoryStatus, lang: AppLanguage) -> &'static str {
    match (lang, status) {
        (AppLanguage::En, HistoryStatus::Replaced) => "Replaced",
        (AppLanguage::En, HistoryStatus::DryRunSaved) => "Dry-Run",
        (AppLanguage::En, HistoryStatus::Skipped) => "Skipped",
        (AppLanguage::En, HistoryStatus::Failed) => "Failed",

        (AppLanguage::De, HistoryStatus::Replaced) => "Ersetzt",
        (AppLanguage::De, HistoryStatus::DryRunSaved) => "Testmodus",
        (AppLanguage::De, HistoryStatus::Skipped) => "Übersprungen",
        (AppLanguage::De, HistoryStatus::Failed) => "Fehler",
    }
}

pub fn format_skip_reason(reason: SkipReason, lang: AppLanguage) -> &'static str {
    match (lang, reason) {
        (AppLanguage::En, SkipReason::AlreadyTargetCodec) => "Already AV1/HEVC",
        (AppLanguage::En, SkipReason::LowSavings) => "Low Savings",
        (AppLanguage::En, SkipReason::NameCollision) => "Name Collision",
        (AppLanguage::En, SkipReason::DiscStructure) => "VIDEO_TS / BDMV",
        (AppLanguage::En, SkipReason::ManualSkip) => "Manually Skipped",
        (AppLanguage::En, SkipReason::VerificationFailed) => "Verification Failed",
        (AppLanguage::En, SkipReason::DolbyVision) => "Dolby Vision",

        (AppLanguage::De, SkipReason::AlreadyTargetCodec) => "Bereits AV1/HEVC",
        (AppLanguage::De, SkipReason::LowSavings) => "Geringe Ersparnis",
        (AppLanguage::De, SkipReason::NameCollision) => "Namenskollision",
        (AppLanguage::De, SkipReason::DiscStructure) => "VIDEO_TS / BDMV",
        (AppLanguage::De, SkipReason::ManualSkip) => "Manuell übersprungen",
        (AppLanguage::De, SkipReason::VerificationFailed) => "Prüfung fehlgeschlagen",
        (AppLanguage::De, SkipReason::DolbyVision) => "Dolby Vision",
    }
}

pub fn format_scheduler_state(state: SchedulerState, lang: AppLanguage) -> &'static str {
    match (lang, state) {
        (AppLanguage::En, SchedulerState::Idle) => "Idle",
        (AppLanguage::En, SchedulerState::Running) => "Running",
        (AppLanguage::En, SchedulerState::Paused) => "Paused",
        (AppLanguage::En, SchedulerState::StoppingAfterCurrent) => "Stopping after job",
        (AppLanguage::En, SchedulerState::ShuttingDown) => "Shutting down...",

        (AppLanguage::De, SchedulerState::Idle) => "Bereit",
        (AppLanguage::De, SchedulerState::Running) => "Aktiv",
        (AppLanguage::De, SchedulerState::Paused) => "Pausiert",
        (AppLanguage::De, SchedulerState::StoppingAfterCurrent) => "Stoppt nach Job",
        (AppLanguage::De, SchedulerState::ShuttingDown) => "Beendet...",
    }
}

pub fn format_predicted_savings(pct: Option<f64>, lang: AppLanguage) -> String {
    let Some(pct) = pct.filter(|v| v.is_finite()) else {
        return "—".to_string();
    };
    if pct < 0.0 {
        let val = format_decimal(pct.abs(), 1, lang);
        match lang {
            AppLanguage::En => format!("+{val}% larger"),
            AppLanguage::De => format!("+{val} % größer"),
        }
    } else {
        let val = format_decimal(pct, 1, lang);
        match lang {
            AppLanguage::En => format!("{val}% saved"),
            AppLanguage::De => format!("{val} % gespart"),
        }
    }
}

/// Wandelt `ab-av1`-Überspring-Meldungen in einen klaren Hinweistext in der aktiven Sprache um.
pub fn format_status_note(
    raw: Option<&str>,
    predicted_savings_pct: Option<f64>,
    lang: AppLanguage,
) -> Option<String> {
    let raw_str = raw?;
    let normalized = raw_str.trim().to_lowercase();
    let is_unreachable = normalized.contains("höchster getesteter qualität")
        || normalized.contains("highest tested quality");
    if is_unreachable {
        if (lang == AppLanguage::De && normalized.contains("höchster getesteter qualität"))
            || (lang == AppLanguage::En && normalized.contains("highest tested quality"))
        {
            return Some(raw_str.to_string());
        }
        return Some(match lang {
            AppLanguage::De => "Kein Fehler – Video wurde zum Schutz übersprungen: Dein Qualitätsziel wurde selbst bei höchster getesteter Qualität nicht erreicht. Original bleibt unverändert.".to_string(),
            AppLanguage::En => "Not an error – video skipped to protect the original: Your quality target could not be reached even at the highest tested quality. Original remains untouched.".to_string(),
        });
    }

    let is_insufficient = normalized.contains("failed to find a suitable crf")
        || normalized.contains("kein geeigneter crf-wert gefunden")
        || normalized.starts_with("kein fehler – video wurde zum schutz übersprungen")
        || normalized.starts_with("not an error – video skipped to protect the original")
        || normalized.starts_with("kein fehler – original nach kodierung geschützt")
        || normalized.starts_with("not an error – original protected after encoding");

    if !is_insufficient {
        return Some(raw_str.to_string());
    }

    if lang == AppLanguage::De
        && (normalized.starts_with("kein fehler – video wurde zum schutz übersprungen")
            || normalized.starts_with("kein fehler – original nach kodierung geschützt"))
    {
        return Some(raw_str.to_string());
    }
    if lang == AppLanguage::En
        && (normalized.starts_with("not an error – video skipped to protect the original")
            || normalized.starts_with("not an error – original protected after encoding"))
    {
        return Some(raw_str.to_string());
    }

    let valid_pct = predicted_savings_pct.filter(|v| v.is_finite());
    match (lang, valid_pct) {
        (AppLanguage::En, Some(pct)) if pct < 0.0 => Some(format!(
            "Not an error – video skipped to protect the original: To keep your quality target, the new file would be approx. {}% larger than the original. Original remains untouched.",
            format_decimal(pct.abs(), 1, AppLanguage::En)
        )),
        (AppLanguage::En, Some(pct)) => Some(format!(
            "Not an error – video skipped to protect the original: At full target quality, only approx. {}% savings were predicted (below your minimum). Original remains untouched.",
            format_decimal(pct, 1, AppLanguage::En)
        )),
        (AppLanguage::En, None) => Some(
            "Not an error – video skipped to protect the original: Your quality target could not be met with enough space savings (typical for already heavily compressed SD videos). Original remains untouched."
                .to_string(),
        ),
        (AppLanguage::De, Some(pct)) if pct < 0.0 => Some(format!(
            "Kein Fehler – Video wurde zum Schutz übersprungen: Für das gewünschte Qualitätsziel wäre die neue Datei ca. {} % größer als das Original. Original bleibt unverändert.",
            format_decimal(pct.abs(), 1, AppLanguage::De)
        )),
        (AppLanguage::De, Some(pct)) => Some(format!(
            "Kein Fehler – Video wurde zum Schutz übersprungen: Bei voller Zielqualität wären nur ca. {} % Ersparnis möglich gewesen (unter deinem Minimum). Original bleibt unverändert.",
            format_decimal(pct, 1, AppLanguage::De)
        )),
        (AppLanguage::De, None) => Some(
            "Kein Fehler – Video wurde zum Schutz übersprungen: Das Qualitätsziel ließ sich nicht mit genug Platzersparnis erreichen (z. B. bei bereits stark komprimierten SD-Videos). Original bleibt unverändert."
                .to_string(),
        ),
    }
}

/// Liefert eine kompakte 2–4-Wort-Kurzbegründung für übersprungene oder fehlgeschlagene Verlaufseinträge.
pub fn format_history_short_reason(
    status: HistoryStatus,
    error_log: Option<&str>,
    savings_pct: Option<f64>,
    lang: AppLanguage,
) -> Option<String> {
    if matches!(status, HistoryStatus::Replaced | HistoryStatus::DryRunSaved) {
        return None;
    }

    let raw = error_log.unwrap_or("").trim();
    let normalized = raw.to_lowercase();

    if status == HistoryStatus::Skipped {
        if normalized.starts_with("defekte videodatei gelöscht:")
            || normalized.starts_with("corrupt video file deleted:")
        {
            return Some(pick(lang, "Defekt – gelöscht", "Corrupt – deleted").to_string());
        }
        // Codec-Name extrahieren
        for marker in ["codec ist bereits '", "codec is already '"] {
            if let Some(pos) = normalized.find(marker) {
                let start = pos + marker.len();
                if let Some(rest) = raw.get(start..)
                    && let Some(end) = rest.find('\'')
                {
                    let codec = rest[..end].to_uppercase();
                    return Some(match lang {
                        AppLanguage::En => format!("Already {codec}"),
                        AppLanguage::De => format!("Bereits {codec}"),
                    });
                }
            }
        }

        if normalized.contains("kleiner als 1 mb") || normalized.contains("smaller than 1 mb") {
            return Some(pick(lang, "Zu klein (< 1 MB)", "Too small (< 1 MB)").to_string());
        }

        if normalized.contains("manuell") || normalized.contains("manual") {
            return Some(pick(lang, "Manuell", "Manual").to_string());
        }

        if normalized.contains("höchster getesteter qualität")
            || normalized.contains("highest tested quality")
        {
            return Some(
                pick(
                    lang,
                    "Qualitätsziel nicht erreicht",
                    "Quality target unreachable",
                )
                .to_string(),
            );
        }

        let is_post_encode = normalized.contains("nach kodierung geschützt")
            || normalized.contains("protected after encoding");
        let is_larger = savings_pct.is_some_and(|v| v.is_finite() && v < 0.0)
            || normalized.contains("größer")
            || normalized.contains("larger");

        if is_post_encode {
            if is_larger {
                return Some(pick(lang, "Wäre größer", "Would be larger").to_string());
            }
            return Some(
                pick(lang, "Unter Minimum (nach Encode)", "Below min. (post-encode)").to_string(),
            );
        }

        if is_larger {
            return Some(pick(lang, "Wäre größer", "Would be larger").to_string());
        }

        if let Some(pos) = normalized.find("minimum:") {
            let after = raw[pos + "minimum:".len()..].trim_start();
            let num: String = after
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
                .collect();
            if !num.is_empty() {
                return Some(match lang {
                    AppLanguage::En => format!("Below min. (< {num}%)"),
                    AppLanguage::De => format!("Unter Minimum (< {num} %)"),
                });
            }
        }

        if savings_pct.is_some_and(|v| v.is_finite() && v >= 0.0)
            || normalized.contains("suitable crf")
            || normalized.contains("platzersparnis")
        {
            return Some(pick(lang, "Unter Minimum", "Below min. savings").to_string());
        }

        return None;
    }

    if status == HistoryStatus::Failed {
        if normalized.contains("no such file or directory") || normalized.contains("nicht gefunden")
        {
            return Some(
                pick(lang, "Datei/Laufwerk nicht gefunden", "File/drive not found").to_string(),
            );
        }
        if normalized.contains("original geschützt") {
            return Some(pick(lang, "Original geschützt", "Original protected").to_string());
        }
        if normalized.contains("defekte videodatei:")
            || normalized.contains("invalid data found")
            || normalized.contains("moov atom not found")
            || normalized.contains("ebml header parsing failed")
            || normalized.contains("file ended prematurely")
        {
            return Some(pick(lang, "Defekte Videodatei", "Corrupt video file").to_string());
        }
        if normalized.contains("exit code: 1073807364") {
            return Some(
                pick(
                    lang,
                    "Durch Windows-Neustart beendet",
                    "Stopped by Windows restart",
                )
                .to_string(),
            );
        }
        if normalized.contains("non-monotonic dts") {
            return Some(
                pick(lang, "Audio-Zeitstempel-Fehler", "Audio timestamp error").to_string(),
            );
        }
        if normalized.contains("laufzeit-abweichung") {
            return Some(pick(lang, "Laufzeit-Abweichung", "Duration mismatch").to_string());
        }
        if normalized.contains("größenschutz") {
            return Some(pick(lang, "Größenschutz ausgelöst", "Size guard triggered").to_string());
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_decimals_and_gb_by_language() {
        assert_eq!(format_gb_precise(1_073_741_824, AppLanguage::De), "1,00 GB");
        assert_eq!(format_gb_precise(1_073_741_824, AppLanguage::En), "1.00 GB");
        assert_eq!(format_decimal(1234.5, 1, AppLanguage::De), "1.234,5");
        assert_eq!(format_decimal(1234.5, 1, AppLanguage::En), "1,234.5");
    }

    #[test]
    fn formats_eta_and_predicted_savings() {
        assert_eq!(format_eta(None, AppLanguage::De), "—");
        assert_eq!(format_eta(Some(42), AppLanguage::De), "42 s");
        assert_eq!(format_eta(Some(125), AppLanguage::De), "2 min 05 s");
        assert_eq!(format_eta(Some(3720), AppLanguage::De), "1 Std. 02 min");
        assert_eq!(format_eta(Some(3720), AppLanguage::En), "1h 02m");

        assert_eq!(
            format_predicted_savings(Some(-4.8), AppLanguage::De),
            "+4,8 % größer"
        );
        assert_eq!(
            format_predicted_savings(Some(35.2), AppLanguage::En),
            "35.2% saved"
        );
    }

    #[test]
    fn extracts_short_history_reasons() {
        assert_eq!(
            format_history_short_reason(
                HistoryStatus::Skipped,
                Some("Codec ist bereits 'av1'"),
                None,
                AppLanguage::De
            )
            .as_deref(),
            Some("Bereits AV1")
        );
        assert_eq!(
            format_history_short_reason(
                HistoryStatus::Skipped,
                Some("Kein Fehler – Original nach Kodierung geschützt"),
                Some(-2.5),
                AppLanguage::En
            )
            .as_deref(),
            Some("Would be larger")
        );
        assert_eq!(
            format_history_short_reason(
                HistoryStatus::Skipped,
                Some("Kein Fehler – Video wurde zum Schutz übersprungen: Dein Qualitätsziel (VMAF 95,5) wurde selbst bei höchster getesteter Qualität (CQ 18: VMAF 94,3) nicht erreicht."),
                None,
                AppLanguage::En
            )
            .as_deref(),
            Some("Quality target unreachable")
        );
        assert_eq!(
            format_history_short_reason(
                HistoryStatus::Skipped,
                Some("Not an error – video skipped to protect the original: Your quality target (VMAF 95.5) could not be reached even at the highest tested quality (CQ 18: VMAF 94.3)."),
                None,
                AppLanguage::De
            )
            .as_deref(),
            Some("Qualitätsziel nicht erreicht")
        );
        assert_eq!(
            format_history_short_reason(
                HistoryStatus::Failed,
                Some("No such file or directory"),
                None,
                AppLanguage::De
            )
            .as_deref(),
            Some("Datei/Laufwerk nicht gefunden")
        );
        for log in [
            r"Defekte Videodatei: ffprobe fehlgeschlagen für 'x.mp4': moov atom not found",
            r"Interner Fehler: ffprobe fehlgeschlagen für 'x.mkv': EBML header parsing failed",
            r"Interner Fehler: ffprobe fehlgeschlagen für 'x.mkv': File ended prematurely at pos. 575",
        ] {
            assert_eq!(
                format_history_short_reason(HistoryStatus::Failed, Some(log), None, AppLanguage::En)
                    .as_deref(),
                Some("Corrupt video file"),
                "{log}"
            );
        }
        assert_eq!(
            format_history_short_reason(
                HistoryStatus::Skipped,
                Some(r"Defekte Videodatei gelöscht: \\NAS\x.mp4 – moov atom not found"),
                None,
                AppLanguage::De
            )
            .as_deref(),
            Some("Defekt – gelöscht")
        );
    }
}
