import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { ChangelogModal } from "./components/ChangelogModal";
import { Sidebar } from "./components/Sidebar";
import { I18nProvider } from "./lib/i18n";
import {
  abortAndCleanup,
  clearHistory,
  clearQueue,
  clearSkipList,
  getAppInfo,
  getDashboardSummary,
  getHistory,
  getQueueJobs,
  getSchedulerSnapshot,
  getSettings,
  getSkipList,
  isTauriRuntime,
  moveQueueJob,
  pauseScheduler,
  removeQueueJob,
  removeQueueJobs,
  removeSkipEntry,
  retryFailedHistoryEntries,
  retryFailedJobs,
  retryHistoryEntry,
  retryQueueJob,
  retryQueueJobs,
  revealInExplorer,
  scanFolder,
  setQueueJobPriority,
  skipQueueJob,
  startScheduler,
  stopAfterCurrent,
  subscribeScanProgress,
  subscribeTelemetry,
  updateSettings,
} from "./lib/tauri";
import type {
  AppInfo,
  AppLanguage,
  AppSettings,
  DashboardSummary,
  JobHistoryEntry,
  NavSection,
  QueueJob,
  ScanProgress,
  ScanReport,
  SchedulerSnapshot,
  SkipListEntry,
} from "./types/bitcrimp";
import { DashboardView } from "./views/DashboardView";
import { HistoryView } from "./views/HistoryView";
import { PipelineView } from "./views/PipelineView";
import { QueueView } from "./views/QueueView";
import { SettingsView } from "./views/SettingsView";

const INITIAL_SCHEDULER: SchedulerSnapshot = {
  state: "idle",
  sessionElapsedSecs: 0,
  sessionCompletedCount: 0,
  totalFps: 0,
  filesPerHour: 0,
  estimatedRemainingSecs: null,
  activeWorkers: [],
  hardware: {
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
  },
  nasIoBusy: false,
};

