import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AppInfo,
  AppSettings,
  CleanupReport,
  DashboardSummary,
  EncoderCapabilities,
  HardwareSnapshot,
  JobHistoryEntry,
  QueueJob,
  ScanProgress,
  ScanReport,
  SchedulerSnapshot,
  SkipListEntry,
  ToolDownloadResult,
  ToolsStatus,
} from "../types/bitcrimp";

const DEFAULT_SETTINGS_FALLBACK: AppSettings = {
  dryRun: true,
  replaceOriginals: false,
  dryRunOutputDir: "",
  ramdiskPath: "R:\\Temp_Encode",
  ssdFallbackPath: "C:\\Temp_Encode",
  ramdiskReserveMb: 1024,
  ffmpegPath: "",
  ffprobePath: "",
  abAv1Path: "",
  qualityMetric: "vmaf",
  vmafTarget: 95.5,
  xpsnrTarget: 42.0,
  minSavingsPercent: 12.0,
  videoCodec: "av1",
  encoderBackend: "auto",
  outputFormat: "mkv",
  encoderProfile: "uhq",
  aqStrength: 8,
  audioMode: "auto",
  smartAudioSurround: "copy",
  keepAudioLanguages: [],
  keepSubtitleLanguages: [],
  preserveHdrMetadata: true,
  searchSpeed: "balanced",
  language: "de",
  skipCodecs: ["av1", "hevc"],
  maxWorkers4k: 2,
  maxWorkersHd: 4,
  autoCheckUpdates: true,
  theme: "system",
};

const EMPTY_HARDWARE: HardwareSnapshot = {
  gpuName: null,
  gpuEncodePct: null,
  vramUsedBytes: null,
  vramTotalBytes: null,
  gpuTempC: null,
  cpuUsagePct: 0,
  ramUsedBytes: 0,
  ramTotalBytes: 0,
  ramdiskUsedBytes: null,
  ramdiskTotalBytes: null,
};

const EMPTY_SCHEDULER_FALLBACK: SchedulerSnapshot = {
  state: "idle",
  sessionElapsedSecs: 0,
  sessionCompletedCount: 0,
  totalFps: 0,
  filesPerHour: 0,
  estimatedRemainingSecs: null,
  activeWorkers: [],
  hardware: EMPTY_HARDWARE,
  nasIoBusy: false,
  pauseReason: null,
};

let browserDevSettings: AppSettings = { ...DEFAULT_SETTINGS_FALLBACK };

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function getAppInfo(): Promise<AppInfo> {
  if (!isTauriRuntime()) {
    return {
      name: "Bitcrimp",
      version: "1.1.0",
      dbPath: "Browser-Vorschau (ohne Tauri-Backend)",
      platform: "windows",
      dryRun: browserDevSettings.dryRun,
    };
  }
  return invoke<AppInfo>("get_app_info");
}

export async function getSettings(): Promise<AppSettings> {
  if (!isTauriRuntime()) {
    return { ...browserDevSettings };
  }
  return invoke<AppSettings>("get_settings");
}

export async function updateSettings(settings: AppSettings): Promise<AppSettings> {
  if (!isTauriRuntime()) {
    browserDevSettings = {
      ...settings,
      replaceOriginals: settings.dryRun ? false : settings.replaceOriginals,
    };
    return { ...browserDevSettings };
  }
  return invoke<AppSettings>("update_settings", { settings });
}

export async function getDashboardSummary(): Promise<DashboardSummary> {
  if (!isTauriRuntime()) {
    return {
      pendingCount: 0,
      activeCount: 0,
      completedCount: 0,
      skippedCount: 0,
      failedCount: 0,
      totalSavedBytes: 0,
      totalEncodeSecs: 0,
      dryRun: browserDevSettings.dryRun,
    };
  }
  return invoke<DashboardSummary>("get_dashboard_summary");
}

export async function getQueueJobs(): Promise<QueueJob[]> {
  if (!isTauriRuntime()) return [];
  return invoke<QueueJob[]>("get_queue_jobs");
}

export async function getHistory(limit = 200): Promise<JobHistoryEntry[]> {
  if (!isTauriRuntime()) return [];
  return invoke<JobHistoryEntry[]>("get_history", { limit });
}

export async function getSkipList(): Promise<SkipListEntry[]> {
  if (!isTauriRuntime()) return [];
  return invoke<SkipListEntry[]>("get_skip_list");
}

export async function checkTools(): Promise<ToolsStatus> {
  if (!isTauriRuntime()) {
    return {
      ffmpeg: { name: "ffmpeg", path: null, version: null, available: false },
      ffprobe: { name: "ffprobe", path: null, version: null, available: false },
      abAv1: { name: "ab-av1", path: null, version: null, available: false },
    };
  }
  return invoke<ToolsStatus>("check_tools");
}

