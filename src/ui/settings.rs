use iced::widget::{
    Column, Row, Space, button, column, container, pick_list, row, text, text_input, toggler,
};
use iced::{Alignment, Color, Element, Length};

use crate::media::tools::{ToolUpdateState, ToolsStatus};
use crate::models::{
    AppInfo, AppLanguage, AppSettings, AudioMode, EncoderBackend, EncoderCapabilities,
    EncoderProfile, OutputFormat, QualityMetric, SearchSpeed, SmartAudioSurround,
    ThemePreference, VideoCodec,
};
use crate::ui::i18n::{format_mb, pick};
use crate::ui::icons::{Icon, render_icon};
use crate::ui::theme::{
    PaletteTokens, STRONG_FONT, TEXT_BODY, TEXT_SMALL, Tone, card_style, chip_button_style,
    link_button_style, menu_style, pick_list_style, primary_button_style, secondary_button_style,
    sidebar_style, text_input_style, toggler_style,
};
use crate::ui::widgets::{
    action_button, color_dot, divider, heading, help_tip, muted, page_header, pill, segments,
    tooltip_wrap,
};
use crate::updater::AvailableUpdate;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderPickerTarget {
    DryRunOutputDir,
    SsdFallbackPath,
}

#[derive(Debug, Clone)]
pub struct SettingsViewState {
    pub draft: AppSettings,
    pub skip_codecs_input: String,
    pub keep_audio_langs_input: String,
    pub keep_subtitle_langs_input: String,
    pub quality_target_input: String,
    pub min_savings_input: String,
    pub aq_strength_input: String,
    pub max_workers_4k_input: String,
    pub max_workers_hd_input: String,
    pub advanced_open: bool,
    pub saving: bool,
    pub save_message: Option<(String, bool)>, // (text, is_error)
    pub tools_status: Option<ToolsStatus>,
    pub checking_tools: bool,
    pub encoder_caps: Option<EncoderCapabilities>,
    pub checking_encoders: bool,
    pub downloading_tool: Option<String>,
    pub tool_message: Option<(String, bool)>,
    pub cleanup_message: Option<String>,
}

impl Default for SettingsViewState {
    fn default() -> Self {
        let def = AppSettings::default();
        let mut s = Self {
            draft: def.clone(),
            skip_codecs_input: String::new(),
            keep_audio_langs_input: String::new(),
            keep_subtitle_langs_input: String::new(),
            quality_target_input: String::new(),
            min_savings_input: String::new(),
            aq_strength_input: String::new(),
            max_workers_4k_input: String::new(),
            max_workers_hd_input: String::new(),
            advanced_open: false,
            saving: false,
            save_message: None,
            tools_status: None,
            checking_tools: false,
            encoder_caps: None,
            checking_encoders: false,
            downloading_tool: None,
            tool_message: None,
            cleanup_message: None,
        };
        s.sync_from_settings(&def);
        s
    }
}

impl SettingsViewState {
    pub fn sync_from_settings(&mut self, settings: &AppSettings) {
        self.draft = settings.clone();
        self.skip_codecs_input = settings.skip_codecs.join(", ");
        self.keep_audio_langs_input = settings.keep_audio_languages.join(", ");
        self.keep_subtitle_langs_input = settings.keep_subtitle_languages.join(", ");
        self.sync_quality_target_input();
        self.min_savings_input = format!("{}", settings.min_savings_percent);
        self.aq_strength_input = format!("{}", settings.aq_strength);
        self.max_workers_4k_input = format!("{}", settings.max_workers_4k);
        self.max_workers_hd_input = format!("{}", settings.max_workers_hd);
    }

    /// Übernimmt Werte, die außerhalb der Optionen gespeichert werden. Noch nicht gespeicherte
    /// Änderungen in den Optionen bleiben dabei erhalten.
    pub fn adopt_instant_settings(&mut self, settings: &AppSettings) {
        self.draft.language = settings.language;
        self.draft.watch_enabled = settings.watch_enabled;
        self.draft.watch_interval_mins = settings.watch_interval_mins;
        self.draft.watch_scan_on_startup = settings.watch_scan_on_startup;
        self.draft.watch_auto_start = settings.watch_auto_start;
    }

    pub fn sync_quality_target_input(&mut self) {
        self.quality_target_input = match self.draft.quality_metric {
            QualityMetric::Vmaf => format!("{}", self.draft.vmaf_target),
            QualityMetric::Xpsnr => format!("{}", self.draft.xpsnr_target),
        };
    }

    /// Steht in einem Zahlenfeld etwas, das keine passende Zahl ist?
    fn has_invalid_number(&self) -> bool {
        let decimal = |raw: &str| {
            raw.trim().replace(',', ".").parse::<f64>().is_ok_and(f64::is_finite)
        };
        let small = |raw: &str| raw.trim().parse::<u8>().is_ok();
        !(decimal(&self.quality_target_input)
            && decimal(&self.min_savings_input)
            && small(&self.aq_strength_input)
            && small(&self.max_workers_4k_input)
            && small(&self.max_workers_hd_input))
    }

    /// Übernimmt alle Texteingabefelder sauber in ein normalisiertes `AppSettings`.
    pub fn build_settings_for_save(&self) -> AppSettings {
        let mut out = self.draft.clone();
        out.skip_codecs = parse_csv_tokens(&self.skip_codecs_input);
        if out.skip_codecs.is_empty() {
            out.skip_codecs = vec!["av1".to_string(), "hevc".to_string()];
        }
        out.keep_audio_languages = parse_csv_tokens(&self.keep_audio_langs_input);
        out.keep_subtitle_languages = parse_csv_tokens(&self.keep_subtitle_langs_input);

        if let Ok(val) = self.quality_target_input.trim().replace(',', ".").parse::<f64>() {
            match out.quality_metric {
                QualityMetric::Vmaf => out.vmaf_target = val,
                QualityMetric::Xpsnr => out.xpsnr_target = val,
            }
        }
        if let Ok(val) = self.min_savings_input.trim().replace(',', ".").parse::<f64>() {
            out.min_savings_percent = val;
        }
        if let Ok(val) = self.aq_strength_input.trim().parse::<u8>() {
            out.aq_strength = val;
        }
        if let Ok(val) = self.max_workers_4k_input.trim().parse::<u8>() {
            out.max_workers_4k = val;
        }
        if let Ok(val) = self.max_workers_hd_input.trim().parse::<u8>() {
            out.max_workers_hd = val;
        }

        out
    }
}

