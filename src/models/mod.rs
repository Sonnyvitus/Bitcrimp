use serde::{Deserialize, Serialize};

/// Basis-Informationen zur laufenden Anwendung.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub db_path: String,
    pub platform: String,
    pub dry_run: bool,
}

/// Ziel-Videocodec für die Transkodierung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum VideoCodec {
    #[default]
    Av1,
    Hevc,
    H264,
}

impl VideoCodec {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Av1 => "av1",
            Self::Hevc => "hevc",
            Self::H264 => "h264",
        }
    }

    pub fn ffprobe_name(self) -> &'static str {
        self.as_str()
    }

    pub fn display_label(self) -> &'static str {
        match self {
            Self::Av1 => "AV1",
            Self::Hevc => "HEVC (H.265)",
            Self::H264 => "H.264 (AVC)",
        }
    }

    pub fn supports_10bit(self) -> bool {
        matches!(self, Self::Av1 | Self::Hevc)
    }
}

/// Bevorzugtes Hardware-/Software-Encoder-Backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum EncoderBackend {
    #[default]
    Auto,
    Nvenc,
    Qsv,
    Amf,
    Cpu,
}

impl EncoderBackend {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Nvenc => "nvenc",
            Self::Qsv => "qsv",
            Self::Amf => "amf",
            Self::Cpu => "cpu",
        }
    }

    pub fn display_label(self) -> &'static str {
        match self {
            Self::Auto => "Automatisch",
            Self::Nvenc => "NVIDIA NVENC",
            Self::Qsv => "Intel QSV",
            Self::Amf => "AMD AMF",
            Self::Cpu => "CPU (Software)",
        }
    }
}

/// Ziel-Containerformat für die Ausgabedatei.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum OutputFormat {
    #[default]
    Mkv,
    Mp4,
}

impl OutputFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mkv => "mkv",
            Self::Mp4 => "mp4",
        }
    }

    pub fn extension(self) -> &'static str {
        self.as_str()
    }

    pub fn display_label(self) -> &'static str {
        match self {
            Self::Mkv => "MKV (Matroska)",
            Self::Mp4 => "MP4",
        }
    }
}

/// Ergebnis der Prüfung eines einzelnen FFmpeg-Encoders.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EncoderProbeInfo {
    pub encoder: String,
    pub codec: VideoCodec,
    pub backend: EncoderBackend,
    pub available: bool,
}

/// Zusammenfassung aller erkannten Encoder und des aktuell aktiven Ziel-Encoders.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EncoderCapabilities {
    pub encoders: Vec<EncoderProbeInfo>,
    pub resolved_encoder: String,
    pub resolved_backend: EncoderBackend,
    pub resolved_available: bool,
}

/// Wählbares Encoder-Qualitätsprofil (UHQ/Slow vs. HQ/Medium).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum EncoderProfile {
    #[default]
    Uhq,
    Hq,
}

impl EncoderProfile {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Uhq => "uhq",
            Self::Hq => "hq",
        }
    }
}

/// Qualitätsmetrik für `ab-av1 crf-search`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum QualityMetric {
    #[default]
    Vmaf,
    Xpsnr,
}

impl QualityMetric {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Vmaf => "vmaf",
            Self::Xpsnr => "xpsnr",
        }
    }
}

/// Audio-Verarbeitungsmodus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AudioMode {
    #[default]
    Auto,
    Opus96,
    Passthrough,
}

/// Surround-Verhalten im Smart-Audio-Modus (bei >= 5 Kanälen, z. B. 5.1 / 7.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum SmartAudioSurround {
    #[default]
    Copy,
    Opus,
}

/// Geschwindigkeit / Genauigkeit der `ab-av1 crf-search`-Stichprobenanalyse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum SearchSpeed {
    Fast,
    #[default]
    Balanced,
    Thorough,
}

/// UI- & Meldungssprache.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AppLanguage {
    #[default]
    De,
    En,
}

/// Erscheinungsbild (folgt standardmäßig dem Windows-Theme).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

