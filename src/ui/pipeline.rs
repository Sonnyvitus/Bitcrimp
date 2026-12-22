use iced::widget::{Column, Space, column, container, row, text};
use iced::{Alignment, Color, Element, Length};

use crate::models::{
    AppLanguage, AppSettings, AudioMode, EncoderBackend, QualityMetric, SmartAudioSurround,
};
use crate::ui::i18n::{format_decimal, pick};
use crate::ui::icons::Icon;
use crate::ui::theme::{
    CARD_GAP, PaletteTokens, RADIUS_CONTROL, STRONG_FONT, TEXT_BODY, card_style,
    secondary_button_style,
};
use crate::ui::widgets::{action_button, divider, equal_row, heading, muted, page_header};

#[derive(Debug, Clone)]
pub enum PipelineMsg {
    OpenSettings,
}

/// Erklärt in einfachen Worten, was mit einem Video passiert, mit den Werten aus den Optionen.
pub fn view<'a>(
    settings: &'a AppSettings,
    width: f32,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, PipelineMsg> {
    let percent = |v: f64| match lang {
        AppLanguage::De => format!("{} %", format_decimal(v, 0, lang)),
        AppLanguage::En => format!("{}%", format_decimal(v, 0, lang)),
    };
    let target = match settings.quality_metric {
        QualityMetric::Vmaf => format!("VMAF {}", format_decimal(settings.vmaf_target, 1, lang)),
        QualityMetric::Xpsnr => {
            format!("XPSNR {}", format_decimal(settings.xpsnr_target, 1, lang))
        }
    };
    let min_savings = percent(settings.min_savings_percent);
    let codec = settings.video_codec.display_label();
    let backend = match settings.encoder_backend {
        EncoderBackend::Auto => pick(lang, "schnellste Hardware", "fastest hardware"),
        EncoderBackend::Nvenc => "NVIDIA",
        EncoderBackend::Qsv => "Intel",
        EncoderBackend::Amf => "AMD",
        EncoderBackend::Cpu => pick(lang, "Prozessor", "processor"),
    };
    let audio = match (settings.audio_mode, settings.smart_audio_surround) {
        (AudioMode::Auto, SmartAudioSurround::Copy) => {
            pick(lang, "Surround bleibt", "surround stays")
        }
        (AudioMode::Auto, SmartAudioSurround::Opus) => {
            pick(lang, "Surround als Opus", "surround as Opus")
        }
        (AudioMode::Passthrough, _) => pick(lang, "Ton unverändert", "audio unchanged"),
        (AudioMode::Opus96, _) => pick(lang, "Ton klein in Stereo", "small stereo audio"),
    };
    let skipped = if settings.skip_codecs.is_empty() {
        "AV1, HEVC".to_string()
    } else {
        settings.skip_codecs.join(", ").to_uppercase()
    };

    // Titel, Erklärung, Wert aus den Optionen
    let steps: [(&str, &str, String); 6] = [
        (
            pick(lang, "Ansehen", "Look"),
            pick(
                lang,
                "Bitcrimp liest Codec, Auflösung, Länge und Tonspuren. Videos, die schon sparsam sind, überspringt es sofort.",
                "Bitcrimp reads codec, resolution, length and audio tracks. Videos that are already efficient are skipped right away.",
            ),
            format!("{} {skipped}", pick(lang, "Überspringt", "Skips")),
        ),
        (
            pick(lang, "Stichproben testen", "Test samples"),
            pick(
                lang,
                "Kurze Ausschnitte werden mit verschiedenen Stärken kodiert und mit dem Original verglichen. Das läuft im Arbeitsspeicher.",
                "Short clips are encoded at different strengths and compared with the original. This happens in memory.",
            ),
            format!("{} {target}", pick(lang, "Ziel", "Target")),
        ),
        (
            pick(lang, "Entscheiden", "Decide"),
            pick(
                lang,
                "Bitcrimp nimmt die kleinste Datei, die das Ziel noch erreicht. Lohnt es sich nicht, bleibt das Original.",
                "Bitcrimp takes the smallest file that still reaches the target. If it is not worth it, the original stays.",
            ),
            format!("{} {min_savings}", pick(lang, "Spart mindestens", "Saves at least")),
        ),
        (
            pick(lang, "Kodieren", "Encode"),
            pick(
                lang,
                "Erst jetzt wird das ganze Video verarbeitet. Tonspuren, Untertitel und Kapitel kommen mit.",
                "Only now is the whole video processed. Audio tracks, subtitles and chapters come along.",
            ),
            format!("{codec}, {backend}, {audio}"),
        ),
        (
            pick(lang, "Prüfen", "Check"),
            pick(
                lang,
                "Stimmen Länge, Videoende, Tonspuren und Größe? Wenn etwas nicht passt, wird die neue Datei verworfen.",
                "Do length, end of video, audio tracks and size match? If anything is off, the new file is thrown away.",
            ),
            pick(lang, "Original bleibt bis zum Schluss", "Original stays until the end").to_string(),
        ),
        if settings.dry_run {
            (
                pick(lang, "Ablegen", "Store"),
                pick(
                    lang,
                    "Die neue Datei wird zusätzlich gespeichert. So kannst Du in Ruhe vergleichen.",
                    "The new file is stored in addition, so you can compare at your leisure.",
                ),
                pick(lang, "Testmodus, nichts wird gelöscht", "Dry run, nothing is deleted")
                    .to_string(),
            )
        } else {
            (
                pick(lang, "Ersetzen", "Replace"),
                pick(
                    lang,
                    "Die neue Datei nimmt den Platz des Originals ein. Erst danach wird das Original gelöscht.",
                    "The new file takes the place of the original. Only then is the original deleted.",
                ),
                pick(lang, "Ersetzen ist aktiv", "Replace mode is active").to_string(),
            )
        },
    ];

    let mut page = Column::new().spacing(CARD_GAP).push(page_header(
        pick(lang, "So arbeitet Bitcrimp", "How Bitcrimp works"),
        muted(
            pick(
                lang,
                "Sechs Schritte für jedes Video, mit Deinen Einstellungen.",
                "Six steps for every video, using your settings.",
            ),
            tokens,
        ),
        action_button(Icon::Settings, pick(lang, "Optionen", "Settings"), tokens.text)
            .style(secondary_button_style(tokens))
            .on_press(PipelineMsg::OpenSettings),
        tokens,
    ));

    let columns = if width >= 1000.0 { 3 } else { 2 };
    for (line, chunk) in steps.chunks(columns).enumerate() {
        page = page.push(equal_row(
            0.0,
            chunk
                .iter()
                .enumerate()
                .map(|(i, step)| (step_card(line * columns + i + 1, step, tokens), 1))
                .collect(),
        ));
    }

    let why = container(
        column![
            heading(
                pick(lang, "Warum nicht einfach ein fester Wert?", "Why not just a fixed value?"),
                tokens
            ),
            text(match lang {
                AppLanguage::De => format!(
                    "Jedes Video ist anders. Ein Zeichentrickfilm lässt sich stark verkleinern, ein körniger Actionfilm viel weniger. Mit einem festen Wert wäre das eine Video unnötig groß und das andere matschig. Darum misst Bitcrimp jedes Video einzeln und hält überall dasselbe Ziel ein: {target}."
                ),
                AppLanguage::En => format!(
                    "Every video is different. A cartoon can be shrunk a lot, a grainy action movie much less. With one fixed value, one video would be needlessly large and the other blurry. That is why Bitcrimp measures every video and keeps the same target everywhere: {target}."
                ),
            })
            .size(TEXT_BODY)
            .color(tokens.text_muted),
        ]
        .spacing(8),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(18)
    .style(card_style(tokens));

    let (saves, stays) = (tokens.accent, tokens.status_warn);
    let examples: [(&str, String, Color); 4] = [
        (
            pick(lang, "Älterer Film in H.264, 12 GB", "Older H.264 movie, 12 GB"),
            pick(lang, "wird etwa 4 GB", "becomes about 4 GB").to_string(),
            saves,
        ),
        (
            pick(lang, "Körniger Film in 4K, 25 GB", "Grainy 4K movie, 25 GB"),
            pick(lang, "wird etwa 17 GB", "becomes about 17 GB").to_string(),
            saves,
        ),
        (
            pick(lang, "Schon sparsames Video, 2 GB", "Already efficient video, 2 GB"),
            match lang {
                AppLanguage::De => format!("spart unter {min_savings}, bleibt"),
                AppLanguage::En => format!("saves under {min_savings}, stays"),
            },
            stays,
        ),
        (
            pick(lang, "Alte, kleine AVI-Datei", "Old, small AVI file"),
            pick(lang, "würde größer, bleibt", "would grow, stays").to_string(),
            stays,
        ),
    ];
    let mut list = Column::new()
        .push(heading(pick(lang, "Typische Beispiele", "Typical examples"), tokens))
        .push(Space::new().height(8));
    for (source, result, color) in examples {
        list = list.push(divider(tokens)).push(
            row![
                text(source).size(TEXT_BODY).color(tokens.text).width(Length::Fill),
                text(result).size(TEXT_BODY).color(color),
            ]
            .spacing(12)
            .padding([9, 0]),
        );
    }
    let examples = container(list)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(18)
        .style(card_style(tokens));

    page.push(equal_row(0.0, vec![(why.into(), 1), (examples.into(), 1)]))
        .into()
}

fn step_card<'a>(
    number: usize,
    (title, explanation, value): &(&'a str, &'a str, String),
    tokens: PaletteTokens,
) -> Element<'a, PipelineMsg> {
    let badge = container(
        text(number.to_string())
            .size(TEXT_BODY)
            .font(STRONG_FONT)
            .color(tokens.accent),
    )
    .center_x(28)
    .center_y(28)
    .style(move |_| container::Style {
        background: Some(tokens.accent_soft.into()),
        border: iced::border::rounded(RADIUS_CONTROL),
        ..Default::default()
    });
    container(
        column![
            row![badge, heading(*title, tokens)]
                .spacing(12)
                .align_y(Alignment::Center),
            muted(*explanation, tokens),
            Space::new().height(Length::Fill),
            text(value.clone()).size(TEXT_BODY).color(tokens.accent),
        ]
        .spacing(12),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(18)
    .style(card_style(tokens))
    .into()
}