fn parse_csv_tokens(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

#[derive(Debug, Clone)]
pub enum SettingsMsg {
    OpenPipeline,
    Save,
    Discard,
    ToggleDryRun(bool),
    ToggleDeleteCorrupt(bool),
    DryRunOutputDirChanged(String),
    BrowseFolder(FolderPickerTarget),
    VideoCodecChanged(VideoCodec),
    EncoderBackendChanged(EncoderBackend),
    OutputFormatChanged(OutputFormat),
    AudioModeChanged(AudioMode),
    SmartAudioSurroundChanged(SmartAudioSurround),
    KeepAudioLangsChanged(String),
    KeepSubtitleLangsChanged(String),
    SearchSpeedChanged(SearchSpeed),
    PreserveHdrChanged(bool),
    RestoreFilmGrainChanged(bool),
    ProtectWeakScenesChanged(bool),
    RefreshEncoders,
    LanguageChanged(AppLanguage),
    ThemeChanged(ThemePreference),
    SsdFallbackPathChanged(String),
    CleanupTempFiles,
    CheckTools,
    DownloadTool(&'static str),
    ToggleAdvanced,
    QualityMetricChanged(QualityMetric),
    QualityTargetInputChanged(String),
    MinSavingsInputChanged(String),
    EncoderProfileChanged(EncoderProfile),
    AqStrengthInputChanged(String),
    MaxWorkers4kInputChanged(String),
    MaxWorkersHdInputChanged(String),
    SkipCodecsInputChanged(String),
    AbAv1PathChanged(String),
    FfmpegPathChanged(String),
    FfprobePathChanged(String),
    AutoCheckUpdatesChanged(bool),
    OpenChangelog,
    CheckUpdates,
    InstallUpdate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SelectOption<T: Copy + PartialEq + Eq>(T, &'static str);

impl<T: Copy + PartialEq + Eq> std::fmt::Display for SelectOption<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

fn resolve_preview_encoder(
    codec: VideoCodec,
    backend: EncoderBackend,
    caps: Option<&EncoderCapabilities>,
) -> (String, bool) {
    let preferred_order = match backend {
        EncoderBackend::Auto => vec![
            EncoderBackend::Nvenc,
            EncoderBackend::Qsv,
            EncoderBackend::Amf,
            EncoderBackend::Cpu,
        ],
        other => vec![other],
    };

    let expected_name = |c: VideoCodec, b: EncoderBackend| -> &'static str {
        match (c, b) {
            (VideoCodec::Av1, EncoderBackend::Nvenc) => "av1_nvenc",
            (VideoCodec::Av1, EncoderBackend::Qsv) => "av1_qsv",
            (VideoCodec::Av1, EncoderBackend::Amf) => "av1_amf",
            (VideoCodec::Av1, EncoderBackend::Cpu | EncoderBackend::Auto) => "libsvtav1",
            (VideoCodec::Hevc, EncoderBackend::Nvenc) => "hevc_nvenc",
            (VideoCodec::Hevc, EncoderBackend::Qsv) => "hevc_qsv",
            (VideoCodec::Hevc, EncoderBackend::Amf) => "hevc_amf",
            (VideoCodec::Hevc, EncoderBackend::Cpu | EncoderBackend::Auto) => "libx265",
            (VideoCodec::H264, EncoderBackend::Nvenc) => "h264_nvenc",
            (VideoCodec::H264, EncoderBackend::Qsv) => "h264_qsv",
            (VideoCodec::H264, EncoderBackend::Amf) => "h264_amf",
            (VideoCodec::H264, EncoderBackend::Cpu | EncoderBackend::Auto) => "libx264",
        }
    };

    if let Some(caps) = caps {
        for cand in &preferred_order {
            if let Some(found) = caps
                .encoders
                .iter()
                .find(|e| e.codec == codec && e.backend == *cand && e.available)
            {
                return (found.encoder.clone(), true);
            }
        }
        let fallback_b = preferred_order[0];
        return (expected_name(codec, fallback_b).to_string(), false);
    }

    (expected_name(codec, preferred_order[0]).to_string(), true)
}

/// Breite der Spalte mit Schaltern, Auswahl- und Eingabefeldern.
const CONTROL_WIDTH: f32 = 320.0;

type Msg = SettingsMsg;

pub struct UpdateInfo<'a> {
    pub pending: Option<&'a AvailableUpdate>,
    pub status_text: Option<&'a str>,
    pub checking: bool,
    pub installing: bool,
    pub progress_pct: Option<f32>,
}

pub fn view<'a>(
    state: &'a SettingsViewState,
    app_info: Option<&'a AppInfo>,
    update: UpdateInfo<'a>,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    column![
        page_header(
            pick(lang, "Optionen", "Settings"),
            muted(
                pick(
                    lang,
                    "Die Voreinstellungen passen für die meisten Videos.",
                    "The defaults are right for most videos.",
                ),
                tokens
            ),
            action_button(
                Icon::Workflow,
                pick(lang, "So arbeitet Bitcrimp", "How Bitcrimp works"),
                tokens.text
            )
            .style(secondary_button_style(tokens))
            .on_press(Msg::OpenPipeline),
            tokens,
        ),
        safety_section(state, lang, tokens),
        quality_section(state, lang, tokens),
        video_section(state, lang, tokens),
        audio_section(state, lang, tokens),
        appearance_section(state, lang, tokens),
        tools_section(state, lang, tokens),
        advanced_section(state, lang, tokens),
        about_section(state, app_info, update, lang, tokens),
    ]
    .spacing(24)
    .into()
}

/// Leiste am unteren Rand: erscheint, sobald etwas geändert oder gerade gespeichert wurde.
pub fn save_bar<'a>(
    state: &'a SettingsViewState,
    saved: &AppSettings,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Option<Element<'a, Msg>> {
    let invalid = state.has_invalid_number();
    let changed = invalid || state.build_settings_for_save() != *saved;
    let (icon, color, message) = match &state.save_message {
        Some((msg, true)) => (Icon::AlertTriangle, tokens.status_err, msg.as_str()),
        _ if invalid => (
            Icon::AlertTriangle,
            tokens.status_err,
            pick(
                lang,
                "In einem Feld steht keine gültige Zahl.",
                "One field does not contain a valid number.",
            ),
        ),
        _ if changed => (
            Icon::Info,
            tokens.status_warn,
            pick(
                lang,
                "Du hast etwas geändert. Es gilt erst nach dem Speichern.",
                "You changed something. It only applies once saved.",
            ),
        ),
        Some((msg, false)) => (Icon::Check, tokens.status_ok, msg.as_str()),
        None => return None,
    };
    let mut bar = row![
        render_icon(icon, 16.0, color),
        text(message).size(TEXT_BODY).color(tokens.text).width(Length::Fill),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .height(38);
    if changed {
        bar = bar
            .push(
                button(text(pick(lang, "Verwerfen", "Discard")).size(TEXT_BODY))
                    .padding([9, 14])
                    .style(secondary_button_style(tokens))
                    .on_press_maybe((!state.saving).then_some(Msg::Discard)),
            )
            .push(
                action_button(
                    Icon::Check,
                    if state.saving {
                        pick(lang, "Speichert...", "Saving...")
                    } else {
                        pick(lang, "Speichern", "Save")
                    },
                    tokens.accent_fg,
                )
                .style(primary_button_style(tokens))
                .on_press_maybe((!state.saving && !invalid).then_some(Msg::Save)),
            );
    }
    Some(
        column![
            divider(tokens),
            container(bar)
                .width(Length::Fill)
                .padding([12, 20])
                .style(sidebar_style(tokens)),
        ]
        .into(),
    )
}