/// Persistente Anwendungseinstellungen (gespeichert in SQLite).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    /// Sicherheitsnetz: Im Testmodus werden Originale niemals gelöscht.
    pub dry_run: bool,
    /// Originale erst ersetzen, wenn explizit aktiviert.
    pub replace_originals: bool,
    /// Optionaler Zielordner für Testmodus-Ausgaben (leer = neben Original).
    pub dry_run_output_dir: String,
    /// Bevorzugter RAM-Disk-Pfad für schnelles Vorladen.
    pub ramdisk_path: String,
    /// Automatischer SSD-Fallback, wenn RAM-Disk-Platz nicht reicht.
    pub ssd_fallback_path: String,
    /// Sicherheitsreserve auf der RAM-Disk in MB.
    pub ramdisk_reserve_mb: u64,
    /// Pfad zu `ffmpeg.exe` (leer = automatische Suche / Tool-Manager).
    pub ffmpeg_path: String,
    /// Pfad zu `ffprobe.exe` (leer = automatische Suche / Tool-Manager).
    pub ffprobe_path: String,
    /// Pfad zu `ab-av1.exe` (leer = automatische Suche / Tool-Manager).
    pub ab_av1_path: String,
    /// Zielmetrik für automatische CQ-Suche.
    pub quality_metric: QualityMetric,
    /// Zielwert für VMAF (z. B. 95.5).
    pub vmaf_target: f64,
    /// Zielwert für XPSNR (z. B. 42.0).
    pub xpsnr_target: f64,
    /// Abbruchschwelle bei zu geringer Ersparnis in Prozent.
    pub min_savings_percent: f64,
    /// Gewünschter Ziel-Videocodec (`av1`, `hevc`, `h264`).
    pub video_codec: VideoCodec,
    /// Bevorzugtes Encoder-Backend (`auto`, `nvenc`, `qsv`, `amf`, `cpu`).
    pub encoder_backend: EncoderBackend,
    /// Gewünschtes Ziel-Containerformat (`mkv` oder `mp4`).
    pub output_format: OutputFormat,
    /// Qualitätsprofil (`uhq` = maximale Qualität, `hq` = schneller/ausgewogen).
    pub encoder_profile: EncoderProfile,
    /// Adaptive Quantization Stärke (`aq-strength`, Standard 8).
    pub aq_strength: u8,
    /// Tonspur-Behandlung.
    pub audio_mode: AudioMode,
    /// Surround-Verhalten im Smart-Audio-Modus (`copy` = 5.1/7.1 unverändert, `opus` = Opus 256k/320k).
    pub smart_audio_surround: SmartAudioSurround,
    /// Optionale Tonspur-Sprachen, die behalten werden sollen (leer = alle behalten).
    pub keep_audio_languages: Vec<String>,
    /// Optionale Untertitel-Sprachen, die behalten werden sollen (leer = alle behalten, `"none"` = alle entfernen).
    pub keep_subtitle_languages: Vec<String>,
    /// HDR10-/HLG-/BT.2020-Farbraum-Metadaten automatisch im Encode erhalten.
    pub preserve_hdr_metadata: bool,
    /// Nach dem Encode fehlendes Filmkorn messen und als AV1-Korn-Beschreibung eintragen
    /// (nur Helligkeit, ~1–2 % größer, natürlichere Hautstruktur).
    pub restore_film_grain: bool,
    /// Etwas größere Datei, wenn einzelne Szenen weit unter dem Qualitätsziel liegen (nur VMAF).
    pub protect_weak_scenes: bool,
    /// Geschwindigkeit / Genauigkeit der `ab-av1 crf-search`-Stichprobenanalyse.
    pub search_speed: SearchSpeed,
    /// Benutzeroberflächen-Sprache (`de` oder `en`).
    pub language: AppLanguage,
    /// Codecs, die beim Scan übersprungen werden.
    pub skip_codecs: Vec<String>,
    /// Maximale parallele Worker bei 4K-Material (VRAM-Schutz).
    pub max_workers_4k: u8,
    /// Maximale parallele Worker bei <= 1080p.
    pub max_workers_hd: u8,
    /// Beim Start automatisch nach App-Updates auf GitHub suchen.
    pub auto_check_updates: bool,
    /// UI-Farbschema.
    pub theme: ThemePreference,
    /// Automatische Ordner-Überwachung aktivieren.
    pub watch_enabled: bool,
    /// Prüfintervall für überwachte Ordner in Minuten (z. B. 5, 15, 30, 60).
    pub watch_interval_mins: u32,
    /// Überwachte Ordner direkt beim Programmstart einmal prüfen.
    pub watch_scan_on_startup: bool,
    /// Scheduler automatisch starten, sobald die Überwachung neue Videos einreiht.
    pub watch_auto_start: bool,
    /// Mindestalter einer Datei in Sekunden (Schutz vor halb kopierten/laufenden Downloads).
    pub watch_stability_secs: u64,
    /// Eindeutig defekte, unlesbare Quellvideos endgültig löschen (Standard: aus).
    /// Greift nur außerhalb des Testmodus und nur nach eigener Doppelprüfung
    /// (siehe `media::corrupt`). Auf NAS-Freigaben gibt es keinen Papierkorb.
    pub delete_corrupt_files: bool,
    /// Nur zur Laufzeit (nie gespeichert): Zweiter Versuch nach einem Ton-Dekodierfehler.
    /// Die Tonspuren werden dann fehlertolerant dekodiert und verlustfrei als FLAC zwischengespeichert.
    #[serde(skip)]
    pub repair_audio: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dry_run: true,
            replace_originals: false,
            dry_run_output_dir: String::new(),
            ramdisk_path: String::new(),
            ssd_fallback_path: r"C:\Temp_Encode".to_string(),
            ramdisk_reserve_mb: 1024,
            ffmpeg_path: String::new(),
            ffprobe_path: String::new(),
            ab_av1_path: String::new(),
            quality_metric: QualityMetric::Vmaf,
            // 95 wie ab-av1: gegenüber 95,5 rund 9 % kleiner, sichtbar kein Unterschied (Test 19.12.2026)
            vmaf_target: 95.0,
            xpsnr_target: 42.0,
            min_savings_percent: 12.0,
            video_codec: VideoCodec::Av1,
            encoder_backend: EncoderBackend::Auto,
            output_format: OutputFormat::Mkv,
            encoder_profile: EncoderProfile::Uhq,
            aq_strength: 8,
            audio_mode: AudioMode::Auto,
            smart_audio_surround: SmartAudioSurround::Copy,
            keep_audio_languages: Vec::new(),
            keep_subtitle_languages: Vec::new(),
            preserve_hdr_metadata: true,
            restore_film_grain: false,
            protect_weak_scenes: true,
            search_speed: SearchSpeed::Balanced,
            language: AppLanguage::De,
            skip_codecs: vec!["av1".to_string(), "hevc".to_string()],
            max_workers_4k: 2,
            max_workers_hd: 4,
            auto_check_updates: true,
            theme: ThemePreference::System,
            watch_enabled: true,
            watch_interval_mins: 15,
            watch_scan_on_startup: true,
            watch_auto_start: false,
            watch_stability_secs: 30,
            delete_corrupt_files: false,
            repair_audio: false,
        }
    }
}

