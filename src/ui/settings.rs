use iced::widget::{
    Column, Row, Space, button, checkbox, column, container, pick_list, row, text, text_input,
};
use iced::{Alignment, Element, Length};

use crate::media::tools::{ToolUpdateState, ToolsStatus};
use crate::models::{
    AppInfo, AppLanguage, AppSettings, AudioMode, EncoderBackend, EncoderCapabilities,
    EncoderProfile, OutputFormat, QualityMetric, SearchSpeed, SmartAudioSurround,
    ThemePreference, VideoCodec,
};
use crate::ui::i18n::{format_mb, pick};
use crate::ui::icons::{Icon, render_icon};
use crate::ui::theme::{
    MONO_FONT, PaletteTokens, Tone, banner_style, card_style, chip_button_style,
    primary_button_style, secondary_button_style, subtle_card_style, table_header_style,
    table_row_style, text_input_style, menu_style, pick_list_style, checkbox_style,
};
use crate::ui::widgets::{badge, help_tip};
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
    pub fn has_invalid_number(&self) -> bool {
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
    ToggleDryRun(bool),
    ToggleReplaceOriginals(bool),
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

pub fn view<'a>(
    state: &'a SettingsViewState,
    app_info: Option<&'a AppInfo>,
    pending_update: Option<&'a AvailableUpdate>,
    update_status_text: Option<&'a str>,
    checking_update: bool,
    installing_update: bool,
    update_progress_pct: Option<f32>,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, SettingsMsg> {
    let draft = &state.draft;

    let mut save_btn = button(
        row![
            render_icon(Icon::Check, 13.0, tokens.accent_fg),
            text(if state.saving {
                pick(lang, "Speichere...", "Saving...")
            } else {
                pick(lang, "Speichern", "Save")
            })
            .size(12),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([6, 13])
    .style(primary_button_style(tokens));
    if !state.saving {
        save_btn = save_btn.on_press(SettingsMsg::Save);
    }

    let header = container(
        row![
            column![
                text(pick(lang, "Einstellungen & Updates", "Settings & Updates"))
                    .size(16)
                    .color(tokens.text),
                text(pick(
                    lang,
                    "Sicherheitsnetz, Intelligente Automatik, Pfade, Medien-Tools & Updates.",
                    "Safety guardrails, Smart Automation, paths, media tools & updates.",
                ))
                .size(12)
                .color(tokens.text_muted),
            ]
            .spacing(2)
            .width(Length::Fill),
            button(
                row![
                    render_icon(Icon::Workflow, 13.0, tokens.text),
                    text(pick(lang, "Wie funktioniert die Logik?", "How Does It Work?")).size(12),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 11])
            .style(secondary_button_style(tokens))
            .on_press(SettingsMsg::OpenPipeline),
            save_btn,
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([12, 16])
    .style(card_style(tokens));

    let mut root = Column::new().spacing(14).push(header);

    if let Some((msg, is_err)) = &state.save_message {
        root = root.push(
            container(text(msg.as_str()).size(12).color(if *is_err {
                tokens.status_err
            } else {
                tokens.status_ok
            }))
            .width(Length::Fill)
            .padding([8, 12])
            .style(banner_style(
                tokens,
                if *is_err { Tone::Err } else { Tone::Ok },
            )),
        );
    }

    // 1. Betriebsmodus & Datensicherheit
    let sec1 = section_card(
        pick(
            lang,
            "Betriebsmodus & Datensicherheit",
            "Operation Mode & Data Safety",
        ),
        column![
            row![
                checkbox(draft.dry_run)
                    .label(pick(
                        lang,
                        "Testmodus (Dry-Run) aktiv – Originale werden niemals gelöscht",
                        "Dry-Run Mode active – Originals are never deleted",
                    ))
                    .on_toggle(SettingsMsg::ToggleDryRun)
                    .size(15)
                    .text_size(12)
                    .style(checkbox_style(tokens)),
                help_tip(
                    pick(
                        lang,
                        "Sicherheitsnetz (empfohlen zum Testen): Neue Videos werden zusätzlich erstellt, Originale bleiben unberührt.",
                        "Safety net (recommended for testing): Encodes are written alongside originals without deleting anything."
                    ),
                    tokens
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            row![
                checkbox(!draft.dry_run && draft.replace_originals)
                    .label(pick(
                        lang,
                        "Originale nach Verifizierung sicher ersetzen (mit Größenvergleich)",
                        "Safely replace originals after verification (with size check)",
                    ))
                    .on_toggle(SettingsMsg::ToggleReplaceOriginals)
                    .size(15)
                    .text_size(12)
                    .style(checkbox_style(tokens)),
                help_tip(
                    pick(
                        lang,
                        "Löscht das Original erst ganz am Ende, wenn Laufzeit, Videoende, Tonspuren und Platzersparnis stimmen und die neue Datei vollständig auf dem Laufwerk liegt.",
                        "Only deletes the original at the very end, once duration, end of video, audio tracks and savings check out and the new file is completely on the drive."
                    ),
                    tokens
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            row![
                checkbox(draft.delete_corrupt_files)
                    .label(pick(
                        lang,
                        "Defekte, unlesbare Videos endgültig löschen (kein Papierkorb!)",
                        "Permanently delete corrupt, unreadable videos (no recycle bin!)",
                    ))
                    .on_toggle(SettingsMsg::ToggleDeleteCorrupt)
                    .size(15)
                    .text_size(12)
                    .style(checkbox_style(tokens)),
                help_tip(
                    pick(
                        lang,
                        "Nur für Dateien, die sich nicht abspielen lassen, z. B. „moov atom not found“, kaputter MKV-Kopf oder eine Datei nur aus Nullbytes (abgebrochener Download). Vor dem Löschen prüft Bitcrimp die Datei neu mit ffprobe und ffmpeg; beide müssen scheitern. Nie gelöscht wird bei Laufwerks- oder Zugriffsfehlern, bei Dateien jünger als 24 Stunden und im Testmodus. Jede Löschung steht mit Pfad und Grund im Verlauf. Achtung: Auf NAS-Freigaben gibt es keinen Papierkorb, die Datei ist danach wirklich weg.",
                        "Only for files that cannot be played, e.g. \"moov atom not found\", a broken MKV header or a file of nothing but zero bytes (aborted download). Before deleting, Bitcrimp checks the file again with ffprobe and ffmpeg; both must fail. Never deletes on drive or access errors, files younger than 24 hours, or in Dry-Run mode. Every deletion is logged in the history with path and reason. Warning: network shares have no recycle bin, the file is really gone.",
                    ),
                    tokens
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            field_block(
                pick(
                    lang,
                    "Optionaler Zielordner im Testmodus (leer = neben Original)",
                    "Optional Dry-Run output folder (empty = next to original)",
                ),
                pick(
                    lang,
                    "Bleibt das Feld leer, landet die Testdatei direkt im selben Ordner wie das Original. Mit Ordnerpfad werden alle Testdateien zentral dort abgelegt.",
                    "When left empty, the test file is placed in the same folder as the original. With a folder path set, all test outputs go there.",
                ),
                row![
                    text_input(
                        pick(lang, "z. B. D:\\Bitcrimp_Testausgabe", "e.g. D:\\Bitcrimp_DryRun"),
                        &draft.dry_run_output_dir,
                    )
                    .on_input(SettingsMsg::DryRunOutputDirChanged)
                    .size(12)
                    .padding([6, 9])
                    .width(Length::Fill)
                    .style(text_input_style(tokens)),
                    browse_btn(FolderPickerTarget::DryRunOutputDir, lang, tokens),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
                tokens,
            ),
        ]
        .spacing(10),
        tokens,
    );
    root = root.push(sec1);

    // 2. Intelligente Automatik + Encoder-Erkennung
    let codec_opts = vec![
        SelectOption(
            VideoCodec::Av1,
            pick(lang, "AV1 (Empfohlen – beste Ersparnis)", "AV1 (Recommended – best savings)"),
        ),
        SelectOption(
            VideoCodec::Hevc,
            pick(lang, "HEVC / H.265 (ideal für ältere GPUs)", "HEVC / H.265 (great for older GPUs)"),
        ),
        SelectOption(
            VideoCodec::H264,
            pick(lang, "H.264 / AVC (maximale Kompatibilität)", "H.264 / AVC (maximum compatibility)"),
        ),
    ];
    let cur_codec = codec_opts.iter().find(|o| o.0 == draft.video_codec).cloned();

    let backend_opts = vec![
        SelectOption(
            EncoderBackend::Auto,
            pick(lang, "Automatisch (NVENC → QSV → AMF → CPU)", "Auto (NVENC → QSV → AMF → CPU)"),
        ),
        SelectOption(EncoderBackend::Nvenc, "NVIDIA NVENC"),
        SelectOption(EncoderBackend::Qsv, "Intel Quick Sync (QSV)"),
        SelectOption(EncoderBackend::Amf, "AMD AMF"),
        SelectOption(
            EncoderBackend::Cpu,
            pick(lang, "CPU (Software-Encoding)", "CPU (Software Encoding)"),
        ),
    ];
    let cur_backend = backend_opts
        .iter()
        .find(|o| o.0 == draft.encoder_backend)
        .cloned();

    let format_opts = vec![
        SelectOption(
            OutputFormat::Mkv,
            pick(lang, "MKV (Matroska · Empfohlen)", "MKV (Matroska · Recommended)"),
        ),
        SelectOption(
            OutputFormat::Mp4,
            pick(lang, "MP4 (Geräte-Kompatibilität)", "MP4 (Device Compatibility)"),
        ),
    ];
    let cur_format = format_opts
        .iter()
        .find(|o| o.0 == draft.output_format)
        .cloned();

    let audio_opts = vec![
        SelectOption(
            AudioMode::Auto,
            pick(lang, "Smart-Modus (Empfohlen)", "Smart Mode (Recommended)"),
        ),
        SelectOption(
            AudioMode::Passthrough,
            pick(lang, "Immer unverändert lassen (Passthrough)", "Always keep unchanged (Passthrough)"),
        ),
        SelectOption(
            AudioMode::Opus96,
            pick(lang, "Immer stark komprimieren (Stereo, Opus 96k)", "Always compress strongly (stereo, Opus 96k)"),
        ),
    ];
    let cur_audio = audio_opts.iter().find(|o| o.0 == draft.audio_mode).cloned();

    let surround_opts = vec![
        SelectOption(
            SmartAudioSurround::Copy,
            pick(lang, "5.1 / 7.1 unverändert lassen (Empfohlen)", "Keep 5.1 / 7.1 unchanged (Recommended)"),
        ),
        SelectOption(
            SmartAudioSurround::Opus,
            pick(lang, "5.1 / 7.1 in Opus komprimieren (256k / 320k)", "Compress 5.1 / 7.1 to Opus (256k / 320k)"),
        ),
    ];
    let cur_surround = surround_opts
        .iter()
        .find(|o| o.0 == draft.smart_audio_surround)
        .cloned();

    let speed_opts = vec![
        SelectOption(
            SearchSpeed::Balanced,
            pick(lang, "Ausgewogen (Empfohlen · 3–5 Stichproben)", "Balanced (Recommended · 3–5 samples)"),
        ),
        SelectOption(
            SearchSpeed::Fast,
            pick(lang, "Schnell (max. Tempo · 3 Stichproben)", "Fast (max speed · 3 samples)"),
        ),
        SelectOption(
            SearchSpeed::Thorough,
            pick(lang, "Gründlich (höchste Genauigkeit · 3–8 Stichproben)", "Thorough (highest accuracy · 3–8 samples)"),
        ),
    ];
    let cur_speed = speed_opts.iter().find(|o| o.0 == draft.search_speed).cloned();

    let (preview_enc, preview_avail) = resolve_preview_encoder(
        draft.video_codec,
        draft.encoder_backend,
        state.encoder_caps.as_ref(),
    );

    let mut enc_chips = Row::new().spacing(6).align_y(Alignment::Center);
    if let Some(caps) = &state.encoder_caps {
        for e in caps.encoders.iter().filter(|e| e.available).take(8) {
            enc_chips = enc_chips.push(badge(
                e.encoder.clone(),
                if e.encoder == preview_enc {
                    Tone::Accent
                } else {
                    Tone::Neutral
                },
                tokens,
            ));
        }
    }

    let mut refresh_enc_btn = button(
        row![
            render_icon(Icon::Refresh, 12.0, tokens.text),
            text(if state.checking_encoders {
                pick(lang, "Prüfe...", "Checking...")
            } else {
                pick(lang, "Hardware neu prüfen", "Re-check Hardware")
            })
            .size(11),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([4, 9])
    .style(secondary_button_style(tokens));
    if !state.checking_encoders {
        refresh_enc_btn = refresh_enc_btn.on_press(SettingsMsg::RefreshEncoders);
    }

    let mut enc_box_col = column![
        row![
            text(pick(lang, "Aktiver Encoder:", "Active encoder:"))
                .size(12)
                .color(tokens.text_muted),
            badge(preview_enc.clone(), Tone::Accent, tokens),
            badge(
                if preview_avail {
                    pick(lang, "Bereit", "Ready")
                } else {
                    pick(lang, "Nicht unterstützt", "Not supported")
                },
                if preview_avail { Tone::Ok } else { Tone::Warn },
                tokens,
            ),
            Space::new().width(Length::Fill),
            refresh_enc_btn,
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        row![
            text(pick(lang, "Erkannt:", "Detected:"))
                .size(11)
                .color(tokens.text_muted),
            enc_chips,
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(8);

    if !preview_avail {
        enc_box_col = enc_box_col.push(
            text(pick(
                lang,
                "Hinweis: Dieser Encoder wird auf der aktuellen Hardware nicht unterstützt. Wähle 'Automatisch', 'HEVC' oder 'CPU'.",
                "Note: This encoder is not supported on the current hardware. Pick 'Auto', 'HEVC', or 'CPU'."
            ))
            .size(11)
            .color(tokens.status_warn),
        );
    }

    let surround_control: Element<'a, SettingsMsg> = if draft.audio_mode == AudioMode::Auto {
        pick_list(surround_opts, cur_surround, |o| {
            SettingsMsg::SmartAudioSurroundChanged(o.0)
        })
        .text_size(12)
        .padding([6, 10])
        .width(Length::Fill)
        .style(pick_list_style(tokens))
        .menu_style(menu_style(tokens))
        .into()
    } else {
        container(
            text(
                cur_surround
                    .map(|o| o.1)
                    .unwrap_or("—"),
            )
            .size(12)
            .color(tokens.text_muted),
        )
        .width(Length::Fill)
        .padding([6, 10])
        .style(subtle_card_style(tokens))
        .into()
    };

    let audio_lang_presets = row![
        preset_chip(pick(lang, "Alle", "All"), "", &state.keep_audio_langs_input, SettingsMsg::KeepAudioLangsChanged, tokens),
        preset_chip(pick(lang, "Deutsch", "German"), "de", &state.keep_audio_langs_input, SettingsMsg::KeepAudioLangsChanged, tokens),
        preset_chip("DE + EN", "de, en", &state.keep_audio_langs_input, SettingsMsg::KeepAudioLangsChanged, tokens),
        preset_chip(pick(lang, "Englisch", "English"), "en", &state.keep_audio_langs_input, SettingsMsg::KeepAudioLangsChanged, tokens),
    ]
    .spacing(5);

    let sub_lang_presets = row![
        preset_chip(pick(lang, "Alle", "All"), "", &state.keep_subtitle_langs_input, SettingsMsg::KeepSubtitleLangsChanged, tokens),
        preset_chip(pick(lang, "Deutsch", "German"), "de", &state.keep_subtitle_langs_input, SettingsMsg::KeepSubtitleLangsChanged, tokens),
        preset_chip("DE + EN", "de, en", &state.keep_subtitle_langs_input, SettingsMsg::KeepSubtitleLangsChanged, tokens),
        preset_chip(pick(lang, "Keine", "None"), "none", &state.keep_subtitle_langs_input, SettingsMsg::KeepSubtitleLangsChanged, tokens),
    ]
    .spacing(5);

    let sec2 = section_card(
        pick(
            lang,
            "Intelligente Automatik (Empfohlen)",
            "Smart Automation (Recommended)",
        ),
        column![
            container(
                row![
                    render_icon(Icon::Info, 14.0, tokens.accent),
                    text(pick(
                        lang,
                        "Bitcrimp wählt pro Video automatisch den sparsamsten CQ-Wert für maximale Nähe zum Original, erkennt Halbbilder (Interlacing) und schützt deine Laufwerke sowie deinen GPU-Speicher.",
                        "Bitcrimp automatically finds the most efficient CQ value per video to stay visually close to the original, detects interlacing, and protects your drives and GPU VRAM."
                    ))
                    .size(12)
                    .color(tokens.text_muted),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 10])
            .style(subtle_card_style(tokens)),
            row![
                field_block(
                    pick(lang, "Ziel-Codec", "Target Codec"),
                    pick(
                        lang,
                        "AV1 spart am meisten Speicherplatz (empfohlen). HEVC wird auch von älteren Grafikkarten per Hardware unterstützt; H.264 bietet maximale Kompatibilität.",
                        "AV1 delivers the highest space savings (recommended). HEVC works on older GPUs; H.264 offers maximum compatibility."
                    ),
                    pick_list(codec_opts, cur_codec, |o| SettingsMsg::VideoCodecChanged(o.0))
                        .text_size(12)
                        .padding([6, 10])
                        .width(Length::Fill)
                        .style(pick_list_style(tokens))
                        .menu_style(menu_style(tokens))
                        .into(),
                    tokens,
                ),
                field_block(
                    pick(lang, "Hardware / Encoder", "Hardware / Encoder"),
                    pick(
                        lang,
                        "Automatisch wählt die schnellste funktionierende Hardware auf diesem PC (NVENC → QSV → AMF → CPU).",
                        "Auto automatically picks the fastest working encoder on this PC (NVENC → QSV → AMF → CPU)."
                    ),
                    pick_list(backend_opts, cur_backend, |o| {
                        SettingsMsg::EncoderBackendChanged(o.0)
                    })
                    .text_size(12)
                    .padding([6, 10])
                    .width(Length::Fill)
                    .style(pick_list_style(tokens))
                    .menu_style(menu_style(tokens))
                    .into(),
                    tokens,
                ),
            ]
            .spacing(12)
            .width(Length::Fill),
            row![
                field_block(
                    pick(lang, "Zielformat (Container)", "Output Container"),
                    pick(
                        lang,
                        "MKV behält alle Audio- und Untertitelformate (inkl. Blu-ray-Untertitel). MP4 bietet maximale Geräte-Kompatibilität (+faststart & hvc1).",
                        "MKV keeps all audio & subtitle formats (including PGS/VobSub). MP4 maximizes device compatibility (+faststart & hvc1)."
                    ),
                    pick_list(format_opts, cur_format, |o| {
                        SettingsMsg::OutputFormatChanged(o.0)
                    })
                    .text_size(12)
                    .padding([6, 10])
                    .width(Length::Fill)
                    .style(pick_list_style(tokens))
                    .menu_style(menu_style(tokens))
                    .into(),
                    tokens,
                ),
                field_block(
                    pick(lang, "Voranalyse-Tempo", "Sample Search Speed"),
                    pick(
                        lang,
                        "Ausgewogen nutzt 3–5 kurze Stichproben und verkürzt die Analyse um ~8–15×. Ausgewogen und Gründlich suchen außerdem in Viertelstufen, wenn der Encoder das kann (z. B. NVIDIA): im Schnitt 3–4 % kleinere Dateien.",
                        "Balanced uses 3–5 short samples and cuts analysis time by ~8–15x. Balanced and Thorough also search in quarter steps if the encoder supports it (e.g. NVIDIA): files are 3–4% smaller on average."
                    ),
                    pick_list(speed_opts, cur_speed, |o| SettingsMsg::SearchSpeedChanged(o.0))
                        .text_size(12)
                        .padding([6, 10])
                        .width(Length::Fill)
                        .style(pick_list_style(tokens))
                        .menu_style(menu_style(tokens))
                        .into(),
                    tokens,
                ),
            ]
            .spacing(12)
            .width(Length::Fill),
            row![
                field_block(
                    pick(lang, "Tonspur-Modus", "Audio Mode"),
                    pick(
                        lang,
                        "Smart-Modus kopiert bereits effizientes Audio (Opus/AAC) 1:1 und wandelt nur große Spuren sauber um.",
                        "Smart Mode copies already efficient audio (Opus/AAC) 1:1 and only converts oversized tracks."
                    ),
                    pick_list(audio_opts, cur_audio, |o| SettingsMsg::AudioModeChanged(o.0))
                        .text_size(12)
                        .padding([6, 10])
                        .width(Length::Fill)
                        .style(pick_list_style(tokens))
                        .menu_style(menu_style(tokens))
                        .into(),
                    tokens,
                ),
                field_block(
                    pick(lang, "Surround-Ton im Smart-Modus", "Surround Sound in Smart Mode"),
                    pick(
                        lang,
                        "Legt fest, ob 5.1/7.1-Spuren für Heimkino-Anlagen unangetastet bleiben oder nach Opus komprimiert werden.",
                        "Controls whether 5.1/7.1 surround tracks stay untouched for AVR/home theater or compress to Opus."
                    ),
                    surround_control,
                    tokens,
                ),
            ]
            .spacing(12)
            .width(Length::Fill),
            row![
                field_block(
                    pick(lang, "Tonspuren-Sprachfilter (optional)", "Audio Language Filter (optional)"),
                    pick(
                        lang,
                        "Leer = alle Tonspuren behalten. Bei z. B. 'de, en' werden andere Sprachen entfernt. Stumm-Schutz: Passt keine Spur, bleiben alle erhalten.",
                        "Empty = keep all audio tracks. E.g. 'de, en' removes other languages. Mute guard: if no track matches, all are kept."
                    ),
                    column![
                        text_input(
                            pick(lang, "Leer = alle (z. B. de, en)", "Empty = all (e.g. de, en)"),
                            &state.keep_audio_langs_input,
                        )
                        .on_input(SettingsMsg::KeepAudioLangsChanged)
                        .size(12)
                        .padding([6, 9])
                        .style(text_input_style(tokens)),
                        audio_lang_presets,
                    ]
                    .spacing(6)
                    .into(),
                    tokens,
                ),
                field_block(
                    pick(lang, "Untertitel-Sprachfilter (optional)", "Subtitle Language Filter (optional)"),
                    pick(
                        lang,
                        "Leer = alle behalten, 'de, en' = nur diese Sprachen, 'none' = alle Untertitel entfernen.",
                        "Empty = keep all, 'de, en' = only these languages, 'none' = strip all subtitles."
                    ),
                    column![
                        text_input(
                            pick(lang, "Leer = alle (z. B. de, en oder none)", "Empty = all (e.g. de, en or none)"),
                            &state.keep_subtitle_langs_input,
                        )
                        .on_input(SettingsMsg::KeepSubtitleLangsChanged)
                        .size(12)
                        .padding([6, 9])
                        .style(text_input_style(tokens)),
                        sub_lang_presets,
                    ]
                    .spacing(6)
                    .into(),
                    tokens,
                ),
            ]
            .spacing(12)
            .width(Length::Fill),
            row![
                checkbox(draft.preserve_hdr_metadata)
                    .label(pick(
                        lang,
                        "HDR-Farbraum (HDR10 / HLG / BT.2020) automatisch erhalten",
                        "Preserve HDR color metadata (HDR10 / HLG / BT.2020) automatically",
                    ))
                    .on_toggle(SettingsMsg::PreserveHdrChanged)
                    .size(15)
                    .text_size(12)
                    .style(checkbox_style(tokens)),
                help_tip(
                    pick(
                        lang,
                        "Übernimmt erkannte statische HDR10/HLG/BT.2020-Farbmetadaten in 10-Bit-Encodes. Dynamisches Dolby Vision (RPU) wird beim Neukodieren über FFmpeg/ab-av1 nicht übernommen; DV-Dateien (meist HEVC) bleiben dank „Codecs überspringen: av1, hevc“ standardmäßig unangetastet.",
                        "Preserves detected static HDR10/HLG/BT.2020 color metadata in 10-bit encodes. Dynamic Dolby Vision (RPU) is not carried over when re-encoding via FFmpeg/ab-av1; DV files (usually HEVC) remain untouched by default via 'Skip Codecs: av1, hevc'."
                    ),
                    tokens
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            weak_scenes_row(draft, lang, tokens),
            film_grain_row(draft.restore_film_grain, state.downloading_tool.as_deref(), lang, tokens),
            container(enc_box_col)
                .width(Length::Fill)
                .padding(10)
                .style(subtle_card_style(tokens)),
        ]
        .spacing(12),
        tokens,
    );
    root = root.push(sec2);

    // 3. Sprache & Erscheinungsbild
    let lang_opts = vec![
        SelectOption(AppLanguage::De, "Deutsch"),
        SelectOption(AppLanguage::En, "English"),
    ];
    let cur_lang = lang_opts.iter().find(|o| o.0 == draft.language).cloned();

    let theme_opts = vec![
        SelectOption(
            ThemePreference::System,
            pick(lang, "Windows-Systemtheme (Automatisch)", "Windows System Theme (Auto)"),
        ),
        SelectOption(ThemePreference::Light, pick(lang, "Hell", "Light")),
        SelectOption(ThemePreference::Dark, pick(lang, "Dunkel", "Dark")),
    ];
    let cur_theme = theme_opts.iter().find(|o| o.0 == draft.theme).cloned();

    let sec3 = section_card(
        pick(lang, "Sprache & Erscheinungsbild", "Language & Appearance"),
        row![
            field_block(
                pick(lang, "Oberflächensprache", "Interface Language"),
                pick(
                    lang,
                    "Schaltet die gesamte App inklusive Erklärungen, Tooltips und Zahlenformaten um.",
                    "Switches the entire UI including explanations, tooltips, and number formatting."
                ),
                pick_list(lang_opts, cur_lang, |o| SettingsMsg::LanguageChanged(o.0))
                    .text_size(12)
                    .padding([6, 10])
                    .width(Length::Fill)
                    .style(pick_list_style(tokens))
                    .menu_style(menu_style(tokens))
                    .into(),
                tokens,
            ),
            field_block(
                pick(lang, "Farbschema", "Color Theme"),
                pick(
                    lang,
                    "Folgt standardmäßig automatisch deinem Windows-Light/Dark-Modus.",
                    "Automatically follows your Windows light/dark theme by default."
                ),
                pick_list(theme_opts, cur_theme, |o| SettingsMsg::ThemeChanged(o.0))
                    .text_size(12)
                    .padding([6, 10])
                    .width(Length::Fill)
                    .style(pick_list_style(tokens))
                    .menu_style(menu_style(tokens))
                    .into(),
                tokens,
            ),
        ]
        .spacing(12)
        .width(Length::Fill),
        tokens,
    );
    root = root.push(sec3);

    // 4. Arbeitsordner (Temp-Speicher)
    let mut storage_col = column![
        field_block(
            pick(lang, "Temporärer Arbeitsordner (SSD)", "Temporary Working Folder (SSD)"),
            pick(
                lang,
                "Bitcrimp prüft die Qualität automatisch im freien System-RAM und puffert dort auch Quelldateien. Hier landet nur noch die fertige Ausgabedatei (oder übergroße Dateien als Fallback).",
                "Bitcrimp automatically runs quality search and source buffering in free system RAM. Only the final output file (or oversized fallback files) is staged here."
            ),
            row![
                text_input(r"C:\Temp_Encode", &draft.ssd_fallback_path)
                    .on_input(SettingsMsg::SsdFallbackPathChanged)
                    .size(12)
                    .padding([6, 9])
                    .width(Length::Fill)
                    .style(text_input_style(tokens)),
                browse_btn(FolderPickerTarget::SsdFallbackPath, lang, tokens),
            ]
            .spacing(8)
            .into(),
            tokens,
        ),
        row![
            button(
                row![
                    render_icon(Icon::Trash, 13.0, tokens.text),
                    text(pick(
                        lang,
                        "Verwaiste Temp-Ordner aufräumen",
                        "Clean up orphaned temp folders"
                    ))
                    .size(12),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 11])
            .style(secondary_button_style(tokens))
            .on_press(SettingsMsg::CleanupTempFiles),
            help_tip(
                pick(
                    lang,
                    "Löscht liegengebliebene mp_job_*-Arbeitsordner im temporären Arbeitsordner.",
                    "Deletes leftover mp_job_* working folders in the temporary working folder."
                ),
                tokens
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    ]
    .spacing(10);

    if let Some(msg) = &state.cleanup_message {
        storage_col = storage_col.push(text(msg.as_str()).size(12).color(tokens.text_muted));
    }

    root = root.push(section_card(
        pick(
            lang,
            "Arbeitsordner (Temp-Speicher)",
            "Working Directory (Temp Storage)",
        ),
        storage_col,
        tokens,
    ));

    // 5. Externe Medien-Tools
    let mut check_tools_btn = button(
        row![
            render_icon(Icon::Refresh, 12.0, tokens.text),
            text(if state.checking_tools {
                pick(lang, "Prüfe...", "Checking...")
            } else {
                pick(lang, "Auf Updates prüfen", "Check for Updates")
            })
            .size(12),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([5, 10])
    .style(secondary_button_style(tokens));
    if !state.checking_tools {
        check_tools_btn = check_tools_btn.on_press(SettingsMsg::CheckTools);
    }

    let ab_highlight = state.tools_status.as_ref().is_some_and(|ts| {
        matches!(
            ts.ab_av1.update_state,
            ToolUpdateState::Missing | ToolUpdateState::UpdateAvailable
        )
    });
    let ff_highlight = state.tools_status.as_ref().is_some_and(|ts| {
        matches!(
            ts.ffmpeg.update_state,
            ToolUpdateState::Missing | ToolUpdateState::UpdateAvailable
        ) || matches!(
            ts.ffprobe.update_state,
            ToolUpdateState::Missing | ToolUpdateState::UpdateAvailable
        )
    });

    let dl_ab_av1 = dl_tool_btn(
        "ab-av1",
        "ab-av1",
        state.downloading_tool.as_deref(),
        ab_highlight,
        lang,
        tokens,
    );
    let dl_ffmpeg = dl_tool_btn(
        "ffmpeg",
        "FFmpeg + ffprobe",
        state.downloading_tool.as_deref(),
        ff_highlight,
        lang,
        tokens,
    );

    let mut tools_col = Column::new().spacing(10).push(
        row![check_tools_btn, dl_ab_av1, dl_ffmpeg]
            .spacing(8)
            .align_y(Alignment::Center),
    );
    if let Some((msg, is_err)) = &state.tool_message {
        tools_col = tools_col.push(
            container(text(msg.as_str()).size(12).color(if *is_err {
                tokens.status_err
            } else {
                tokens.status_ok
            }))
            .width(Length::Fill)
            .padding([8, 12])
            .style(banner_style(
                tokens,
                if *is_err { Tone::Err } else { Tone::Ok },
            )),
        );
    }

    let mut tools_table = Column::new().push(
        container(
            row![
                text("Tool").size(12).color(tokens.text_muted).width(Length::Fixed(80.0)),
                text("Status").size(12).color(tokens.text_muted).width(Length::Fixed(150.0)),
                text(pick(lang, "Installiert", "Installed"))
                    .size(12)
                    .color(tokens.text_muted)
                    .width(Length::FillPortion(1)),
                text(pick(lang, "Neueste", "Latest"))
                    .size(12)
                    .color(tokens.text_muted)
                    .width(Length::FillPortion(1)),
                text(pick(lang, "Aktiver Pfad", "Active Path"))
                    .size(12)
                    .color(tokens.text_muted)
                    .width(Length::FillPortion(3)),
            ]
            .spacing(8),
        )
        .width(Length::Fill)
        .padding([7, 10])
        .style(table_header_style(tokens)),
    );

    if let Some(ts) = &state.tools_status {
        let rows = [&ts.ab_av1, &ts.ffmpeg, &ts.ffprobe];
        for (idx, info) in rows.iter().enumerate() {
            let (status_label, status_tone) = match info.update_state {
                ToolUpdateState::UpToDate => (pick(lang, "Aktuell", "Up to date"), Tone::Ok),
                ToolUpdateState::UpdateAvailable => {
                    (pick(lang, "Update verfügbar", "Update available"), Tone::Warn)
                }
                ToolUpdateState::NotChecked => (
                    pick(lang, "Installiert (ungeprüft)", "Installed (unchecked)"),
                    Tone::Neutral,
                ),
                ToolUpdateState::CheckFailed => (
                    pick(lang, "Installiert (Offline)", "Installed (Offline)"),
                    Tone::Warn,
                ),
                ToolUpdateState::Missing => (pick(lang, "Fehlt", "Missing"), Tone::Err),
            };
            let installed_txt = info
                .installed_version
                .as_deref()
                .or(info.version.as_deref())
                .unwrap_or("—");
            let latest_txt = info.latest_version.as_deref().unwrap_or(
                if info.update_state == ToolUpdateState::CheckFailed {
                    pick(lang, "Fehler", "Error")
                } else {
                    "—"
                },
            );
            let latest_color = if info.update_state == ToolUpdateState::UpdateAvailable {
                tokens.status_warn
            } else {
                tokens.text_muted
            };

            tools_table = tools_table.push(
                container(
                    row![
                        text(&info.name)
                            .size(12)
                            .font(MONO_FONT)
                            .color(tokens.text)
                            .width(Length::Fixed(80.0)),
                        container(badge(status_label, status_tone, tokens))
                            .width(Length::Fixed(150.0)),
                        text(installed_txt)
                            .size(11)
                            .font(MONO_FONT)
                            .color(tokens.text_muted)
                            .width(Length::FillPortion(1)),
                        text(latest_txt)
                            .size(11)
                            .font(MONO_FONT)
                            .color(latest_color)
                            .width(Length::FillPortion(1)),
                        text(info.path.as_deref().unwrap_or("—"))
                            .size(11)
                            .font(MONO_FONT)
                            .color(tokens.text_muted)
                            .width(Length::FillPortion(3)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .style(table_row_style(tokens, false, idx % 2 == 1)),
            );
        }
    }

    tools_col = tools_col.push(
        container(tools_table)
            .width(Length::Fill)
            .style(subtle_card_style(tokens)),
    );

    root = root.push(section_card(
        pick(
            lang,
            "Externe Medien-Tools (ffmpeg, ffprobe, ab-av1)",
            "External Media Tools (ffmpeg, ffprobe, ab-av1)",
        ),
        tools_col,
        tokens,
    ));

    // 6. Einklappbarer Expertenbereich
    let metric_opts = vec![
        SelectOption(QualityMetric::Vmaf, "VMAF (v0.6.1)"),
        SelectOption(QualityMetric::Xpsnr, "XPSNR"),
    ];
    let cur_metric = metric_opts
        .iter()
        .find(|o| o.0 == draft.quality_metric)
        .cloned();

    let prof_opts = vec![
        SelectOption(
            EncoderProfile::Uhq,
            pick(lang, "UHQ / Slow (maximale Qualität)", "UHQ / Slow (maximum quality)"),
        ),
        SelectOption(
            EncoderProfile::Hq,
            pick(lang, "HQ / Medium (schneller)", "HQ / Medium (faster)"),
        ),
    ];
    let cur_prof = prof_opts
        .iter()
        .find(|o| o.0 == draft.encoder_profile)
        .cloned();

    let adv_toggle = button(
        row![
            render_icon(
                if state.advanced_open {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                },
                14.0,
                tokens.text_muted,
            ),
            text(pick(
                lang,
                "Für Fortgeschrittene (Qualitätsziele, Worker & Tool-Pfade)",
                "Advanced Settings (Quality Targets, Workers & Tool Paths)",
            ))
            .size(13)
            .color(tokens.text),
            Space::new().width(Length::Fill),
            text(pick(
                lang,
                "Standardwerte bereits optimal · Nur bei Bedarf anpassen",
                "Defaults are already tuned · Adjust only if needed",
            ))
            .size(11)
            .color(tokens.text_muted),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([11, 14])
    .style(secondary_button_style(tokens))
    .on_press(SettingsMsg::ToggleAdvanced);

    let mut adv_col = Column::new().spacing(0).push(adv_toggle);
    if state.advanced_open {
        let target_lbl = match draft.quality_metric {
            QualityMetric::Vmaf => pick(lang, "VMAF-Zielwert (z. B. 95)", "VMAF Target (e.g. 95)"),
            QualityMetric::Xpsnr => pick(lang, "XPSNR-Zielwert (z. B. 42.0)", "XPSNR Target (e.g. 42.0)"),
        };
        let aq_disabled = !matches!(
            draft.encoder_backend,
            EncoderBackend::Auto | EncoderBackend::Nvenc
        );

        let aq_control: Element<'a, SettingsMsg> = if aq_disabled {
            container(
                text(&state.aq_strength_input)
                    .size(12)
                    .font(MONO_FONT)
                    .color(tokens.text_muted),
            )
            .width(Length::Fill)
            .padding([6, 9])
            .style(subtle_card_style(tokens))
            .into()
        } else {
            text_input("8", &state.aq_strength_input)
                .on_input(SettingsMsg::AqStrengthInputChanged)
                .size(12)
                .padding([6, 9])
                .style(text_input_style(tokens))
                .into()
        };

        let adv_body = column![
            row![
                field_block(
                    pick(lang, "Qualitätsmetrik", "Quality Metric"),
                    pick(
                        lang,
                        "VMAF bewertet das Bild nah am menschlichen Auge; XPSNR ist eine schnelle Alternative.",
                        "VMAF models human perception; XPSNR is a fast mathematical alternative."
                    ),
                    pick_list(metric_opts, cur_metric, |o| {
                        SettingsMsg::QualityMetricChanged(o.0)
                    })
                    .text_size(12)
                    .padding([6, 10])
                    .width(Length::Fill)
                    .style(pick_list_style(tokens))
                    .menu_style(menu_style(tokens))
                    .into(),
                    tokens,
                ),
                field_block(
                    target_lbl,
                    pick(
                        lang,
                        "Höher = näher am Original, aber größer. Ab 95 ist praktisch kein Unterschied zum Original sichtbar, 94 spart mehr Platz.",
                        "Higher = closer to the original but larger. From 95 on there is practically no visible difference, 94 saves more space."
                    ),
                    text_input("95", &state.quality_target_input)
                        .on_input(SettingsMsg::QualityTargetInputChanged)
                        .size(12)
                        .padding([6, 9])
                        .style(text_input_style(tokens))
                        .into(),
                    tokens,
                ),
            ]
            .spacing(12)
            .width(Length::Fill),
            row![
                field_block(
                    pick(lang, "Mindestersparnis (%)", "Minimum Savings (%)"),
                    pick(
                        lang,
                        "Videos unter dieser Ersparnis werden zum Schutz übersprungen und nicht kodiert.",
                        "Videos saving less than this percentage are skipped to protect originals."
                    ),
                    text_input("12", &state.min_savings_input)
                        .on_input(SettingsMsg::MinSavingsInputChanged)
                        .size(12)
                        .padding([6, 9])
                        .style(text_input_style(tokens))
                        .into(),
                    tokens,
                ),
                field_block(
                    pick(lang, "Encoder-Profil", "Encoder Profile"),
                    pick(
                        lang,
                        "UHQ nutzt maximale Detailtreue; HQ kodiert etwas schneller.",
                        "UHQ maximizes detail retention; HQ encodes faster."
                    ),
                    pick_list(prof_opts, cur_prof, |o| {
                        SettingsMsg::EncoderProfileChanged(o.0)
                    })
                    .text_size(12)
                    .padding([6, 10])
                    .width(Length::Fill)
                    .style(pick_list_style(tokens))
                    .menu_style(menu_style(tokens))
                    .into(),
                    tokens,
                ),
            ]
            .spacing(12)
            .width(Length::Fill),
            row![
                field_block(
                    pick(lang, "AQ-Stärke (NVENC 1–15)", "AQ Strength (NVENC 1–15)"),
                    pick(
                        lang,
                        "Nur für NVIDIA NVENC. Steuert Detail- und Flächenverteilung (Standard 8).",
                        "NVIDIA NVENC only. Controls spatial detail allocation (default 8)."
                    ),
                    aq_control,
                    tokens,
                ),
                field_block(
                    pick(lang, "Codecs überspringen (kommagetrennt)", "Skip Codecs (comma-separated)"),
                    pick(
                        lang,
                        "Quell-Codecs, die direkt übersprungen werden (Standard: av1, hevc).",
                        "Source codecs skipped right away (default: av1, hevc)."
                    ),
                    text_input("av1, hevc", &state.skip_codecs_input)
                        .on_input(SettingsMsg::SkipCodecsInputChanged)
                        .size(12)
                        .padding([6, 9])
                        .style(text_input_style(tokens))
                        .into(),
                    tokens,
                ),
            ]
            .spacing(12)
            .width(Length::Fill),
            row![
                field_block(
                    pick(lang, "Max. 4K-Worker (VRAM- & RAM-Schutz)", "Max 4K Workers (VRAM & RAM Guard)"),
                    pick(
                        lang,
                        "Begrenzt gleichzeitige 4K-Encodes; der Scheduler schützt zusätzlich freien VRAM und System-RAM.",
                        "Caps concurrent 4K encodes; the scheduler also guards free GPU VRAM and system RAM."
                    ),
                    text_input("2", &state.max_workers_4k_input)
                        .on_input(SettingsMsg::MaxWorkers4kInputChanged)
                        .size(12)
                        .padding([6, 9])
                        .style(text_input_style(tokens))
                        .into(),
                    tokens,
                ),
                field_block(
                    pick(lang, "Max. HD-Worker (<= 1080p)", "Max HD Workers (<= 1080p)"),
                    pick(
                        lang,
                        "Maximale parallele Worker bei <= 1080p (bei CPU gedeckelt; schützt ebenfalls VRAM & System-RAM).",
                        "Max parallel workers for <= 1080p (auto-capped for CPU; also guards VRAM & system RAM)."
                    ),
                    text_input("4", &state.max_workers_hd_input)
                        .on_input(SettingsMsg::MaxWorkersHdInputChanged)
                        .size(12)
                        .padding([6, 9])
                        .style(text_input_style(tokens))
                        .into(),
                    tokens,
                ),
            ]
            .spacing(12)
            .width(Length::Fill),
            row![
                field_block(
                    pick(lang, "Eigener ab-av1-Pfad (optional)", "Custom ab-av1 Path (optional)"),
                    pick(lang, "Leer lassen für automatische Erkennung.", "Leave empty for auto-detection."),
                    text_input(pick(lang, "Automatisch", "Automatic"), &draft.ab_av1_path)
                        .on_input(SettingsMsg::AbAv1PathChanged)
                        .size(12)
                        .padding([6, 9])
                        .style(text_input_style(tokens))
                        .into(),
                    tokens,
                ),
                field_block(
                    pick(lang, "Eigener ffmpeg-Pfad (optional)", "Custom ffmpeg Path (optional)"),
                    pick(lang, "Leer lassen für automatische Erkennung.", "Leave empty for auto-detection."),
                    text_input(pick(lang, "Automatisch", "Automatic"), &draft.ffmpeg_path)
                        .on_input(SettingsMsg::FfmpegPathChanged)
                        .size(12)
                        .padding([6, 9])
                        .style(text_input_style(tokens))
                        .into(),
                    tokens,
                ),
                field_block(
                    pick(lang, "Eigener ffprobe-Pfad (optional)", "Custom ffprobe Path (optional)"),
                    pick(lang, "Leer lassen für automatische Erkennung.", "Leave empty for auto-detection."),
                    text_input(pick(lang, "Automatisch", "Automatic"), &draft.ffprobe_path)
                        .on_input(SettingsMsg::FfprobePathChanged)
                        .size(12)
                        .padding([6, 9])
                        .style(text_input_style(tokens))
                        .into(),
                    tokens,
                ),
            ]
            .spacing(12)
            .width(Length::Fill),
        ]
        .spacing(12);

        adv_col = adv_col.push(container(adv_body).padding(14));
    }
    root = root.push(
        container(adv_col)
            .width(Length::Fill)
            .style(card_style(tokens)),
    );

    // 7. App-Info & GitHub-Updates
    let ver_txt = app_info.map(|i| i.version.as_str()).unwrap_or(env!("CARGO_PKG_VERSION"));
    let db_txt = app_info.map(|i| i.db_path.as_str()).unwrap_or("—");

    let mut check_upd_btn = button(
        row![
            render_icon(Icon::Refresh, 12.0, tokens.text),
            text(if checking_update {
                pick(lang, "Suche...", "Checking...")
            } else {
                pick(lang, "Nach Updates suchen", "Check for Updates")
            })
            .size(12),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([5, 10])
    .style(secondary_button_style(tokens));
    if !checking_update && !installing_update {
        check_upd_btn = check_upd_btn.on_press(SettingsMsg::CheckUpdates);
    }

    let mut app_col = column![
        row![
            column![
                text(format!(
                    "{}: v{ver_txt}",
                    pick(lang, "Installierte Version", "Installed Version")
                ))
                .size(12)
                .font(MONO_FONT)
                .color(tokens.text),
                text(format!("{}: {db_txt}", pick(lang, "Datenbank", "Database")))
                    .size(11)
                    .font(MONO_FONT)
                    .color(tokens.text_muted),
            ]
            .spacing(3)
            .width(Length::Fill),
            row![
                checkbox(draft.auto_check_updates)
                    .label(pick(lang, "Beim Start prüfen", "Check on startup"))
                    .on_toggle(SettingsMsg::AutoCheckUpdatesChanged)
                    .size(14)
                    .text_size(12)
                    .style(checkbox_style(tokens)),
                help_tip(
                    pick(
                        lang,
                        "Prüft beim App-Start automatisch auf neue GitHub-Releases.",
                        "Automatically checks for new GitHub releases on startup."
                    ),
                    tokens
                ),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
            button(
                row![
                    render_icon(Icon::ScrollText, 12.0, tokens.text),
                    text("Changelog").size(12),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .style(secondary_button_style(tokens))
            .on_press(SettingsMsg::OpenChangelog),
            check_upd_btn,
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    ]
    .spacing(10);

    if let Some(status_txt) = update_status_text {
        app_col = app_col.push(text(status_txt).size(12).color(tokens.text_muted));
    }

    if let Some(upd) = pending_update {
        let btn_lbl = if installing_update {
            if let Some(pct) = update_progress_pct {
                match lang {
                    AppLanguage::De => format!("Installiere ({pct:.0} %)..."),
                    AppLanguage::En => format!("Installing ({pct:.0}%)..."),
                }
            } else {
                pick(lang, "Installiere...", "Installing...").to_string()
            }
        } else {
            pick(
                lang,
                "Jetzt aktualisieren & neu starten",
                "Update Now & Restart",
            )
            .to_string()
        };

        let mut inst_btn = button(
            row![
                render_icon(Icon::Download, 13.0, tokens.accent_fg),
                text(btn_lbl).size(12),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([6, 12])
        .style(primary_button_style(tokens));
        if !installing_update {
            inst_btn = inst_btn.on_press(SettingsMsg::InstallUpdate);
        }

        let mut upd_box = column![
            row![
                text(format!("Bitcrimp v{}", upd.version))
                    .size(13)
                    .font(MONO_FONT)
                    .color(tokens.accent),
                text(upd.pub_date.as_deref().unwrap_or(""))
                    .size(11)
                    .color(tokens.text_muted),
                Space::new().width(Length::Fill),
                inst_btn,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(6);

        if !upd.notes.trim().is_empty() {
            upd_box = upd_box.push(text(upd.notes.trim()).size(12).color(tokens.text));
        }

        app_col = app_col.push(
            container(upd_box)
                .width(Length::Fill)
                .padding(12)
                .style(banner_style(tokens, Tone::Accent)),
        );
    }

    root = root.push(section_card(
        pick(lang, "App-Info & GitHub-Updates", "App Info & GitHub Updates"),
        app_col,
        tokens,
    ));

    root.into()
}

fn section_card<'a>(
    title: &str,
    content: impl Into<Element<'a, SettingsMsg>>,
    tokens: PaletteTokens,
) -> Element<'a, SettingsMsg> {
    container(
        column![
            text(title.to_uppercase())
                .size(11)
                .color(tokens.text_muted),
            content.into(),
        ]
        .spacing(10),
    )
    .width(Length::Fill)
    .padding(14)
    .style(card_style(tokens))
    .into()
}

fn field_block<'a>(
    label: &str,
    tip: &str,
    control: Element<'a, SettingsMsg>,
    tokens: PaletteTokens,
) -> Element<'a, SettingsMsg> {
    column![
        row![
            text(label.to_string()).size(12).color(tokens.text),
            help_tip(tip, tokens),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
        control,
    ]
    .spacing(5)
    .width(Length::Fill)
    .into()
}

fn browse_btn<'a>(
    target: FolderPickerTarget,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, SettingsMsg> {
    button(
        row![
            render_icon(Icon::FolderOpen, 13.0, tokens.text),
            text(pick(lang, "Wählen", "Browse")).size(12),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([6, 10])
    .style(secondary_button_style(tokens))
    .on_press(SettingsMsg::BrowseFolder(target))
    .into()
}

/// Schalter „Schwache Szenen schützen“. Nur bedienbar, wenn die Messung ihn auch nutzt.
fn weak_scenes_row<'a>(
    draft: &AppSettings,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, SettingsMsg> {
    let usable =
        draft.quality_metric == QualityMetric::Vmaf && draft.search_speed != SearchSpeed::Fast;
    let mut toggle = checkbox(draft.protect_weak_scenes && usable)
        .label(pick(
            lang,
            "Schwache Szenen schützen (nur bei Bedarf etwas größere Datei)",
            "Protect weak scenes (slightly larger file, only when needed)",
        ))
        .size(15)
        .text_size(12)
        .style(checkbox_style(tokens));
    if usable {
        toggle = toggle.on_toggle(SettingsMsg::ProtectWeakScenesChanged);
    }
    row![
        toggle,
        help_tip(
            pick(
                lang,
                "Das Qualitätsziel ist ein Durchschnitt. Liegt eine einzelne Sekunde mehr als 10 VMAF-Punkte darunter, testet Bitcrimp eine um 1–2 Stufen bessere Qualität und nimmt sie, wenn die Szene davon sichtbar gewinnt. Die Datei wird dann etwa 10–25 % größer. Die Mindestersparnis bleibt immer eingehalten. Geht nur mit VMAF und nicht bei der schnellen Voranalyse.",
                "The quality target is an average. If a single second drops more than 10 VMAF points below it, Bitcrimp tests a quality 1–2 steps higher and uses it when the scene clearly benefits. The file then gets about 10–25% larger. The minimum savings are always respected. Works with VMAF only and not with the fast sample search.",
            ),
            tokens,
        ),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

/// Schalter „Filmkorn wiederherstellen“ samt Download-Knopf, falls das Werkzeug fehlt.
fn film_grain_row<'a>(
    enabled: bool,
    downloading: Option<&str>,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, SettingsMsg> {
    let mut r = row![
        checkbox(enabled)
            .label(pick(
                lang,
                "Filmkorn wiederherstellen (natürlichere Haut, ca. +1–2 % Größe)",
                "Restore film grain (more natural skin, approx. +1–2% size)",
            ))
            .on_toggle(SettingsMsg::RestoreFilmGrainChanged)
            .size(15)
            .text_size(12)
            .style(checkbox_style(tokens)),
        help_tip(
            pick(
                lang,
                "NVENC glättet feines Korn und Hautstruktur. Nach dem Encode misst Bitcrimp an 2–8 über das Video verteilten Stellen (je nach Länge, ohne Vor- und Abspann), wie viel Korn im Original fehlt, und trägt es als AV1-Korn-Beschreibung ein (nur Helligkeit). Der Player fügt es beim Abspielen hinzu; die Bilddaten bleiben unverändert. Nicht bei HDR- und Halbbild-Videos und nicht bei Quellen in schlechter Qualität (kleine Auflösung, stark komprimiertes SD): Dort wäre das „Korn“ nur Kompressionsrauschen. Braucht das Werkzeug grav1synth (~95 MB Download).",
                "NVENC smooths away fine grain and skin texture. After encoding, Bitcrimp measures at 2–8 points spread across the video (depending on length, skipping intro and credits) how much grain is missing compared to the source and writes it as AV1 film grain parameters (luma only). The player adds it during playback; picture data stays unchanged. Not for HDR or interlaced videos, and not for low-quality sources (small resolution, heavily compressed SD): there the \"grain\" would just be compression noise. Needs the grav1synth tool (~95 MB download).",
            ),
            tokens,
        ),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if enabled && !crate::media::film_grain::is_grain_tool_installed() {
        r = r.push(dl_tool_btn("grav1synth", "grav1synth", downloading, true, lang, tokens));
    }
    r.into()
}

fn dl_tool_btn<'a>(
    tool: &'static str,
    display_name: &'static str,
    downloading: Option<&str>,
    highlight: bool,
    lang: AppLanguage,
    tokens: PaletteTokens,
) -> Element<'a, SettingsMsg> {
    let is_busy = downloading == Some(tool);
    let label = if is_busy {
        match lang {
            AppLanguage::De => format!("Lade {display_name}..."),
            AppLanguage::En => format!("Downloading {display_name}..."),
        }
    } else {
        match lang {
            AppLanguage::De => format!("Neuestes {display_name} laden"),
            AppLanguage::En => format!("Download Latest {display_name}"),
        }
    };
    let icon_color = if highlight {
        tokens.accent_fg
    } else {
        tokens.text
    };
    let b = button(
        row![
            render_icon(Icon::Download, 12.0, icon_color),
            text(label).size(12),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([5, 10]);
    let mut b = if highlight {
        b.style(primary_button_style(tokens))
    } else {
        b.style(secondary_button_style(tokens))
    };
    if downloading.is_none() {
        b = b.on_press(SettingsMsg::DownloadTool(tool));
    }
    b.into()
}

fn preset_chip<'a>(
    label: &str,
    value: &'static str,
    current: &str,
    on_change: fn(String) -> SettingsMsg,
    tokens: PaletteTokens,
) -> Element<'a, SettingsMsg> {
    let active = current.trim().eq_ignore_ascii_case(value);
    button(text(label.to_string()).size(11))
        .padding([3, 8])
        .style(chip_button_style(tokens, active))
        .on_press(on_change(value.to_string()))
        .into()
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