// ---------------------------------------------------------------------------------------------
// Bausteine

/// Abschnitt: Überschrift mit Symbol, darunter eine Karte mit einer Zeile je Option.
fn section<'a>(
    icon: Icon,
    title: &'a str,
    rows: Vec<Element<'a, Msg>>,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    column![
        row![render_icon(icon, 17.0, tokens.accent), heading(title, tokens)]
            .spacing(10)
            .align_y(Alignment::Center),
        rows_card(rows, tokens),
    ]
    .spacing(10)
    .into()
}

fn rows_card<'a>(rows: Vec<Element<'a, Msg>>, tokens: PaletteTokens) -> Element<'a, Msg> {
    let mut list = Column::new();
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            list = list.push(divider(tokens));
        }
        list = list.push(r);
    }
    container(list).width(Length::Fill).style(card_style(tokens)).into()
}

/// Eine Option: Name, ein Satz dazu, rechts das Bedienelement. `details` steht hinter dem „?“.
fn option<'a>(
    title: &'a str,
    explanation: &'a str,
    details: &'a str,
    control: impl Into<Element<'a, Msg>>,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    option_colored(title, explanation, tokens.text_muted, details, control, tokens)
}

fn option_colored<'a>(
    title: &'a str,
    explanation: &'a str,
    color: Color,
    details: &'a str,
    control: impl Into<Element<'a, Msg>>,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    let mut name = row![text(title).size(TEXT_BODY).font(STRONG_FONT).color(tokens.text)]
        .spacing(4)
        .align_y(Alignment::Center);
    if !details.is_empty() {
        name = name.push(help_tip(details, tokens));
    }
    row![
        column![name, text(explanation).size(TEXT_BODY).color(color)].spacing(3).width(Length::Fill),
        container(control)
            .width(Length::Fixed(CONTROL_WIDTH))
            .align_x(Alignment::End),
    ]
    .spacing(24)
    .padding([13, 16])
    .align_y(Alignment::Center)
    .into()
}

fn switch<'a>(on: bool, to_msg: Option<fn(bool) -> Msg>, tokens: PaletteTokens) -> Element<'a, Msg> {
    toggler(on)
        .size(24)
        .style(toggler_style(tokens))
        .on_toggle_maybe(to_msg)
        .into()
}

fn select<'a, T: Copy + PartialEq + Eq + 'a>(
    options: Vec<(T, &'static str)>,
    current: T,
    to_msg: fn(T) -> Msg,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    let options: Vec<SelectOption<T>> =
        options.into_iter().map(|(value, label)| SelectOption(value, label)).collect();
    let selected = options.iter().find(|o| o.0 == current).cloned();
    pick_list(options, selected, move |o| to_msg(o.0))
        .text_size(TEXT_BODY)
        .padding([9, 12])
        .width(Length::Fill)
        .style(pick_list_style(tokens))
        .menu_style(menu_style(tokens))
        .into()
}

fn field<'a>(
    placeholder: &'a str,
    value: &'a str,
    width: Length,
    to_msg: fn(String) -> Msg,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    text_input(placeholder, value)
        .on_input(to_msg)
        .size(TEXT_BODY)
        .padding([9, 12])
        .width(width)
        .style(text_input_style(tokens))
        .into()
}

/// Kurzes Zahlenfeld mit Einheit dahinter.
fn number<'a>(
    value: &'a str,
    unit: &'a str,
    to_msg: fn(String) -> Msg,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    let input = field("", value, Length::Fixed(84.0), to_msg, tokens);
    if unit.is_empty() {
        input
    } else {
        row![input, muted(unit, tokens)]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
    }
}

fn folder_field<'a>(
    placeholder: &'a str,
    value: &'a str,
    to_msg: fn(String) -> Msg,
    target: FolderPickerTarget,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    row![
        field(placeholder, value, Length::Fill, to_msg, tokens),
        tooltip_wrap(
            button(render_icon(Icon::FolderOpen, 16.0, tokens.text))
                .padding([9, 11])
                .style(secondary_button_style(tokens))
                .on_press(Msg::BrowseFolder(target)),
            pick(lang, "Ordner wählen", "Choose folder"),
            tokens,
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn language_filter<'a>(
    value: &'a str,
    placeholder: &'a str,
    presets: [(&'static str, &'static str); 4],
    to_msg: fn(String) -> Msg,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    let mut chips = Row::new().spacing(6);
    for (label, preset) in presets {
        chips = chips.push(
            button(text(label).size(TEXT_SMALL))
                .padding([5, 10])
                .style(chip_button_style(tokens, value.trim().eq_ignore_ascii_case(preset)))
                .on_press(to_msg(preset.to_string())),
        );
    }
    column![field(placeholder, value, Length::Fill, to_msg, tokens), chips]
        .spacing(8)
        .into()
}

fn note<'a>(message: &'a str, tone: Tone, tokens: PaletteTokens) -> Element<'a, Msg> {
    let (_, _, color) = tokens.tone_colors(tone);
    container(text(message).size(TEXT_BODY).color(color))
        .width(Length::Fill)
        .padding([13, 16])
        .into()
}

// ---------------------------------------------------------------------------------------------
// Abschnitte