/// Status eines Jobs in der Warteschlange.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QueueStatus {
    Pending,
    Analyzing,
    Staging,
    Encoding,
    Verifying,
    CopyingBack,
    Paused,
    Completed,
    Skipped,
    Failed,
}

impl QueueStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Analyzing => "analyzing",
            Self::Staging => "staging",
            Self::Encoding => "encoding",
            Self::Verifying => "verifying",
            Self::CopyingBack => "copyingBack",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Skipped => "skipped",
            Self::Failed => "failed",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "pending" => Self::Pending,
            "analyzing" => Self::Analyzing,
            "staging" => Self::Staging,
            "encoding" => Self::Encoding,
            "verifying" => Self::Verifying,
            "copyingBack" => Self::CopyingBack,
            "paused" => Self::Paused,
            "completed" => Self::Completed,
            "skipped" => Self::Skipped,
            "failed" => Self::Failed,
            _ => Self::Pending,
        }
    }
}

/// Ablageort der temporären Arbeitskopie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StagingLocation {
    Ram,
    Ssd,
}

impl StagingLocation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ram => "ram",
            Self::Ssd => "ssd",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "ram" => Some(Self::Ram),
            "ssd" => Some(Self::Ssd),
            _ => None,
        }
    }
}

/// Ein einzelner Medien-Job in der Warteschlange.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueJob {
    pub id: String,
    pub source_path: String,
    pub file_name: String,
    pub folder_group: String,
    pub source_size_bytes: i64,
    pub priority: i32,
    pub sort_order: i64,
    pub status: QueueStatus,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub codec: Option<String>,
    pub bitrate: Option<i64>,
    pub duration_secs: Option<f64>,
    pub fps: Option<f64>,
    pub interlaced: Option<bool>,
    pub determined_cq: Option<f64>,
    pub predicted_vmaf: Option<f64>,
    pub predicted_savings_pct: Option<f64>,
    pub staging_location: Option<StagingLocation>,
    pub progress_pct: f64,
    pub current_fps: Option<f64>,
    pub eta_secs: Option<i64>,
    pub error_message: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Ergebnisstatus eines abgeschlossenen Jobs im Verlauf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HistoryStatus {
    Replaced,
    DryRunSaved,
    Skipped,
    Failed,
}