export async function detectEncoders(
  forceRefresh = false
): Promise<EncoderCapabilities> {
  if (!isTauriRuntime()) {
    return {
      encoders: [],
      resolvedEncoder: "libsvtav1",
      resolvedBackend: "cpu",
      resolvedAvailable: false,
    };
  }
  return invoke<EncoderCapabilities>("detect_encoders", { forceRefresh });
}

export async function downloadTool(toolName: string): Promise<ToolDownloadResult> {
  if (!isTauriRuntime()) {
    throw new Error("Tool-Download erfordert das Tauri-Backend.");
  }
  return invoke<ToolDownloadResult>("download_tool", { toolName });
}

export async function scanFolder(folderPath: string): Promise<ScanReport> {
  if (!isTauriRuntime()) {
    throw new Error("Ordner-Scan erfordert das Tauri-Backend.");
  }
  return invoke<ScanReport>("scan_folder", { folderPath });
}

export async function removeQueueJob(jobId: string): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("remove_queue_job", { jobId });
}

export async function removeQueueJobs(jobIds: string[]): Promise<number> {
  if (!isTauriRuntime() || jobIds.length === 0) return 0;
  return invoke<number>("remove_queue_jobs", { jobIds });
}

export async function clearQueue(): Promise<number> {
  if (!isTauriRuntime()) return 0;
  return invoke<number>("clear_queue");
}

export async function moveQueueJob(
  jobId: string,
  direction: "up" | "down"
): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("move_queue_job", { jobId, direction });
}

export async function setQueueJobPriority(
  jobId: string,
  priority: number
): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("set_queue_job_priority", { jobId, priority });
}

export async function skipQueueJob(jobId: string): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("skip_queue_job", { jobId });
}

export async function retryQueueJob(jobId: string): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("retry_queue_job", { jobId });
}

export async function retryQueueJobs(jobIds: string[]): Promise<number> {
  if (!isTauriRuntime() || jobIds.length === 0) return 0;
  return invoke<number>("retry_queue_jobs", { jobIds });
}

export async function retryFailedJobs(): Promise<number> {
  if (!isTauriRuntime()) return 0;
  return invoke<number>("retry_failed_jobs");
}

export async function retryHistoryEntry(historyId: string): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("retry_history_entry", { historyId });
}

export async function retryFailedHistoryEntries(): Promise<number> {
  if (!isTauriRuntime()) return 0;
  return invoke<number>("retry_failed_history_entries");
}

export async function removeSkipEntry(sourcePath: string): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("remove_skip_entry", { sourcePath });
}

export async function clearSkipList(): Promise<number> {
  if (!isTauriRuntime()) return 0;
  return invoke<number>("clear_skip_list");
}

export async function clearHistory(): Promise<number> {
  if (!isTauriRuntime()) return 0;
  return invoke<number>("clear_history");
}

export async function cleanupTempFiles(): Promise<CleanupReport> {
  if (!isTauriRuntime()) {
    return { removedDirs: 0, freedBytes: 0, errors: [] };
  }
  return invoke<CleanupReport>("cleanup_temp_files");
}

export async function startScheduler(): Promise<SchedulerSnapshot> {
  if (!isTauriRuntime()) return EMPTY_SCHEDULER_FALLBACK;
  return invoke<SchedulerSnapshot>("start_scheduler");
}

export async function pauseScheduler(): Promise<SchedulerSnapshot> {
  if (!isTauriRuntime()) return EMPTY_SCHEDULER_FALLBACK;
  return invoke<SchedulerSnapshot>("pause_scheduler");
}

export async function stopAfterCurrent(): Promise<SchedulerSnapshot> {
  if (!isTauriRuntime()) return EMPTY_SCHEDULER_FALLBACK;
  return invoke<SchedulerSnapshot>("stop_after_current");
}

export async function abortAndCleanup(): Promise<CleanupReport> {
  if (!isTauriRuntime()) {
    return { removedDirs: 0, freedBytes: 0, errors: [] };
  }
  return invoke<CleanupReport>("abort_and_cleanup");
}

export async function getSchedulerSnapshot(): Promise<SchedulerSnapshot> {
  if (!isTauriRuntime()) return EMPTY_SCHEDULER_FALLBACK;
  return invoke<SchedulerSnapshot>("get_scheduler_snapshot");
}

export async function getHardwareSnapshot(): Promise<HardwareSnapshot> {
  if (!isTauriRuntime()) return EMPTY_HARDWARE;
  return invoke<HardwareSnapshot>("get_hardware_snapshot");
}

export async function revealInExplorer(path: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>("reveal_in_explorer", { path });
}

export async function subscribeTelemetry(
  handler: (snapshot: SchedulerSnapshot) => void
): Promise<() => void> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<SchedulerSnapshot>("bitcrimp://telemetry", (event) => {
    handler(event.payload);
  });
}

export async function subscribeScanProgress(
  handler: (progress: ScanProgress) => void
): Promise<() => void> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<ScanProgress>("bitcrimp://scan-progress", (event) => {
    handler(event.payload);
  });
}