fn safety_section<'a>(
    state: &'a SettingsViewState,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    let draft = &state.draft;
    let mut rows = vec![option_colored(
        pick(lang, "Originale", "Originals"),
        if draft.dry_run {
            pick(
                lang,
                "Testmodus: Die neue Datei entsteht zusätzlich, kein Original wird gelöscht.",
                "Dry run: the new file is created in addition, no original is deleted.",
            )
        } else {
            pick(
                lang,
                "Ersetzen: Nach bestandener Prüfung löscht Bitcrimp das Original.",
                "Replace: Bitcrimp deletes the original once all checks have passed.",
            )
        },
        if draft.dry_run { tokens.text_muted } else { tokens.status_warn },
        pick(
            lang,
            "Beim Ersetzen wird das Original erst ganz am Ende gelöscht: wenn Laufzeit, Videoende, Tonspuren und Platzersparnis stimmen und die neue Datei vollständig auf dem Laufwerk liegt.",
            "When replacing, the original is only deleted at the very end: once duration, end of video, audio tracks and savings check out and the new file is completely on the drive.",
        ),
        segments(
            vec![
                (true, pick(lang, "Testmodus", "Dry run").to_string()),
                (false, pick(lang, "Ersetzen", "Replace").to_string()),
            ],
            draft.dry_run,
            Msg::ToggleDryRun,
            tokens,
        ),
        tokens,
    )];
    if draft.dry_run {
        rows.push(option(
            pick(lang, "Ordner für Testdateien", "Folder for test files"),
            pick(
                lang,
                "Leer lassen: Die Testdatei liegt dann neben dem Original.",
                "Leave empty to put the test file next to the original.",
            ),
            "",
            folder_field(
                pick(lang, "Neben dem Original", "Next to the original"),
                &draft.dry_run_output_dir,
                Msg::DryRunOutputDirChanged,
                FolderPickerTarget::DryRunOutputDir,
                lang,
                tokens,
            ),
            tokens,
        ));
    }
    rows.push(option(
        pick(lang, "Defekte Videos löschen", "Delete corrupt videos"),
        pick(
            lang,
            "Löscht Dateien endgültig, die sich nicht abspielen lassen, zum Beispiel abgebrochene Downloads.",
            "Permanently deletes files that cannot be played, such as aborted downloads.",
        ),
        pick(
            lang,
            "Vorher prüft Bitcrimp die Datei neu mit ffprobe und ffmpeg, beide müssen scheitern. Nie gelöscht wird bei Laufwerks- oder Zugriffsfehlern, bei Dateien jünger als 24 Stunden und im Testmodus. Jede Löschung steht mit Grund im Verlauf. Achtung: Auf Netzlaufwerken gibt es keinen Papierkorb.",
            "Bitcrimp first checks the file again with ffprobe and ffmpeg, both must fail. Never deletes on drive or access errors, files younger than 24 hours, or in dry-run mode. Every deletion is listed in the history with its reason. Warning: network drives have no recycle bin.",
        ),
        switch(draft.delete_corrupt_files, Some(Msg::ToggleDeleteCorrupt), tokens),
        tokens,
    ));
    section(Icon::ShieldCheck, pick(lang, "Sicherheit", "Safety"), rows, tokens)
}

fn quality_section<'a>(
    state: &'a SettingsViewState,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    let draft = &state.draft;
    let vmaf = draft.quality_metric == QualityMetric::Vmaf;
    let weak_scenes_usable = vmaf && draft.search_speed != SearchSpeed::Fast;
    let rows = vec![
        option(
            pick(lang, "Qualitätsziel", "Quality target"),
            if vmaf {
                pick(
                    lang,
                    "95 sieht praktisch aus wie das Original. 94 spart mehr Platz.",
                    "95 looks practically like the original. 94 saves more space.",
                )
            } else {
                pick(
                    lang,
                    "Höher ist näher am Original, aber größer. Üblich sind 40 bis 44.",
                    "Higher is closer to the original but larger. 40 to 44 is common.",
                )
            },
            pick(
                lang,
                "Bitcrimp sucht für jedes Video die kleinste Datei, die dieses Ziel noch erreicht.",
                "For each video, Bitcrimp looks for the smallest file that still reaches this target.",
            ),
            number(
                &state.quality_target_input,
                if vmaf { "VMAF" } else { "XPSNR" },
                Msg::QualityTargetInputChanged,
                tokens,
            ),
            tokens,
        ),
        option(
            pick(lang, "Mindestersparnis", "Minimum savings"),
            pick(
                lang,
                "Spart ein Video weniger, lässt Bitcrimp das Original in Ruhe.",
                "If a video saves less, Bitcrimp leaves the original alone.",
            ),
            "",
            number(&state.min_savings_input, "%", Msg::MinSavingsInputChanged, tokens),
            tokens,
        ),
        option(
            pick(lang, "Voranalyse", "Sample search"),
            pick(
                lang,
                "Mehr Stichproben treffen das Ziel genauer, dauern aber länger.",
                "More samples hit the target more precisely but take longer.",
            ),
            pick(
                lang,
                "Bei „Ausgewogen“ und „Gründlich“ sucht Bitcrimp außerdem in Viertelstufen, wenn der Encoder das kann (zum Beispiel NVIDIA). Das macht die Dateien im Schnitt 3 bis 4 % kleiner.",
                "With \"Balanced\" and \"Thorough\", Bitcrimp also searches in quarter steps if the encoder supports it (NVIDIA, for example). That makes files 3 to 4% smaller on average.",
            ),
            select(
                vec![
                    (SearchSpeed::Fast, pick(lang, "Schnell (3 Stichproben)", "Fast (3 samples)")),
                    (
                        SearchSpeed::Balanced,
                        pick(lang, "Ausgewogen (3 bis 5 Stichproben)", "Balanced (3 to 5 samples)"),
                    ),
                    (
                        SearchSpeed::Thorough,
                        pick(lang, "Gründlich (3 bis 8 Stichproben)", "Thorough (3 to 8 samples)"),
                    ),
                ],
                draft.search_speed,
                Msg::SearchSpeedChanged,
                tokens,
            ),
            tokens,
        ),
        option(
            pick(lang, "Schwache Szenen schützen", "Protect weak scenes"),
            if weak_scenes_usable {
                pick(
                    lang,
                    "Fällt eine einzelne Szene deutlich ab, wird das Video etwas besser kodiert.",
                    "If a single scene drops noticeably, the video is encoded at a slightly higher quality.",
                )
            } else {
                pick(
                    lang,
                    "Geht nur mit VMAF und nicht bei der schnellen Voranalyse.",
                    "Only works with VMAF and not with the fast sample search.",
                )
            },
            pick(
                lang,
                "Das Qualitätsziel ist ein Durchschnitt. Liegt eine Sekunde mehr als 10 VMAF-Punkte darunter, testet Bitcrimp eine um 1 bis 2 Stufen bessere Qualität und nimmt sie, wenn die Szene davon sichtbar gewinnt. Die Datei wird dann etwa 10 bis 25 % größer. Die Mindestersparnis gilt weiter.",
                "The quality target is an average. If one second drops more than 10 VMAF points below it, Bitcrimp tests a quality 1 to 2 steps higher and uses it when the scene clearly benefits. The file then gets about 10 to 25% larger. The minimum savings still apply.",
            ),
            switch(
                draft.protect_weak_scenes && weak_scenes_usable,
                weak_scenes_usable.then_some(Msg::ProtectWeakScenesChanged as fn(bool) -> Msg),
                tokens,
            ),
            tokens,
        ),
    ];
    section(Icon::Sliders, pick(lang, "Qualität", "Quality"), rows, tokens)
}