impl HistoryStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Replaced => "replaced",
            Self::DryRunSaved => "dryRunSaved",
            Self::Skipped => "skipped",
            Self::Failed => "failed",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "replaced" => Self::Replaced,
            "dryRunSaved" => Self::DryRunSaved,
            "skipped" => Self::Skipped,
            "failed" => Self::Failed,
            _ => Self::Failed,
        }
    }
}

/// Eintrag in der Verlaufs- und Statistik-Tabelle.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobHistoryEntry {
    pub id: String,
    pub source_path: String,
    pub output_path: Option<String>,
    pub file_name: String,
    pub old_size_bytes: i64,
    pub new_size_bytes: Option<i64>,
    pub savings_bytes: i64,
    pub savings_pct: Option<f64>,
    pub determined_cq: Option<f64>,
    pub quality_metric: Option<String>,
    pub quality_score: Option<f64>,
    pub encoder_profile: Option<String>,
    pub duration_secs: f64,
    pub status: HistoryStatus,
    pub error_log: Option<String>,
    pub finished_at: String,
}

/// Grund für den Eintrag einer Datei auf der Merkliste.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SkipReason {
    AlreadyTargetCodec,
    LowSavings,
    NameCollision,
    DiscStructure,
    ManualSkip,
    VerificationFailed,
    DolbyVision,
}

impl SkipReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AlreadyTargetCodec => "alreadyTargetCodec",
            Self::LowSavings => "lowSavings",
            Self::NameCollision => "nameCollision",
            Self::DiscStructure => "discStructure",
            Self::ManualSkip => "manualSkip",
            Self::VerificationFailed => "verificationFailed",
            Self::DolbyVision => "dolbyVision",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "alreadyTargetCodec" => Self::AlreadyTargetCodec,
            "lowSavings" => Self::LowSavings,
            "nameCollision" => Self::NameCollision,
            "discStructure" => Self::DiscStructure,
            "manualSkip" => Self::ManualSkip,
            "verificationFailed" => Self::VerificationFailed,
            "dolbyVision" => Self::DolbyVision,
            _ => Self::LowSavings,
        }
    }
}

/// Eintrag in der Merkliste („Übersprungen / Behalten“).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkipListEntry {
    pub source_path: String,
    pub file_name: String,
    pub file_size_bytes: i64,
    pub file_mtime: Option<i64>,
    pub reason: SkipReason,
    pub predicted_savings_pct: Option<f64>,
    pub details: Option<String>,
    pub created_at: String,
}

