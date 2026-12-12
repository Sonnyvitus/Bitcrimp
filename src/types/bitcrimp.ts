export type NavSection =
  | "dashboard"
  | "queue"
  | "history"
  | "pipeline"
  | "settings";

export type EncoderProfile = "uhq" | "hq";
export type VideoCodec = "av1" | "hevc" | "h264";
export type EncoderBackend = "auto" | "nvenc" | "qsv" | "amf" | "cpu";
export type OutputFormat = "mkv" | "mp4";
export type QualityMetric = "vmaf" | "xpsnr";
export type AudioMode = "auto" | "opus96" | "passthrough";
export type SmartAudioSurround = "copy" | "opus";
export type SearchSpeed = "fast" | "balanced" | "thorough";
export type AppLanguage = "de" | "en";
export type ThemePreference = "system" | "light" | "dark";

export interface AppInfo {
  name: string;
  version: string;
  dbPath: string;
  platform: string;
  dryRun: boolean;
}

export interface EncoderProbeInfo {
  encoder: string;
  codec: VideoCodec;
  backend: EncoderBackend;
  available: boolean;
}

export interface EncoderCapabilities {
  encoders: EncoderProbeInfo[];
  resolvedEncoder: string;
  resolvedBackend: EncoderBackend;
  resolvedAvailable: boolean;
}

export interface AppSettings {
  dryRun: boolean;
  replaceOriginals: boolean;
  dryRunOutputDir: string;
  ramdiskPath: string;
  ssdFallbackPath: string;
  ramdiskReserveMb: number;
  ffmpegPath: string;
  ffprobePath: string;
  abAv1Path: string;
  qualityMetric: QualityMetric;
  vmafTarget: number;
  xpsnrTarget: number;
  minSavingsPercent: number;
  videoCodec: VideoCodec;
  encoderBackend: EncoderBackend;
  outputFormat: OutputFormat;
  encoderProfile: EncoderProfile;
  aqStrength: number;
  audioMode: AudioMode;
  smartAudioSurround: SmartAudioSurround;
  keepAudioLanguages: string[];
  keepSubtitleLanguages: string[];
  preserveHdrMetadata: boolean;
  searchSpeed: SearchSpeed;
  language: AppLanguage;
  skipCodecs: string[];
  maxWorkers4k: number;
  maxWorkersHd: number;
  autoCheckUpdates: boolean;
  theme: ThemePreference;
}

export type QueueStatus =
  | "pending"
  | "analyzing"
  | "staging"
  | "encoding"
  | "verifying"
  | "copyingBack"
  | "paused"
  | "completed"
  | "skipped"
  | "failed";

export type StagingLocation = "ram" | "ssd";

export interface QueueJob {
  id: string;
  sourcePath: string;
  fileName: string;
  folderGroup: string;
  sourceSizeBytes: number;
  priority: number;
  sortOrder: number;
  status: QueueStatus;
  width: number | null;
  height: number | null;
  codec: string | null;
  bitrate: number | null;
  durationSecs: number | null;
  fps: number | null;
  interlaced: boolean | null;
  determinedCq: number | null;
  predictedVmaf: number | null;
  predictedSavingsPct: number | null;
  stagingLocation: StagingLocation | null;
  progressPct: number;
  currentFps: number | null;
  etaSecs: number | null;
  errorMessage: string | null;
  createdAt: string;
  updatedAt: string;
}

export type HistoryStatus = "replaced" | "dryRunSaved" | "skipped" | "failed";

export interface JobHistoryEntry {
  id: string;
  sourcePath: string;
  outputPath: string | null;
  fileName: string;
  oldSizeBytes: number;
  newSizeBytes: number | null;
  savingsBytes: number;
  savingsPct: number | null;
  determinedCq: number | null;
  qualityMetric: string | null;
  qualityScore: number | null;
  encoderProfile: string | null;
  durationSecs: number;
  status: HistoryStatus;
  errorLog: string | null;
  finishedAt: string;
}

export type SkipReason =
  | "alreadyTargetCodec"
  | "lowSavings"
  | "nameCollision"
  | "discStructure"
  | "manualSkip"
  | "verificationFailed";

export interface SkipListEntry {
  sourcePath: string;
  fileName: string;
  fileSizeBytes: number;
  fileMtime: number | null;
  reason: SkipReason;
  predictedSavingsPct: number | null;
  details: string | null;
  createdAt: string;
}

export interface DashboardSummary {
  pendingCount: number;
  activeCount: number;
  completedCount: number;
  skippedCount: number;
  failedCount: number;
  totalSavedBytes: number;
  totalEncodeSecs: number;
  dryRun: boolean;
}

export interface EncoderProbeInfo {
  encoder: string;
  codec: VideoCodec;
  backend: EncoderBackend;
  available: boolean;
}

export interface EncoderCapabilities {
  encoders: EncoderProbeInfo[];
  resolvedEncoder: string;
  resolvedBackend: EncoderBackend;
  resolvedAvailable: boolean;
}

export interface HardwareSnapshot {
  gpuName: string | null;
  gpuEncodePct: number | null;
  vramUsedBytes: number | null;
  vramTotalBytes: number | null;
  gpuTempC: number | null;
  cpuUsagePct: number;
  ramUsedBytes: number;
  ramTotalBytes: number;
  ramdiskUsedBytes: number | null;
  ramdiskTotalBytes: number | null;
}

export type SchedulerState =
  | "idle"
  | "running"
  | "paused"
  | "stoppingAfterCurrent"
  | "shuttingDown";

export interface ActiveWorkerSnapshot {
  slotId: number;
  jobId: string;
  fileName: string;
  stagingLocation: StagingLocation | null;
  width: number | null;
  height: number | null;
  determinedCq: number | null;
  qualityMetric: string;
  qualityTarget: number;
  step: QueueStatus;
  progressPct: number;
  stageProgressPct: number | null;
  stageDetail: string | null;
  fps: number | null;
  etaSecs: number | null;
}

export interface SchedulerSnapshot {
  state: SchedulerState;
  sessionElapsedSecs: number;
  sessionCompletedCount: number;
  totalFps: number;
  filesPerHour: number;
  estimatedRemainingSecs: number | null;
  activeWorkers: ActiveWorkerSnapshot[];
  hardware: HardwareSnapshot;
  nasIoBusy: boolean;
  pauseReason: string | null;
}

export interface ToolInfo {
  name: string;
  path: string | null;
  version: string | null;
  available: boolean;
}

export interface ToolsStatus {
  ffmpeg: ToolInfo;
  ffprobe: ToolInfo;
  abAv1: ToolInfo;
}

export interface ToolDownloadResult {
  tool: string;
  version: string | null;
  installedPaths: string[];
}

export type ScanPhase = "discovering" | "probing" | "done";

export interface ScanProgress {
  folderPath: string;
  phase: ScanPhase;
  discoveredFiles: number;
  processedFiles: number;
  totalFiles: number;
  enqueuedCount: number;
  skippedCount: number;
  errorCount: number;
  currentFile: string | null;
}

export interface ScanReport {
  folderPath: string;
  scannedFiles: number;
  enqueuedCount: number;
  alreadyQueuedCount: number;
  skippedCodecCount: number;
  skippedCollisionCount: number;
  skippedDiscCount: number;
  skippedCachedCount: number;
  skippedTinyCount: number;
  errorCount: number;
  errors: string[];
}

export interface CleanupReport {
  removedDirs: number;
  freedBytes: number;
  errors: string[];
}