fn video_section<'a>(
    state: &'a SettingsViewState,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    let draft = &state.draft;
    let (encoder, available) = resolve_preview_encoder(
        draft.video_codec,
        draft.encoder_backend,
        state.encoder_caps.as_ref(),
    );
    let others: Vec<&str> = state
        .encoder_caps
        .iter()
        .flat_map(|caps| &caps.encoders)
        .filter(|e| e.available)
        .map(|e| e.encoder.as_str())
        .collect();

    let mut rows = vec![
        option(
            "Codec",
            pick(
                lang,
                "AV1 spart am meisten. HEVC und H.264 laufen auch auf älteren Geräten.",
                "AV1 saves the most. HEVC and H.264 also play on older devices.",
            ),
            "",
            select(
                vec![
                    (VideoCodec::Av1, pick(lang, "AV1 (empfohlen)", "AV1 (recommended)")),
                    (VideoCodec::Hevc, "HEVC / H.265"),
                    (VideoCodec::H264, "H.264 / AVC"),
                ],
                draft.video_codec,
                Msg::VideoCodecChanged,
                tokens,
            ),
            tokens,
        ),
        option(
            pick(lang, "Kodieren mit", "Encode with"),
            pick(
                lang,
                "„Automatisch“ nimmt die schnellste Hardware, die hier funktioniert.",
                "\"Automatic\" uses the fastest hardware that works here.",
            ),
            pick(
                lang,
                "Reihenfolge: NVIDIA, Intel, AMD, dann Prozessor.",
                "Order: NVIDIA, Intel, AMD, then processor.",
            ),
            select(
                vec![
                    (EncoderBackend::Auto, pick(lang, "Automatisch", "Automatic")),
                    (EncoderBackend::Nvenc, "NVIDIA (NVENC)"),
                    (EncoderBackend::Qsv, "Intel (Quick Sync)"),
                    (EncoderBackend::Amf, "AMD (AMF)"),
                    (EncoderBackend::Cpu, pick(lang, "Prozessor (langsam)", "Processor (slow)")),
                ],
                draft.encoder_backend,
                Msg::EncoderBackendChanged,
                tokens,
            ),
            tokens,
        ),
    ];

    // Was am Ende wirklich benutzt wird
    let mut status = row![
        color_dot(if available { tokens.status_ok } else { tokens.status_warn }),
        text(match (available, lang) {
            (true, AppLanguage::De) => format!("Benutzt wird {encoder}"),
            (true, AppLanguage::En) => format!("Using {encoder}"),
            (false, AppLanguage::De) => format!(
                "{encoder} läuft auf diesem PC nicht. Wähle „Automatisch“ oder einen anderen Codec."
            ),
            (false, AppLanguage::En) => format!(
                "{encoder} does not work on this PC. Pick \"Automatic\" or another codec."
            ),
        })
        .size(TEXT_BODY)
        .color(if available { tokens.text_muted } else { tokens.status_warn }),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    if !others.is_empty() {
        status = status.push(help_tip(
            format!("{} {}", pick(lang, "Auf diesem PC möglich:", "Available on this PC:"), others.join(", ")),
            tokens,
        ));
    }
    rows.push(
        status
            .push(Space::new().width(Length::Fill))
            .push(
                button(
                    text(if state.checking_encoders {
                        pick(lang, "Prüft...", "Checking...")
                    } else {
                        pick(lang, "Hardware neu prüfen", "Check hardware again")
                    })
                    .size(TEXT_BODY),
                )
                .padding([8, 14])
                .style(secondary_button_style(tokens))
                .on_press_maybe((!state.checking_encoders).then_some(Msg::RefreshEncoders)),
            )
            .padding([10, 16])
            .into(),
    );

    rows.push(option(
        pick(lang, "Dateiformat", "File format"),
        pick(
            lang,
            "MKV behält alle Tonspuren und Untertitel. MP4 läuft auf mehr Geräten.",
            "MKV keeps all audio tracks and subtitles. MP4 plays on more devices.",
        ),
        "",
        select(
            vec![
                (OutputFormat::Mkv, pick(lang, "MKV (empfohlen)", "MKV (recommended)")),
                (OutputFormat::Mp4, "MP4"),
            ],
            draft.output_format,
            Msg::OutputFormatChanged,
            tokens,
        ),
        tokens,
    ));
    rows.push(option(
        pick(lang, "HDR-Farben erhalten", "Keep HDR colors"),
        pick(
            lang,
            "Übernimmt HDR10 und HLG in die neue Datei.",
            "Carries HDR10 and HLG over to the new file.",
        ),
        pick(
            lang,
            "Videos mit Dolby Vision überspringt Bitcrimp, weil es beim Kodieren verloren ginge.",
            "Bitcrimp skips Dolby Vision videos because that information would be lost when encoding.",
        ),
        switch(draft.preserve_hdr_metadata, Some(Msg::PreserveHdrChanged), tokens),
        tokens,
    ));

    let grain_tool_missing =
        draft.restore_film_grain && !crate::media::film_grain::is_grain_tool_installed();
    let grain_switch = switch(draft.restore_film_grain, Some(Msg::RestoreFilmGrainChanged), tokens);
    let grain_control: Element<'a, Msg> = if grain_tool_missing {
        row![
            dl_tool_btn("grav1synth", "grav1synth", state.downloading_tool.as_deref(), true, lang, tokens),
            grain_switch,
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
    } else {
        grain_switch
    };
    rows.push(option(
        pick(lang, "Filmkorn wiederherstellen", "Restore film grain"),
        pick(
            lang,
            "Lässt Haut und Flächen natürlicher wirken. Kostet etwa 1 bis 2 % Größe.",
            "Makes skin and surfaces look more natural. Costs about 1 to 2% in size.",
        ),
        pick(
            lang,
            "Beim Kodieren geht feines Korn verloren. Bitcrimp misst an 2 bis 8 Stellen, wie viel fehlt, und trägt es als Beschreibung ein; der Player fügt es beim Abspielen hinzu. Nur bei AV1, nicht bei HDR, Halbbildern oder schlechten Quellen. Braucht das Werkzeug grav1synth (etwa 95 MB).",
            "Fine grain is lost when encoding. Bitcrimp measures at 2 to 8 points how much is missing and stores it as a description; the player adds it during playback. AV1 only, not for HDR, interlaced or low-quality sources. Needs the grav1synth tool (about 95 MB).",
        ),
        grain_control,
        tokens,
    ));
    section(Icon::Film, pick(lang, "Video", "Video"), rows, tokens)
}