/// Dauerhaft eingetragener Ordner für die intelligente Überwachung.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WatchedFolder {
    pub id: String,
    pub path: String,
    pub enabled: bool,
    pub last_scanned_at: Option<String>,
    pub last_new_count: i64,
    pub last_total_files: i64,
    pub last_error: Option<String>,
    pub created_at: String,
}

/// Zusammenfassung eines Überwachungs-Durchlaufs über einen oder mehrere Ordner.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchCycleReport {
    pub folders_checked: usize,
    pub folders_failed: usize,
    pub total_enqueued: usize,
    pub total_skipped_processed: usize,
    pub total_skipped_unstable: usize,
    pub auto_started: bool,
    pub errors: Vec<String>,
}

/// Aggregierte Kennzahlen für das Dashboard.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardSummary {
    pub pending_count: i64,
    pub active_count: i64,
    pub completed_count: i64,
    pub skipped_count: i64,
    pub failed_count: i64,
    pub total_saved_bytes: i64,
    pub total_encode_secs: f64,
    pub dry_run: bool,
    #[serde(default)]
    pub total_old_bytes: i64,
    #[serde(default)]
    pub lifetime_replaced_count: i64,
    #[serde(default)]
    pub lifetime_dry_run_count: i64,
    #[serde(default)]
    pub lifetime_skipped_count: i64,
    #[serde(default)]
    pub lifetime_failed_count: i64,
    /// Zeitpunkt (RFC 3339), an dem die Langzeitstatistik zuletzt geleert wurde; `None` = seit Installation.
    #[serde(default)]
    pub stats_reset_at: Option<String>,
    /// Gesamtgröße aller wartenden Videos.
    #[serde(default)]
    pub pending_bytes: i64,
    /// Die nächsten wartenden Videos (Dateiname, Größe) in der Reihenfolge der Warteschlange.
    #[serde(default)]
    pub next_files: Vec<(String, i64)>,
}

/// Live-Hardware-Metriken (NVML + sysinfo).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HardwareSnapshot {
    pub gpu_name: Option<String>,
    pub gpu_encode_pct: Option<f64>,
    pub vram_used_bytes: Option<u64>,
    pub vram_total_bytes: Option<u64>,
    pub gpu_temp_c: Option<u32>,
    pub cpu_usage_pct: f64,
    pub ram_used_bytes: u64,
    pub ram_total_bytes: u64,
    pub ramdisk_used_bytes: Option<u64>,
    pub ramdisk_total_bytes: Option<u64>,
}

/// Betriebsstatus des dynamischen Worker-Schedulers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum SchedulerState {
    #[default]
    Idle,
    Running,
    Paused,
    StoppingAfterCurrent,
    ShuttingDown,
}

/// Live-Status eines einzelnen aktiven Worker-Slots.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveWorkerSnapshot {
    pub slot_id: usize,
    pub job_id: String,
    pub file_name: String,
    pub staging_location: Option<StagingLocation>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub determined_cq: Option<f64>,
    pub quality_metric: String,
    pub quality_target: f64,
    pub step: QueueStatus,
    pub progress_pct: f64,
    pub stage_progress_pct: Option<f64>,
    pub stage_detail: Option<String>,
    pub fps: Option<f64>,
    pub eta_secs: Option<i64>,
}

/// Vollständiger Live-Schnappschuss für Dashboard-Telemetrie.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchedulerSnapshot {
    pub state: SchedulerState,
    pub session_elapsed_secs: u64,
    pub session_completed_count: u64,
    pub total_fps: f64,
    pub files_per_hour: f64,
    pub estimated_remaining_secs: Option<u64>,
    pub active_workers: Vec<ActiveWorkerSnapshot>,
    pub hardware: HardwareSnapshot,
    pub nas_io_busy: bool,
    #[serde(default)]
    pub pause_reason: Option<String>,
}
