use iced::widget::{Column, Row, Space, button, column, container, row, text};
use iced::{Alignment, Element, Length};

use crate::models::{
    AppLanguage, AppSettings, AudioMode, EncoderBackend, EncoderProfile, OutputFormat,
    QualityMetric, SmartAudioSurround, VideoCodec,
};
use crate::ui::charts::pipeline_flow_chart;
use crate::ui::i18n::{format_decimal, pick};
use crate::ui::icons::{Icon, render_icon};
use crate::ui::theme::{
    MONO_FONT, PaletteTokens, Tone, banner_style, card_style,
    secondary_button_style, subtle_card_style,
};
use crate::ui::widgets::badge;

#[derive(Debug, Clone)]
pub enum PipelineMsg {
    OpenSettings,
}

pub fn view<'a>(
    settings: &'a AppSettings,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, PipelineMsg> {
    let metric_label = match settings.quality_metric {
        QualityMetric::Vmaf => "VMAF",
        QualityMetric::Xpsnr => "XPSNR",
    };
    let metric_target = match settings.quality_metric {
        QualityMetric::Vmaf => format_decimal(settings.vmaf_target, 1, lang),
        QualityMetric::Xpsnr => format_decimal(settings.xpsnr_target, 1, lang),
    };
    let max_encoded_pct = (100.0 - settings.min_savings_percent).max(10.0);
    let min_save_str = format_decimal(settings.min_savings_percent, 0, lang);

    let codec_label = settings.video_codec.display_label();
    let backend_label = match settings.encoder_backend {
        EncoderBackend::Auto => pick(lang, "Automatisch (GPU/CPU)", "Automatic (GPU/CPU)"),
        EncoderBackend::Nvenc => "NVIDIA NVENC",
        EncoderBackend::Qsv => "Intel QSV",
        EncoderBackend::Amf => "AMD AMF",
        EncoderBackend::Cpu => "CPU (Software)",
    };
    let bit_label = if settings.video_codec.supports_10bit() {
        "10-Bit"
    } else {
        "8-Bit"
    };
    let profile_label = match settings.encoder_profile {
        EncoderProfile::Uhq => "UHQ",
        EncoderProfile::Hq => "HQ",
    };
    let container_label = match settings.output_format {
        OutputFormat::Mkv => "MKV",
        OutputFormat::Mp4 => "MP4",
    };
    let audio_label = match settings.audio_mode {
        AudioMode::Auto => {
            if settings.smart_audio_surround == SmartAudioSurround::Copy {
                pick(lang, "Smart (5.1 Kopie)", "Smart (5.1 Copy)")
            } else {
                pick(lang, "Smart (Opus)", "Smart (Opus)")
            }
        }
        AudioMode::Opus96 => "Opus 96k",
        AudioMode::Passthrough => "Passthrough",
    };

    let lang_filter_label = {
        let mut parts = Vec::new();
        if !settings.keep_audio_languages.is_empty() {
            parts.push(format!(
                "Audio: {}",
                settings.keep_audio_languages.join(",")
            ));
        }
        if !settings.keep_subtitle_languages.is_empty() {
            parts.push(format!(
                "Subs: {}",
                settings.keep_subtitle_languages.join(",")
            ));
        }
        if parts.is_empty() {
            String::new()
        } else {
            format!(" · {}", parts.join(" · "))
        }
    };

    let hdr_label = if settings.preserve_hdr_metadata {
        pick(lang, "HDR-Erhalt aktiv", "HDR preservation on")
    } else {
        pick(lang, "HDR-Erhalt aus", "HDR preservation off")
    };

    let skip_str = if settings.skip_codecs.is_empty() {
        "av1, hevc".to_string()
    } else {
        settings.skip_codecs.join(", ")
    };

    let header = container(
        row![
            column![
                text(pick(
                    lang,
                    "Ablauf & Logik – So arbeitet Bitcrimp",
                    "Workflow & Logic – How Bitcrimp Works"
                ))
                .size(16)
                .color(tokens.text),
                text(pick(
                    lang,
                    "Vereinfachte Übersicht, wie aus jedem Video die beste Qualität bei hoher Platzersparnis ermittelt wird – live mit deinen Einstellungen.",
                    "Simplified overview of how Bitcrimp finds maximum quality with high space savings for each video – live with your settings."
                ))
                .size(12)
                .color(tokens.text_muted),
            ]
            .spacing(2)
            .width(Length::Fill),
            button(
                row![
                    render_icon(Icon::Settings, 13.0, tokens.text),
                    text(pick(lang, "Einstellungen anpassen", "Adjust Settings")).size(12),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(secondary_button_style(tokens))
            .on_press(PipelineMsg::OpenSettings),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([12, 16])
    .style(card_style(tokens));

    // Visuelles Flussdiagramm
    let flow_card = container(
        column![
            text(pick(lang, "PIPELINE-ÜBERSICHT", "PIPELINE OVERVIEW"))
                .size(11)
                .color(tokens.text_muted),
            pipeline_flow_chart(settings, lang, tokens),
        ]
        .spacing(6),
    )
    .width(Length::Fill)
    .padding([12, 14])
    .style(card_style(tokens));

    // Kernprinzip
    let core_card = container(
        row![
            render_icon(Icon::ShieldCheck, 16.0, tokens.accent),
            column![
                text(pick(
                    lang,
                    "DAS KERNPRINZIP: QUALITÄTSZIEL STATT BLINDEM CQ-WERT",
                    "CORE PRINCIPLE: QUALITY TARGET INSTEAD OF BLIND CQ GUESSING"
                ))
                .size(11)
                .color(tokens.text_muted),
                text(pick(
                    lang,
                    "Jeder Film verhält sich anders: Ein sauberer Animationsfilm lässt sich extrem stark komprimieren, ein körniger Actionfilm braucht dagegen mehr Datenrate. Ein fester CQ-Wert wäre deshalb beim einen Video unnötig groß und beim nächsten sichtbar matschig.",
                    "Every video behaves differently: a clean animated film compresses heavily, while grainy live action needs more bitrate. A fixed CQ would waste space on one file and blur details on the next."
                ))
                .size(12)
                .color(tokens.text),
                text(match lang {
                    AppLanguage::De => format!(
                        "Darum testet ab-av1 vor dem eigentlichen Encode in ~20–40 Sekunden verteilte Stichproben des Videos und sucht genau den höchsten (sparsamsten) CQ-Wert, der dein Qualitätsziel {metric_label} ≥ {metric_target} noch hält. Würde die fertige Datei größer als {max_encoded_pct:.0} % des Originals werden (also weniger als {min_save_str} % sparen), bricht Bitcrimp sofort nach den Stichproben ab und setzt die Datei auf die Merkliste – ohne eine Stunde Rechenzeit zu verschwenden."
                    ),
                    AppLanguage::En => format!(
                        "That is why ab-av1 tests short clips across the video in ~20–40 seconds and finds the highest (smallest) CQ value that still maintains your quality target {metric_label} ≥ {metric_target}. If the predicted output exceeds {max_encoded_pct:.0}% of the original (saving less than {min_save_str}%), Bitcrimp aborts right after sampling and skips the file – without wasting an hour encoding."
                    ),
                })
                .size(12)
                .color(tokens.text),
            ]
            .spacing(6),
        ]
        .spacing(10),
    )
    .width(Length::Fill)
    .padding(14)
    .style(card_style(tokens));

    // 6-Schritte-Grid (2 Zeilen à 3 Karten)
    let steps = [
        (
            1,
            pick(lang, "Schnell-Einreihen & Just-in-Time-Scan", "Fast Enqueue & Just-in-Time Scan"),
            pick(
                lang,
                "Beim Ordner-Hinzufügen werden alle Videos sofort ohne Wartezeit eingereiht. Erst direkt vor dem Start prüft ffprobe Codec, Auflösung, Dauer, HDR-Farbraum und Tonspuren.",
                "When adding folders, all videos are queued immediately without waiting. Only right before encoding does ffprobe check codec, resolution, duration, HDR color space, and audio tracks."
            ),
            format!(
                "{}: {skip_str}",
                pick(lang, "Überspringt sofort", "Skips immediately")
            ),
        ),
        (
            2,
            pick(lang, "Halbbild-Prüfung (idet)", "Interlace Detection (idet)"),
            pick(
                lang,
                "Erkennt TV-Halbbilder automatisch über ~400 Frames. Bei < 4K wird bei Bedarf sauber mit bwdif deinterlaced; bei 4K bleibt es aus Tempo-Gründen deaktiviert.",
                "Detects interlaced TV material across ~400 frames. Below 4K, bwdif deinterlacing is applied automatically; 4K stays progressive for speed."
            ),
            pick(lang, "bwdif automatisch < 4K", "bwdif automatic < 4K").to_string(),
        ),
        (
            3,
            pick(lang, "Laufwerksschutz & Vorladen", "Storage Guard & Staging"),
            if settings.ramdisk_path.trim().is_empty() {
                pick(
                    lang,
                    "Netzlaufwerke/Festplatten werden durch eine sequenzielle I/O-Sperre geschont. Jobs landen im SSD-Arbeitsordner (Windows nutzt freien RAM automatisch als Cache); der Scheduler schützt zudem freien VRAM und System-RAM.",
                    "Network shares and drives are protected by a sequential I/O lock. Jobs stage in the SSD working folder (Windows uses free RAM as cache automatically); the scheduler also guards free VRAM and system RAM."
                )
            } else {
                pick(
                    lang,
                    "Netzlaufwerke/Festplatten werden durch eine sequenzielle I/O-Sperre geschont. Dateien werden atomar auf die optionale RAM-Disk (oder bei Platzmangel auf die SSD) vorgeladen; der Scheduler schützt zudem VRAM und System-RAM.",
                    "Network shares and drives are protected by a sequential I/O lock. Files stage atomically onto the optional RAM disk (or SSD if space is tight); the scheduler also guards VRAM and system RAM."
                )
            },
            if settings.ramdisk_path.trim().is_empty() {
                format!(
                    "{} ({})",
                    settings.ssd_fallback_path,
                    pick(lang, "Windows-RAM-Cache aktiv", "Windows RAM cache active")
                )
            } else {
                format!(
                    "{} ({} MB Res.) → {}",
                    settings.ramdisk_path, settings.ramdisk_reserve_mb, settings.ssd_fallback_path
                )
            },
        ),
        (
            4,
            pick(lang, "Stichproben-Suche (ab-av1)", "Sample Search (ab-av1)"),
            pick(
                lang,
                "Ermittelt mit wenigen kurzen Stichproben per binärer Suche den sparsamsten CQ/CRF-Wert für dein Qualitätsziel – inklusive Vorab-Schutz vor zu geringer Platzersparnis.",
                "Uses fast binary sample search to find the leanest CQ/CRF value meeting your quality target – aborting early if space savings are too small."
            ),
            format!(
                "{metric_label} ≥ {metric_target} · ≥ {min_save_str}% {}",
                pick(lang, "Ersparnis", "savings")
            ),
        ),
        (
            5,
            pick(lang, "Transcode & Smart Audio", "Transcode & Smart Audio"),
            pick(
                lang,
                "Erst wenn die Stichprobe genug Ersparnis verspricht, kodiert der gewählte Hardware- oder CPU-Encoder das Video – inklusive Smart Audio und optionalem HDR-Farbraum-Erhalt.",
                "Only after sample search confirms sufficient savings does the selected GPU or CPU encoder transcode the video – including Smart Audio and optional HDR color preservation."
            ),
            format!("{codec_label} · {backend_label} · {profile_label} · {audio_label}{lang_filter_label}"),
        ),
        (
            6,
            pick(lang, "Verifizierung & Auslieferung", "Verification & Delivery"),
            pick(
                lang,
                "Prüft fertigen Stream, Laufzeit (max. 3 % / 5 s Toleranz) und echte Dateigröße. Erst nach bestandenem Check wird die Datei ins Zielverzeichnis gespeichert.",
                "Checks the finished stream, duration (max 3% / 5s tolerance), and final file size. Only after passing all checks is the file saved to the destination folder."
            ),
            if settings.dry_run {
                match lang {
                    AppLanguage::De => format!(
                        "Testmodus aktiv: .{}.{} (Original bleibt unberührt)",
                        settings.video_codec.as_str(),
                        settings.output_format.as_str()
                    ),
                    AppLanguage::En => format!(
                        "Dry-Run active: .{}.{} (original stays untouched)",
                        settings.video_codec.as_str(),
                        settings.output_format.as_str()
                    ),
                }
            } else {
                match lang {
                    AppLanguage::De => format!(
                        "Ersetzen aktiv: *_tmp.{} + Byte-Vergleich -> Original ersetzen",
                        settings.output_format.as_str()
                    ),
                    AppLanguage::En => format!(
                        "Replace active: *_tmp.{} + byte verification -> replace original",
                        settings.output_format.as_str()
                    ),
                }
            },
        ),
    ];

    let step_card = |(nr, title, summary, active_cfg): (i32, &str, &str, String)| {
        container(
            column![
                row![
                    badge(nr.to_string(), Tone::Accent, tokens),
                    text(title.to_string()).size(12).color(tokens.text),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(summary.to_string())
                    .size(12)
                    .color(tokens.text_muted),
                Space::new().height(Length::Fill),
                container(text(active_cfg).size(11).font(MONO_FONT).color(tokens.text))
                    .width(Length::Fill)
                    .padding([6, 8])
                    .style(subtle_card_style(tokens)),
            ]
            .spacing(8)
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fixed(185.0))
        .padding(12)
        .style(card_style(tokens))
    };

    let grid_row1 = row![step_card(steps[0].clone()), step_card(steps[1].clone()), step_card(steps[2].clone())]
        .spacing(12)
        .width(Length::Fill);
    let grid_row2 = row![step_card(steps[3].clone()), step_card(steps[4].clone()), step_card(steps[5].clone())]
        .spacing(12)
        .width(Length::Fill);

    // 4 Praxisbeispiele
    let examples = [
        (
            pick(lang, "Älterer H.264-Film (1080p, 12 GB)", "Older H.264 Movie (1080p, 12 GB)"),
            match lang {
                AppLanguage::De => format!("CQ 31 erreicht {metric_label} {metric_target}, geschätzte Größe ~35 % (−65 % Platz)."),
                AppLanguage::En => format!("CQ 31 reaches {metric_label} {metric_target}, estimated size ~35% (-65% space)."),
            },
            pick(
                lang,
                "Wird mit CQ 31 kodiert → ca. 4,2 GB bei gleicher Optik.",
                "Encoded at CQ 31 → approx. 4.2 GB with identical visual quality."
            ).to_string(),
            tokens.status_ok,
        ),
        (
            pick(lang, "Sehr körniger 4K-HDR-Film (25 GB)", "Grainy 4K HDR Movie (25 GB)"),
            match lang {
                AppLanguage::De => format!("Braucht CQ 24 für {metric_label} {metric_target}, spart ~32 %. aq-strength={} & HDR halten Korn und Farben sauber.", settings.aq_strength),
                AppLanguage::En => format!("Needs CQ 24 for {metric_label} {metric_target}, saves ~32%. aq-strength={} & HDR preserve grain and colors.", settings.aq_strength),
            },
            match lang {
                AppLanguage::De => format!("Wird mit CQ 24 kodiert; max. {} 4K-Worker parallel (VRAM-Schutz).", settings.max_workers_4k),
                AppLanguage::En => format!("Encoded at CQ 24; max {} 4K workers in parallel (VRAM guard).", settings.max_workers_4k),
            },
            tokens.status_ok,
        ),
        (
            pick(lang, "Bereits sparsam kodiertes Video (2 GB)", "Already Efficiently Encoded Video (2 GB)"),
            match lang {
                AppLanguage::De => format!("Für {metric_label} {metric_target} wäre nur ~6 % Ersparnis möglich (unter Minimum von {min_save_str} %)."),
                AppLanguage::En => format!("For {metric_label} {metric_target}, only ~6% savings possible (below your {min_save_str}% minimum)."),
            },
            pick(
                lang,
                "Kein Fehler – sofort übersprungen & auf Merkliste gesetzt (Original bleibt).",
                "Not an error – skipped immediately & added to Skip List (original untouched)."
            ).to_string(),
            tokens.status_warn,
        ),
        (
            pick(lang, "Stark komprimierte alte SD-.avi-Datei (450 MB)", "Heavily Compressed Old SD .avi (450 MB)"),
            match lang {
                AppLanguage::De => format!("Für {metric_label} {metric_target} müsste der Encoder mehr Bitrate vergeben als das Original hat (z. B. +15 % größer)."),
                AppLanguage::En => format!("To hit {metric_label} {metric_target}, the encoder would need more bitrate than the original (e.g. +15% larger)."),
            },
            pick(
                lang,
                "Sofort nach Stichprobe abgebrochen – das Original bleibt unverändert.",
                "Aborted right after sampling – original remains untouched."
            ).to_string(),
            tokens.status_warn,
        ),
    ];

    let mut ex_col = Column::new().spacing(0);
    ex_col = ex_col.push(
        container(
            row![
                text(pick(lang, "Ausgangsvideo", "Source Video"))
                    .size(12)
                    .color(tokens.text_muted)
                    .width(Length::FillPortion(2)),
                text(pick(lang, "Was Stichproben ermitteln", "What Sample Analysis Finds"))
                    .size(12)
                    .color(tokens.text_muted)
                    .width(Length::FillPortion(3)),
                text(pick(lang, "Ergebnis", "Outcome"))
                    .size(12)
                    .color(tokens.text_muted)
                    .width(Length::FillPortion(3)),
            ]
            .spacing(12),
        )
        .padding([8, 12])
        .style(subtle_card_style(tokens)),
    );

    for (src, probe, out, out_color) in examples {
        ex_col = ex_col.push(
            container(
                row![
                    text(src).size(12).color(tokens.text).width(Length::FillPortion(2)),
                    text(probe)
                        .size(12)
                        .color(tokens.text_muted)
                        .width(Length::FillPortion(3)),
                    text(out)
                        .size(12)
                        .color(out_color)
                        .width(Length::FillPortion(3)),
                ]
                .spacing(12),
            )
            .padding([9, 12]),
        );
    }

    let examples_card = container(
        column![
            text(pick(
                lang,
                "WIE DIE LOGIK IM ALLTAG ENTSCHEIDET (4 BEISPIELE)",
                "HOW THE LOGIC DECIDES IN EVERYDAY USE (4 EXAMPLES)"
            ))
            .size(11)
            .color(tokens.text_muted),
            ex_col,
            container(
                row![
                    render_icon(Icon::Info, 14.0, tokens.accent),
                    text(pick(
                        lang,
                        "Gut zu wissen: Am meisten Platz sparst du bei H.264/MPEG-2/VC-1-Dateien (oft 40–70 %). Alte, stark komprimierte SD-.avi-Videos (z. B. 640×480) bieten dagegen kaum Sparpotenzial und werden automatisch übersprungen.",
                        "Good to know: Largest savings come from H.264/MPEG-2/VC-1 files (often 40–70%). Old, heavily compressed SD .avi clips (e.g. 640×480) have little room to shrink and are safely skipped automatically."
                    ))
                    .size(12)
                    .color(tokens.text),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 12])
            .style(banner_style(tokens, Tone::Accent)),
        ]
        .spacing(10),
    )
    .width(Length::Fill)
    .padding(14)
    .style(card_style(tokens));

    // Aktive Kurz-Zusammenfassung (vollständig dynamisch!)
    let rule_item = |label: &str, value: String| {
        container(
            column![
                text(label.to_string()).size(11).color(tokens.text_muted),
                text(value).size(12).font(MONO_FONT).color(tokens.text),
            ]
            .spacing(3),
        )
        .width(Length::Fill)
        .padding([8, 10])
        .style(subtle_card_style(tokens))
    };

    let codec_bit_desc = match settings.video_codec {
        VideoCodec::Av1 | VideoCodec::Hevc => format!("{codec_label} ({bit_label})"),
        VideoCodec::H264 => format!("{codec_label} (8-Bit)"),
    };

    let summary_card = container(
        column![
            text(pick(
                lang,
                "AKTIVE KONFIGURATION AUF EINEN BLICK",
                "ACTIVE CONFIGURATION AT A GLANCE"
            ))
            .size(11)
            .color(tokens.text_muted),
            Row::new()
                .spacing(10)
                .push(rule_item(
                    pick(lang, "Video-Encoder", "Video Encoder"),
                    format!("{codec_bit_desc} · {backend_label} · {profile_label}"),
                ))
                .push(rule_item(
                    pick(lang, "Farbraum & Feinstruktur", "Color & Detail"),
                    format!("{hdr_label} · aq-strength={}", settings.aq_strength),
                ))
                .push(rule_item(
                    pick(lang, "Qualitätsziel & Grenze", "Quality Target & Floor"),
                    format!("{metric_label} ≥ {metric_target} · min. {min_save_str}%"),
                )),
            Row::new()
                .spacing(10)
                .push(rule_item(
                    pick(lang, "Worker-Limits (VRAM)", "Worker Limits (VRAM)"),
                    format!(
                        "max {} (4K) / {} (HD)",
                        settings.max_workers_4k, settings.max_workers_hd
                    ),
                ))
                .push(rule_item(
                    pick(lang, "Ton & Container", "Audio & Container"),
                    format!("{audio_label} → {container_label}{lang_filter_label}"),
                ))
                .push(rule_item(
                    pick(lang, "Sicherheitsmodus", "Safety Mode"),
                    if settings.dry_run {
                        pick(lang, "Testmodus (Originale bleiben)", "Dry-Run (originals untouched)")
                            .to_string()
                    } else {
                        pick(lang, "Ersetzen mit Byte-Check", "Replace with byte check")
                            .to_string()
                    },
                )),
        ]
        .spacing(10),
    )
    .width(Length::Fill)
    .padding(14)
    .style(card_style(tokens));

    column![header, flow_card, core_card, grid_row1, grid_row2, examples_card, summary_card]
        .spacing(14)
        .width(Length::Fill)
        .into()
}