fn audio_section<'a>(
    state: &'a SettingsViewState,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    let draft = &state.draft;
    let mut rows = vec![option(
        pick(lang, "Ton", "Audio"),
        match draft.audio_mode {
            AudioMode::Auto => pick(
                lang,
                "Sparsame Spuren bleiben, wie sie sind. Nur große werden umgewandelt.",
                "Efficient tracks stay as they are. Only large ones are converted.",
            ),
            AudioMode::Passthrough => pick(
                lang,
                "Alle Tonspuren werden unverändert übernommen.",
                "All audio tracks are copied unchanged.",
            ),
            AudioMode::Opus96 => pick(
                lang,
                "Alles wird zu Stereo mit 96 kbit/s. Aus 5.1 und 7.1 wird dabei auch Stereo.",
                "Everything becomes stereo at 96 kbit/s. 5.1 and 7.1 are turned into stereo too.",
            ),
        },
        "",
        select(
            vec![
                (AudioMode::Auto, pick(lang, "Automatisch (empfohlen)", "Automatic (recommended)")),
                (AudioMode::Passthrough, pick(lang, "Nie ändern", "Never change")),
                (AudioMode::Opus96, pick(lang, "Klein: Stereo mit 96 kbit/s", "Small: stereo at 96 kbit/s")),
            ],
            draft.audio_mode,
            Msg::AudioModeChanged,
            tokens,
        ),
        tokens,
    )];
    if draft.audio_mode == AudioMode::Auto {
        rows.push(option(
            pick(lang, "Surround-Ton", "Surround sound"),
            pick(
                lang,
                "Gilt für 5.1 und 7.1. Unverändert ist am besten für Heimkino-Anlagen.",
                "Applies to 5.1 and 7.1. Unchanged is best for home theater systems.",
            ),
            "",
            select(
                vec![
                    (
                        SmartAudioSurround::Copy,
                        pick(lang, "Unverändert (empfohlen)", "Unchanged (recommended)"),
                    ),
                    (
                        SmartAudioSurround::Opus,
                        pick(lang, "Als Opus (256 / 320 kbit/s)", "As Opus (256 / 320 kbit/s)"),
                    ),
                ],
                draft.smart_audio_surround,
                Msg::SmartAudioSurroundChanged,
                tokens,
            ),
            tokens,
        ));
    }
    let (de, en, both) = (
        pick(lang, "Deutsch", "German"),
        pick(lang, "Englisch", "English"),
        "DE + EN",
    );
    rows.push(option(
        pick(lang, "Sprachen beim Ton", "Audio languages"),
        pick(
            lang,
            "Andere Sprachen werden entfernt. Leer heißt: alle behalten.",
            "Other languages are removed. Empty means: keep all.",
        ),
        pick(
            lang,
            "Passt keine einzige Tonspur, bleiben alle erhalten. So entsteht nie ein stummes Video.",
            "If no track matches, all are kept, so a video never ends up silent.",
        ),
        language_filter(
            &state.keep_audio_langs_input,
            pick(lang, "Alle, oder z. B. de, en", "All, or e.g. de, en"),
            [(pick(lang, "Alle", "All"), ""), (de, "de"), (both, "de, en"), (en, "en")],
            Msg::KeepAudioLangsChanged,
            tokens,
        ),
        tokens,
    ));
    rows.push(option(
        pick(lang, "Sprachen bei Untertiteln", "Subtitle languages"),
        pick(
            lang,
            "Andere Sprachen werden entfernt. Leer heißt: alle behalten.",
            "Other languages are removed. Empty means: keep all.",
        ),
        "",
        language_filter(
            &state.keep_subtitle_langs_input,
            pick(lang, "Alle, oder z. B. de, en", "All, or e.g. de, en"),
            [
                (pick(lang, "Alle", "All"), ""),
                (de, "de"),
                (both, "de, en"),
                (pick(lang, "Keine", "None"), "none"),
            ],
            Msg::KeepSubtitleLangsChanged,
            tokens,
        ),
        tokens,
    ));
    section(
        Icon::Volume,
        pick(lang, "Ton und Untertitel", "Audio and subtitles"),
        rows,
        tokens,
    )
}

fn appearance_section<'a>(
    state: &'a SettingsViewState,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    let draft = &state.draft;
    let rows = vec![
        option(
            pick(lang, "Aussehen", "Appearance"),
            pick(
                lang,
                "„Automatisch“ richtet sich nach Windows.",
                "\"Automatic\" follows Windows.",
            ),
            "",
            segments(
                vec![
                    (ThemePreference::System, pick(lang, "Automatisch", "Automatic").to_string()),
                    (ThemePreference::Light, pick(lang, "Hell", "Light").to_string()),
                    (ThemePreference::Dark, pick(lang, "Dunkel", "Dark").to_string()),
                ],
                draft.theme,
                Msg::ThemeChanged,
                tokens,
            ),
            tokens,
        ),
        option(
            pick(lang, "Sprache", "Language"),
            pick(
                lang,
                "Gilt für alle Texte und Zahlen in Bitcrimp.",
                "Applies to all texts and numbers in Bitcrimp.",
            ),
            "",
            segments(
                vec![
                    (AppLanguage::De, "Deutsch".to_string()),
                    (AppLanguage::En, "English".to_string()),
                ],
                draft.language,
                Msg::LanguageChanged,
                tokens,
            ),
            tokens,
        ),
    ];
    section(
        Icon::Palette,
        pick(lang, "Aussehen und Sprache", "Appearance and language"),
        rows,
        tokens,
    )
}