export function App() {
  const [section, setSection] = useState<NavSection>("dashboard");
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [summary, setSummary] = useState<DashboardSummary | null>(null);
  const [scheduler, setScheduler] = useState<SchedulerSnapshot>(INITIAL_SCHEDULER);
  const [queueJobs, setQueueJobs] = useState<QueueJob[]>([]);
  const [history, setHistory] = useState<JobHistoryEntry[]>([]);
  const [skipList, setSkipList] = useState<SkipListEntry[]>([]);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [scanning, setScanning] = useState(false);
  const [scanProgress, setScanProgress] = useState<ScanProgress | null>(null);
  const [lastScanReport, setLastScanReport] = useState<ScanReport | null>(null);

  const [pendingUpdate, setPendingUpdate] = useState<Update | null>(null);
  const [updateStatusText, setUpdateStatusText] = useState<string | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateProgressPct, setUpdateProgressPct] = useState<number | null>(null);
  const [updateInstallError, setUpdateInstallError] = useState<string | null>(null);
  const [dismissedUpdateVersion, setDismissedUpdateVersion] = useState<string | null>(null);
  const [changelogOpen, setChangelogOpen] = useState(false);

  const lastCompletedCountRef = useRef<number>(0);
  const lastSchedulerStateRef = useRef<string>("idle");
  const langRef = useRef<AppLanguage>("de");
  const sectionRef = useRef<NavSection>("dashboard");
  const lastRefreshAtRef = useRef<number>(0);
  const refreshTimerRef = useRef<number | null>(null);
  const refreshInFlightRef = useRef<boolean>(false);
  const refreshPendingRef = useRef<boolean>(false);

  useEffect(() => {
    langRef.current = settings?.language ?? "de";
  }, [settings?.language]);

  useEffect(() => {
    sectionRef.current = section;
  }, [section]);

  const refreshAllData = useCallback(
    async (targetSection?: NavSection, forceAll = false) => {
      if (refreshInFlightRef.current) {
        refreshPendingRef.current = true;
        return;
      }

      refreshInFlightRef.current = true;
      const active = targetSection ?? sectionRef.current;

      try {
        const dashPromise = getDashboardSummary();
        const queuePromise =
          forceAll || active === "queue" ? getQueueJobs() : Promise.resolve(null);
        const histPromise =
          forceAll || active === "history" || active === "dashboard"
            ? getHistory(300)
            : Promise.resolve(null);
        const skipPromise =
          forceAll || active === "history"
            ? getSkipList()
            : Promise.resolve(null);

        const [dash, queue, hist, skips] = await Promise.all([
          dashPromise,
          queuePromise,
          histPromise,
          skipPromise,
        ]);

        setSummary(dash);
        if (queue !== null) setQueueJobs(queue);
        if (hist !== null) setHistory(hist);
        if (skips !== null) setSkipList(skips);
        lastRefreshAtRef.current = Date.now();
      } finally {
        refreshInFlightRef.current = false;
        if (refreshPendingRef.current) {
          refreshPendingRef.current = false;
          void refreshAllData();
        }
      }
    },
    []
  );

  const scheduleTelemetryRefresh = useCallback(() => {
    const elapsed = Date.now() - lastRefreshAtRef.current;
    if (elapsed >= 1500) {
      if (refreshTimerRef.current !== null) {
        window.clearTimeout(refreshTimerRef.current);
        refreshTimerRef.current = null;
      }
      void refreshAllData();
      return;
    }

    if (refreshTimerRef.current === null) {
      refreshTimerRef.current = window.setTimeout(() => {
        refreshTimerRef.current = null;
        void refreshAllData();
      }, 1500 - elapsed);
    }
  }, [refreshAllData]);

  useEffect(() => {
    if (section === "queue" || section === "history" || section === "dashboard") {
      void refreshAllData(section);
    }
  }, [section, refreshAllData]);

  const handleCheckUpdates = useCallback(async (silent = false) => {
    const en = langRef.current === "en";
    if (!isTauriRuntime()) {
      if (!silent) {
        setUpdateStatusText(
          en
            ? "Update check is only active in the installed Tauri client."
            : "Update-Prüfung ist nur im installierten Tauri-Client aktiv."
        );
      }
      return;
    }

    setCheckingUpdate(true);
    setUpdateInstallError(null);
    if (!silent) setUpdateStatusText(null);
    try {
      const update = await check();
      if (update) {
        setPendingUpdate(update);
        setUpdateStatusText(
          en
            ? `New version v${update.version} available.`
            : `Neue Version v${update.version} verfügbar.`
        );
      } else {
        setPendingUpdate(null);
        if (!silent) {
          setUpdateStatusText(
            en
              ? "Bitcrimp is up to date."
              : "Bitcrimp ist auf dem neuesten Stand."
          );
        }
      }
    } catch (err) {
      if (!silent) {
        setUpdateStatusText(
          en
            ? `Update check failed (signing key or GitHub release missing): ${String(err)}`
            : `Update-Prüfung nicht möglich (Signatur-Key oder GitHub Release fehlt noch): ${String(err)}`
        );
      }
    } finally {
      setCheckingUpdate(false);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    let unlistenTelemetry: (() => void) | undefined;
    let unlistenScan: (() => void) | undefined;

    async function bootstrap() {
      try {
        const [info, cfg, dash, sched, hist] = await Promise.all([
          getAppInfo(),
          getSettings(),
          getDashboardSummary(),
          getSchedulerSnapshot(),
          getHistory(300),
        ]);
        if (cancelled) return;
        langRef.current = cfg.language;
        setAppInfo(info);
        setSettings(cfg);
        setSummary(dash);
        setScheduler(sched);
        setHistory(hist);
        lastRefreshAtRef.current = Date.now();
        lastCompletedCountRef.current = sched.sessionCompletedCount;
        lastSchedulerStateRef.current = sched.state;

        if (cfg.autoCheckUpdates) {
          void handleCheckUpdates(true);
        }

        const [fnTelemetry, fnScan] = await Promise.all([
          subscribeTelemetry((snap) => {
            if (cancelled) return;
            setScheduler(snap);
            const finishedAnother =
              snap.sessionCompletedCount !== lastCompletedCountRef.current;
            const transitionedToIdle =
              snap.state === "idle" && lastSchedulerStateRef.current !== "idle";

            if (finishedAnother || transitionedToIdle) {
              lastCompletedCountRef.current = snap.sessionCompletedCount;
              scheduleTelemetryRefresh();
            }
            lastSchedulerStateRef.current = snap.state;
          }),
          subscribeScanProgress((progress) => {
            if (cancelled) return;
            setScanProgress(progress);
          }),
        ]);

        if (cancelled) {
          fnTelemetry();
          fnScan();
        } else {
          unlistenTelemetry = fnTelemetry;
          unlistenScan = fnScan;
        }
      } catch (err) {
        if (!cancelled) {
          setLoadError(`Backend-Initialisierung fehlgeschlagen: ${String(err)}`);
        }
      }
    }

    void bootstrap();
    return () => {
      cancelled = true;
      if (unlistenTelemetry) unlistenTelemetry();
      if (unlistenScan) unlistenScan();
      if (refreshTimerRef.current !== null) {
        window.clearTimeout(refreshTimerRef.current);
      }
    };
  }, [handleCheckUpdates, scheduleTelemetryRefresh]);

  useEffect(() => {
    const theme = settings?.theme ?? "system";
    const root = document.documentElement;
    if (theme === "system") {
      root.removeAttribute("data-theme");
    } else {
      root.setAttribute("data-theme", theme);
    }
  }, [settings?.theme]);

  async function handleSaveSettings(updated: AppSettings) {
    const saved = await updateSettings(updated);
    setSettings(saved);
    await refreshAllData();
  }

  async function handleToggleLanguage(lang: AppLanguage) {
    if (!settings || settings.language === lang) return;
    await handleSaveSettings({ ...settings, language: lang });
  }

  async function handleStart() {
    setLoadError(null);
    const snap = await startScheduler();
    setScheduler(snap);
    await refreshAllData();
  }

  async function handlePause() {
    const snap = await pauseScheduler();
    setScheduler(snap);
  }

  async function handleStopAfterCurrent() {
    const snap = await stopAfterCurrent();
    setScheduler(snap);
  }

  async function handleAbortAndCleanup() {
    await abortAndCleanup();
    const snap = await getSchedulerSnapshot();
    setScheduler(snap);
    await refreshAllData();
  }

  const handleScanFolders = useCallback(
    async (paths: string[]) => {
      setScanning(true);
      setLoadError(null);
      setScanProgress({
        folderPath: paths[0] ?? "",
        phase: "discovering",
        discoveredFiles: 0,
        processedFiles: 0,
        totalFiles: 0,
        enqueuedCount: 0,
        skippedCount: 0,
        errorCount: 0,
        currentFile: null,
      });
      try {
        let latestReport: ScanReport | null = null;
        for (const folder of paths) {
          latestReport = await scanFolder(folder);
        }
        if (latestReport) {
          setLastScanReport(latestReport);
        }
        await refreshAllData();
      } catch (err) {
        const en = langRef.current === "en";
        setLoadError(
          en
            ? `Folder scan failed: ${String(err)}`
            : `Ordner-Scan fehlgeschlagen: ${String(err)}`
        );
      } finally {
        setScanning(false);
        setScanProgress(null);
      }
    },
    [refreshAllData]
  );

  async function handleMoveJob(jobId: string, direction: "up" | "down") {
    await moveQueueJob(jobId, direction);
    await refreshAllData();
  }

  async function handleSetPriority(jobId: string, priority: number) {
    await setQueueJobPriority(jobId, priority);
    await refreshAllData();
  }

  async function handleSkipJob(jobId: string) {
    await skipQueueJob(jobId);
    await refreshAllData();
  }

  async function handleRetryJob(jobId: string) {
    await retryQueueJob(jobId);
    await refreshAllData();
  }

  async function handleRetryJobs(jobIds: string[]) {
    await retryQueueJobs(jobIds);
    await refreshAllData();
  }

  async function handleRetryFailedJobs() {
    await retryFailedJobs();
    await refreshAllData();
  }

  async function handleRetryHistoryEntry(historyId: string) {
    const queued = await retryHistoryEntry(historyId);
    if (queued && scheduler.state === "idle") {
      const snap = await startScheduler();
      setScheduler(snap);
    }
    await refreshAllData();
  }

  async function handleRetryFailedHistory() {
    const count = await retryFailedHistoryEntries();
    if (count > 0 && scheduler.state === "idle") {
      const snap = await startScheduler();
      setScheduler(snap);
    }
    await refreshAllData();
  }

  async function handleRemoveJob(jobId: string) {
    await removeQueueJob(jobId);
    await refreshAllData();
  }

  async function handleRemoveJobs(jobIds: string[]) {
    await removeQueueJobs(jobIds);
    await refreshAllData();
  }

  async function handleClearQueue() {
    await clearQueue();
    await refreshAllData();
  }

  async function handleRemoveSkipEntry(sourcePath: string) {
    await removeSkipEntry(sourcePath);
    await refreshAllData();
  }

  async function handleClearSkipList() {
    await clearSkipList();
    await refreshAllData();
  }

  async function handleClearHistory() {
    await clearHistory();
    await refreshAllData();
  }

  async function handleRevealPath(path: string) {
    setLoadError(null);
    try {
      await revealInExplorer(path);
    } catch (err) {
      const en = langRef.current === "en";
      setLoadError(
        en
          ? `Could not open folder in Explorer: ${String(err)}`
          : `Ordner konnte nicht im Explorer geöffnet werden: ${String(err)}`
      );
    }
  }

  const outputPathBySource = useMemo(() => {
    const map: Record<string, string> = {};
    for (const item of history) {
      if (
        (item.status === "replaced" || item.status === "dryRunSaved") &&
        item.outputPath &&
        !map[item.sourcePath]
      ) {
        map[item.sourcePath] = item.outputPath;
      }
    }
    return map;
  }, [history]);

  async function handleInstallUpdate() {
    if (!pendingUpdate) return;
    setInstallingUpdate(true);
    setUpdateInstallError(null);
    setUpdateProgressPct(0);

    let lastError: unknown = null;
    for (let attempt = 1; attempt <= 2; attempt += 1) {
      let totalBytes = 0;
      let downloadedBytes = 0;
      setUpdateProgressPct(0);

      try {
        await pendingUpdate.downloadAndInstall((event) => {
          if (event.event === "Started") {
            totalBytes = event.data.contentLength ?? 0;
          } else if (event.event === "Progress") {
            downloadedBytes += event.data.chunkLength;
            if (totalBytes > 0) {
              setUpdateProgressPct(
                Math.min(100, (downloadedBytes / totalBytes) * 100)
              );
            }
          } else if (event.event === "Finished") {
            setUpdateProgressPct(100);
          }
        });
        await relaunch();
        return;
      } catch (err) {
        lastError = err;
        if (attempt < 2) {
          await new Promise((resolve) => window.setTimeout(resolve, 1200));
        }
      }
    }

    const en = langRef.current === "en";
    const msg = en
      ? `Update installation failed: ${String(lastError)}`
      : `Update-Installation fehlgeschlagen: ${String(lastError)}`;
    setUpdateStatusText(msg);
    setUpdateInstallError(msg);
    setUpdateProgressPct(null);
    setInstallingUpdate(false);
  }

  const queueOpenCount =
    (summary?.pendingCount ?? 0) +
    Math.max(summary?.activeCount ?? 0, scheduler.activeWorkers.length);

  const activeLanguage: AppLanguage = settings?.language ?? "de";

  return (
    <I18nProvider language={activeLanguage}>
      <div className="flex h-screen w-screen overflow-hidden">
        <Sidebar
          activeSection={section}
          onSelect={setSection}
          version={appInfo?.version ?? "0.1.0"}
          dryRun={settings?.dryRun ?? true}
          queueOpenCount={queueOpenCount}
          schedulerState={scheduler.state}
          updateAvailable={pendingUpdate !== null}
          language={activeLanguage}
          onChangeLanguage={(lang) => void handleToggleLanguage(lang)}
          onOpenChangelog={() => setChangelogOpen(true)}
        />

      <main className="flex-1 overflow-y-auto p-4">
        {loadError && (
          <div
            className="mb-3 rounded border px-3 py-2 text-xs"
            style={{
              backgroundColor: "var(--mp-status-err-bg)",
              borderColor: "var(--mp-border)",
              color: "var(--mp-status-err)",
            }}
          >
            {loadError}
          </div>
        )}

        {section === "dashboard" && (
          <DashboardView
            summary={summary}
            scheduler={scheduler}
            history={history}
            pendingUpdate={pendingUpdate}
            installingUpdate={installingUpdate}
            updateProgressPct={updateProgressPct}
            updateInstallError={updateInstallError}
            updateBannerDismissed={
              pendingUpdate !== null && dismissedUpdateVersion === pendingUpdate.version
            }
            onStart={handleStart}
            onPause={handlePause}
            onStopAfterCurrent={handleStopAfterCurrent}
            onAbortAndCleanup={handleAbortAndCleanup}
            onInstallUpdate={handleInstallUpdate}
            onOpenChangelog={() => setChangelogOpen(true)}
            onDismissUpdateBanner={() =>
              setDismissedUpdateVersion(pendingUpdate?.version ?? null)
            }
          />
        )}

        {section === "queue" && (
          <QueueView
            jobs={queueJobs}
            scanning={scanning}
            scanProgress={scanProgress}
            lastScanReport={lastScanReport}
            onDismissScanReport={() => setLastScanReport(null)}
            onScanFolders={handleScanFolders}
            onMoveJob={handleMoveJob}
            onSetPriority={handleSetPriority}
            onSkipJob={handleSkipJob}
            onRetryJob={handleRetryJob}
            onRetryJobs={handleRetryJobs}
            onRetryFailedJobs={handleRetryFailedJobs}
            onRemoveJob={handleRemoveJob}
            onRemoveJobs={handleRemoveJobs}
            onClearQueue={handleClearQueue}
            outputPathBySource={outputPathBySource}
            onRevealPath={handleRevealPath}
            onOpenHistory={() => setSection("history")}
          />
        )}

        {section === "history" && (
          <HistoryView
            history={history}
            skipList={skipList}
            onRemoveSkipEntry={handleRemoveSkipEntry}
            onClearSkipList={handleClearSkipList}
            onClearHistory={handleClearHistory}
            onRetryHistoryEntry={handleRetryHistoryEntry}
            onRetryFailedHistory={handleRetryFailedHistory}
            onRevealPath={handleRevealPath}
          />
        )}

        {section === "pipeline" && settings && (
          <PipelineView
            settings={settings}
            onOpenSettings={() => setSection("settings")}
          />
        )}

        {section === "settings" && settings && (
          <SettingsView
            appInfo={appInfo}
            settings={settings}
            onSave={handleSaveSettings}
            onOpenPipeline={() => setSection("pipeline")}
            onOpenChangelog={() => setChangelogOpen(true)}
            pendingUpdate={pendingUpdate}
            updateStatusText={updateStatusText}
            checkingUpdate={checkingUpdate}
            installingUpdate={installingUpdate}
            updateProgressPct={updateProgressPct}
            onCheckUpdates={() => handleCheckUpdates(false)}
            onInstallUpdate={handleInstallUpdate}
          />
        )}
      </main>
    </div>
    <ChangelogModal
      open={changelogOpen}
      currentVersion={appInfo?.version ?? "1.0.0"}
      pendingUpdate={pendingUpdate}
      onClose={() => setChangelogOpen(false)}
    />
    </I18nProvider>
  );
}

export default App;