fn tools_section<'a>(
    state: &'a SettingsViewState,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    let downloading = state.downloading_tool.as_deref();
    let needs = |s: ToolUpdateState| {
        matches!(s, ToolUpdateState::Missing | ToolUpdateState::UpdateAvailable)
    };
    let mut rows = vec![option(
        pick(lang, "Arbeitsordner", "Working folder"),
        pick(
            lang,
            "Hier liegt die neue Datei, bis sie fertig ist. Am besten auf einer SSD.",
            "The new file stays here until it is finished. Best on an SSD.",
        ),
        pick(
            lang,
            "Die Stichproben und nach Möglichkeit auch das Original liegen im Arbeitsspeicher, das schont die SSD. „Aufräumen“ löscht Reste abgebrochener Videos, laufende bleiben unberührt.",
            "The samples and, if possible, the original stay in memory, which is easy on the SSD. \"Clean up\" deletes leftovers of aborted jobs, running ones are not touched.",
        ),
        column![
            folder_field(
                r"C:\Temp_Encode",
                &state.draft.ssd_fallback_path,
                Msg::SsdFallbackPathChanged,
                FolderPickerTarget::SsdFallbackPath,
                lang,
                tokens,
            ),
            button(text(pick(lang, "Aufräumen", "Clean up")).size(TEXT_BODY))
                .padding([8, 14])
                .style(secondary_button_style(tokens))
                .on_press(Msg::CleanupTempFiles),
        ]
        .spacing(8)
        .align_x(Alignment::End),
        tokens,
    )];
    if let Some(msg) = &state.cleanup_message {
        rows.push(note(msg, Tone::Neutral, tokens));
    }

    if let Some(ts) = &state.tools_status {
        for info in [&ts.ab_av1, &ts.ffmpeg, &ts.ffprobe] {
            let (label, tone) = match info.update_state {
                ToolUpdateState::UpToDate => (pick(lang, "Aktuell", "Up to date"), Tone::Ok),
                ToolUpdateState::UpdateAvailable => {
                    (pick(lang, "Neue Version da", "New version"), Tone::Warn)
                }
                ToolUpdateState::NotChecked => {
                    (pick(lang, "Installiert", "Installed"), Tone::Neutral)
                }
                ToolUpdateState::CheckFailed => {
                    (pick(lang, "Installiert (offline)", "Installed (offline)"), Tone::Neutral)
                }
                ToolUpdateState::Missing => (pick(lang, "Fehlt", "Missing"), Tone::Err),
            };
            let installed = info
                .installed_version
                .as_deref()
                .or(info.version.as_deref())
                .unwrap_or("—");
            let version = match (info.update_state, info.latest_version.as_deref()) {
                (ToolUpdateState::UpdateAvailable, Some(latest)) => {
                    format!("{installed} → {latest}")
                }
                _ => installed.to_string(),
            };
            rows.push(
                row![
                    text(info.name.as_str())
                        .size(TEXT_BODY)
                        .font(STRONG_FONT)
                        .color(tokens.text)
                        .width(Length::Fixed(80.0)),
                    muted(version, tokens),
                    container(muted(info.path.as_deref().unwrap_or(""), tokens))
                        .width(Length::Fill)
                        .clip(true),
                    pill(label.to_string(), tone, tokens),
                ]
                .spacing(16)
                .padding([12, 16])
                .align_y(Alignment::Center)
                .into(),
            );
        }
    }
    let (ab, ff) = state
        .tools_status
        .as_ref()
        .map(|ts| {
            (
                needs(ts.ab_av1.update_state),
                needs(ts.ffmpeg.update_state) || needs(ts.ffprobe.update_state),
            )
        })
        .unwrap_or_default();
    rows.push(
        row![
            muted(
                pick(
                    lang,
                    "Diese kostenlosen Programme erledigen das Messen und Kodieren.",
                    "These free programs do the measuring and encoding.",
                ),
                tokens
            ),
            Space::new().width(Length::Fill),
            button(
                text(if state.checking_tools {
                    pick(lang, "Prüft...", "Checking...")
                } else {
                    pick(lang, "Neu prüfen", "Check again")
                })
                .size(TEXT_BODY)
            )
            .padding([9, 14])
            .style(secondary_button_style(tokens))
            .on_press_maybe((!state.checking_tools).then_some(Msg::CheckTools)),
            dl_tool_btn("ab-av1", "ab-av1", downloading, ab, lang, tokens),
            dl_tool_btn("ffmpeg", "FFmpeg", downloading, ff, lang, tokens),
        ]
        .spacing(8)
        .padding([12, 16])
        .align_y(Alignment::Center)
        .into(),
    );
    if let Some((msg, is_err)) = &state.tool_message {
        rows.push(note(msg, if *is_err { Tone::Err } else { Tone::Ok }, tokens));
    }
    section(
        Icon::Wrench,
        pick(lang, "Arbeitsordner und Werkzeuge", "Working folder and tools"),
        rows,
        tokens,
    )
}

fn advanced_section<'a>(
    state: &'a SettingsViewState,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    let draft = &state.draft;
    let toggle = button(
        row![
            render_icon(
                if state.advanced_open { Icon::ChevronDown } else { Icon::ChevronRight },
                17.0,
                tokens.accent,
            ),
            heading(pick(lang, "Für Fortgeschrittene", "Advanced"), tokens),
            muted(
                pick(
                    lang,
                    "Messverfahren, parallele Videos, eigene Programmpfade",
                    "Metric, parallel videos, custom program paths",
                ),
                tokens
            ),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding(0)
    .style(link_button_style(tokens))
    .on_press(Msg::ToggleAdvanced);
    if !state.advanced_open {
        return toggle.into();
    }

    let nvenc = matches!(
        draft.encoder_backend,
        EncoderBackend::Auto | EncoderBackend::Nvenc
    );
    let own_path = pick(
        lang,
        "Leer lassen: Bitcrimp findet das Programm selbst.",
        "Leave empty: Bitcrimp finds the program itself.",
    );
    let automatic = pick(lang, "Automatisch", "Automatic");
    let mut rows = vec![
        option(
            pick(lang, "Messverfahren", "Metric"),
            pick(
                lang,
                "VMAF bewertet Bilder ähnlich wie das Auge. XPSNR ist schneller, aber gröber.",
                "VMAF rates pictures much like the eye does. XPSNR is faster but coarser.",
            ),
            "",
            segments(
                vec![
                    (QualityMetric::Vmaf, "VMAF".to_string()),
                    (QualityMetric::Xpsnr, "XPSNR".to_string()),
                ],
                draft.quality_metric,
                Msg::QualityMetricChanged,
                tokens,
            ),
            tokens,
        ),
        option(
            pick(lang, "Sorgfalt beim Kodieren", "Encoding effort"),
            pick(
                lang,
                "„Höchste“ holt mehr Qualität aus derselben Größe, dauert aber länger.",
                "\"Highest\" gets more quality out of the same size but takes longer.",
            ),
            "",
            segments(
                vec![
                    (EncoderProfile::Uhq, pick(lang, "Höchste", "Highest").to_string()),
                    (EncoderProfile::Hq, pick(lang, "Schneller", "Faster").to_string()),
                ],
                draft.encoder_profile,
                Msg::EncoderProfileChanged,
                tokens,
            ),
            tokens,
        ),
    ];
    if nvenc {
        rows.push(option(
            pick(lang, "AQ-Stärke", "AQ strength"),
            pick(
                lang,
                "Verteilt die Datenmenge im Bild, 1 bis 15. Standard ist 8. Nur NVIDIA.",
                "Spreads the data across the picture, 1 to 15. Default is 8. NVIDIA only.",
            ),
            "",
            number(&state.aq_strength_input, "", Msg::AqStrengthInputChanged, tokens),
            tokens,
        ));
    }
    rows.extend([
        option(
            pick(lang, "Diese Codecs überspringen", "Skip these codecs"),
            pick(
                lang,
                "Videos in diesen Formaten sind schon sparsam.",
                "Videos in these formats are already efficient.",
            ),
            "",
            field("av1, hevc", &state.skip_codecs_input, Length::Fill, Msg::SkipCodecsInputChanged, tokens),
            tokens,
        ),
        option(
            pick(lang, "4K-Videos gleichzeitig", "4K videos at once"),
            pick(
                lang,
                "Höchstens so viele. Bei wenig Speicher nimmt Bitcrimp von selbst weniger.",
                "At most this many. With little memory left, Bitcrimp uses fewer on its own.",
            ),
            "",
            number(&state.max_workers_4k_input, "", Msg::MaxWorkers4kInputChanged, tokens),
            tokens,
        ),
        option(
            pick(lang, "HD-Videos gleichzeitig", "HD videos at once"),
            pick(
                lang,
                "Gilt für Videos bis 1080p.",
                "Applies to videos up to 1080p.",
            ),
            "",
            number(&state.max_workers_hd_input, "", Msg::MaxWorkersHdInputChanged, tokens),
            tokens,
        ),
        option(
            pick(lang, "Pfad zu ab-av1", "Path to ab-av1"),
            own_path,
            "",
            field(automatic, &draft.ab_av1_path, Length::Fill, Msg::AbAv1PathChanged, tokens),
            tokens,
        ),
        option(
            pick(lang, "Pfad zu ffmpeg", "Path to ffmpeg"),
            own_path,
            "",
            field(automatic, &draft.ffmpeg_path, Length::Fill, Msg::FfmpegPathChanged, tokens),
            tokens,
        ),
        option(
            pick(lang, "Pfad zu ffprobe", "Path to ffprobe"),
            own_path,
            "",
            field(automatic, &draft.ffprobe_path, Length::Fill, Msg::FfprobePathChanged, tokens),
            tokens,
        ),
    ]);
    column![toggle, rows_card(rows, tokens)].spacing(10).into()
}

fn about_section<'a>(
    state: &'a SettingsViewState,
    app_info: Option<&'a AppInfo>,
    update: UpdateInfo<'a>,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    let version = app_info
        .map(|i| i.version.as_str())
        .unwrap_or(env!("CARGO_PKG_VERSION"));
    let mut rows = Vec::new();

    if let Some(upd) = update.pending {
        let label = match (update.installing, update.progress_pct, lang) {
            (true, Some(pct), AppLanguage::De) => format!("Installiert ({pct:.0} %)..."),
            (true, Some(pct), AppLanguage::En) => format!("Installing ({pct:.0}%)..."),
            (true, None, _) => pick(lang, "Installiert...", "Installing...").to_string(),
            (false, _, _) => {
                pick(lang, "Aktualisieren und neu starten", "Update and restart").to_string()
            }
        };
        let mut content = column![
            row![
                text(format!("Bitcrimp {}", upd.version))
                    .size(TEXT_BODY)
                    .font(STRONG_FONT)
                    .color(tokens.accent),
                muted(upd.pub_date.as_deref().unwrap_or(""), tokens),
                Space::new().width(Length::Fill),
                action_button(Icon::Download, label, tokens.accent_fg)
                    .style(primary_button_style(tokens))
                    .on_press_maybe((!update.installing).then_some(Msg::InstallUpdate)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        ]
        .spacing(8);
        if !upd.notes.trim().is_empty() {
            content = content.push(text(upd.notes.trim()).size(TEXT_BODY).color(tokens.text));
        }
        rows.push(container(content).width(Length::Fill).padding(16).into());
    }

    let mut version_col = column![
        text(format!("Bitcrimp {version}"))
            .size(TEXT_BODY)
            .font(STRONG_FONT)
            .color(tokens.text),
    ]
    .spacing(3)
    .width(Length::Fill);
    version_col = version_col.push(match update.status_text {
        Some(status) => muted(status, tokens),
        None => muted(
            match app_info {
                Some(i) => format!("{}: {}", pick(lang, "Datenbank", "Database"), i.db_path),
                None => String::new(),
            },
            tokens,
        ),
    });
    rows.push(
        row![
            version_col,
            action_button(Icon::ScrollText, pick(lang, "Was ist neu?", "What's new?"), tokens.text)
                .style(secondary_button_style(tokens))
                .on_press(Msg::OpenChangelog),
            action_button(
                Icon::Refresh,
                if update.checking {
                    pick(lang, "Sucht...", "Checking...")
                } else {
                    pick(lang, "Nach Updates suchen", "Check for updates")
                },
                tokens.text
            )
            .style(secondary_button_style(tokens))
            .on_press_maybe(
                (!update.checking && !update.installing).then_some(Msg::CheckUpdates)
            ),
        ]
        .spacing(8)
        .padding([13, 16])
        .align_y(Alignment::Center)
        .into(),
    );
    rows.push(option(
        pick(lang, "Beim Start nach Updates suchen", "Check for updates on startup"),
        pick(
            lang,
            "Prüft Bitcrimp und die Werkzeuge auf neue Versionen.",
            "Checks Bitcrimp and the tools for new versions.",
        ),
        "",
        switch(state.draft.auto_check_updates, Some(Msg::AutoCheckUpdatesChanged), tokens),
        tokens,
    ));
    section(Icon::Info, pick(lang, "Über Bitcrimp", "About Bitcrimp"), rows, tokens)
}

fn dl_tool_btn<'a>(
    tool: &'static str,
    display_name: &'static str,
    downloading: Option<&str>,
    highlight: bool,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, Msg> {
    let label = match (downloading == Some(tool), lang) {
        (true, AppLanguage::De) => format!("Lädt {display_name}..."),
        (true, AppLanguage::En) => format!("Downloading {display_name}..."),
        (false, AppLanguage::De) => format!("{display_name} laden"),
        (false, AppLanguage::En) => format!("Get {display_name}"),
    };
    let on_press = downloading.is_none().then_some(Msg::DownloadTool(tool));
    if highlight {
        action_button(Icon::Download, label, tokens.accent_fg)
            .style(primary_button_style(tokens))
            .on_press_maybe(on_press)
            .into()
    } else {
        action_button(Icon::Download, label, tokens.text)
            .style(secondary_button_style(tokens))
            .on_press_maybe(on_press)
            .into()
    }
}

/// Hilfsfunktion zur Text-Anzeige der Temp-Bereinigung.
pub fn format_cleanup_result(removed_dirs: usize, freed_bytes: u64, lang: AppLanguage) -> String {
    if removed_dirs > 0 {
        let mb = format_mb(freed_bytes as i64, lang);
        match lang {
            AppLanguage::De => {
                format!("{removed_dirs} verwaiste Temp-Ordner entfernt ({mb} freigegeben).")
            }
            AppLanguage::En => {
                format!("Removed {removed_dirs} orphaned temp folders ({mb} freed).")
            }
        }
    } else {
        pick(
            lang,
            "Keine verwaisten Temp-Ordner vorhanden.",
            "No orphaned temp folders found.",
        )
        .to_string()
    }
}

#[cfg(test)]
mod draft_tests {
    use super::*;

    #[test]
    fn unsaved_changes_survive_a_language_switch() {
        let mut saved = AppSettings::default();
        let mut state = SettingsViewState::default();
        assert_eq!(state.build_settings_for_save(), saved);

        state.min_savings_input = "20".to_string();
        saved.language = AppLanguage::En;
        saved.watch_interval_mins = 60;
        state.adopt_instant_settings(&saved);

        let draft = state.build_settings_for_save();
        assert_eq!(draft.min_savings_percent, 20.0);
        assert_eq!(draft.language, AppLanguage::En);
        assert_eq!(draft.watch_interval_mins, 60);
    }

    #[test]
    fn wrong_numbers_are_reported() {
        let mut state = SettingsViewState::default();
        assert!(!state.has_invalid_number());
        state.quality_target_input = "94,5".to_string();
        assert!(!state.has_invalid_number());
        state.aq_strength_input = "300".to_string();
        assert!(state.has_invalid_number());
    }
}
