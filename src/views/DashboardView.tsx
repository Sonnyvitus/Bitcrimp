import { useState } from "react";
import type { Update } from "@tauri-apps/plugin-updater";
import {
  AlertTriangle,
  Check,
  Cpu,
  Download,
  OctagonX,
  Pause,
  Play,
  ScrollText,
  Search,
  ShieldCheck,
  Square,
  Upload,
  X,
} from "lucide-react";
import { ConfirmDialog } from "../components/ConfirmDialog";
import {
  formatDurationHms,
  formatEta,
  formatGb,
  formatGbPrecise,
  formatNumber,
  formatResolution,
  formatSchedulerState,
  formatStepLabel,
} from "../lib/format";
import { useI18n } from "../lib/i18n";
import type {
  DashboardSummary,
  JobHistoryEntry,
  QueueStatus,
  SchedulerSnapshot,
} from "../types/bitcrimp";

const WORKER_STAGES: {
  key: QueueStatus;
  deLabel: string;
  enLabel: string;
  icon: typeof Download;
}[] = [
  { key: "staging", deLabel: "1. Holen", enLabel: "1. Fetch", icon: Download },
  { key: "analyzing", deLabel: "2. Analyse", enLabel: "2. Analyze", icon: Search },
  { key: "encoding", deLabel: "3. Kodieren", enLabel: "3. Encode", icon: Cpu },
  { key: "verifying", deLabel: "4. Prüfen", enLabel: "4. Verify", icon: ShieldCheck },
  { key: "copyingBack", deLabel: "5. Speichern", enLabel: "5. Save", icon: Upload },
];

function workerStageIndex(step: QueueStatus): number {
  const idx = WORKER_STAGES.findIndex((s) => s.key === step);
  return idx >= 0 ? idx : 0;
}

interface DashboardViewProps {
  summary: DashboardSummary | null;
  scheduler: SchedulerSnapshot;
  history: JobHistoryEntry[];
  pendingUpdate: Update | null;
  installingUpdate: boolean;
  updateProgressPct: number | null;
  updateInstallError: string | null;
  updateBannerDismissed: boolean;
  onStart: () => Promise<void>;
  onPause: () => Promise<void>;
  onStopAfterCurrent: () => Promise<void>;
  onAbortAndCleanup: () => Promise<void>;
  onInstallUpdate: () => Promise<void>;
  onOpenChangelog: () => void;
  onDismissUpdateBanner: () => void;
}

export function DashboardView({
  summary,
  scheduler,
  history,
  pendingUpdate,
  installingUpdate,
  updateProgressPct,
  updateInstallError,
  updateBannerDismissed,
  onStart,
  onPause,
  onStopAfterCurrent,
  onAbortAndCleanup,
  onInstallUpdate,
  onOpenChangelog,
  onDismissUpdateBanner,
}: DashboardViewProps) {
  const { lang, pick } = useI18n();
  const [confirmAbortOpen, setConfirmAbortOpen] = useState(false);

  const dryRun = summary?.dryRun ?? true;
  const state = scheduler.state;
  const pending = summary?.pendingCount ?? 0;
  const active = Math.max(summary?.activeCount ?? 0, scheduler.activeWorkers.length);
  const completed = summary?.completedCount ?? 0;
  const skipped = summary?.skippedCount ?? 0;
  const failed = summary?.failedCount ?? 0;
  const totalJobs = pending + active + completed + skipped + failed;
  const doneJobs = completed + skipped + failed;
  const overallPct = totalJobs > 0 ? Math.min(100, (doneJobs / totalJobs) * 100) : 0;

  // Gesamtersparnis in % aus erfolgreich abgeschlossenen Verlaufs-Jobs berechnen
  const savedTotals = history.reduce(
    (acc, item) => {
      if (item.status === "replaced" || item.status === "dryRunSaved") {
        acc.oldBytes += item.oldSizeBytes;
        acc.savedBytes += Math.max(0, item.savingsBytes);
      }
      return acc;
    },
    { oldBytes: 0, savedBytes: 0 }
  );
  const overallSavingsPct =
    savedTotals.oldBytes > 0
      ? (savedTotals.savedBytes / savedTotals.oldBytes) * 100
      : 0;

  const hw = scheduler.hardware;
  const canStart =
    state === "idle" || state === "paused" || state === "stoppingAfterCurrent";
  const canPause = state === "running";
  const canStopAfterCurrent = state === "running" || state === "paused";
  const canAbort =
    state !== "idle" &&
    state !== "shuttingDown" &&
    (scheduler.activeWorkers.length > 0 || state === "running" || state === "paused");

  return (
    <div className="flex flex-col gap-4">
      {/* Kompakte Kopfzeile */}
      <header
        className="flex flex-wrap items-center justify-between gap-3 rounded border px-4 py-3"
        style={{
          backgroundColor: "var(--mp-surface)",
          borderColor: "var(--mp-border)",
        }}
      >
        <div className="flex flex-wrap items-center gap-2.5">
          <h1 className="text-base font-semibold tracking-tight">Dashboard</h1>
          <span
            className="rounded border px-2 py-0.5 text-xs font-medium"
            style={{
              backgroundColor: dryRun
                ? "var(--mp-status-warn-bg)"
                : "var(--mp-status-ok-bg)",
              borderColor: "var(--mp-border)",
              color: dryRun ? "var(--mp-status-warn)" : "var(--mp-status-ok)",
            }}
          >
            {dryRun
              ? pick("Testmodus (Dry-Run)", "Dry-Run Mode")
              : pick("Ersetzen-Modus", "Replace Mode")}
          </span>
          <span
            className="rounded border px-2 py-0.5 text-xs"
            style={{
              backgroundColor: "var(--mp-surface-subtle)",
              borderColor: "var(--mp-border)",
              color: "var(--mp-text-muted)",
            }}
          >
            {formatSchedulerState(state, lang)}
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={!canStart}
            onClick={() => void onStart()}
            className="mp-btn-primary"
          >
            <Play className="h-3.5 w-3.5" />
            {state === "paused" ? pick("Fortsetzen", "Resume") : "Start"}
          </button>
          <button
            type="button"
            disabled={!canPause}
            onClick={() => void onPause()}
            className="mp-btn"
          >
            <Pause className="h-3.5 w-3.5" />
            {pick("Pause", "Pause")}
          </button>
          <button
            type="button"
            disabled={!canStopAfterCurrent}
            onClick={() => void onStopAfterCurrent()}
            className="mp-btn"
          >
            <Square className="h-3.5 w-3.5" />
            {pick("Nach aktuellem Job stoppen", "Stop after current job")}
          </button>
          <button
            type="button"
            disabled={!canAbort}
            onClick={() => setConfirmAbortOpen(true)}
            className="mp-btn-danger"
          >
            <OctagonX className="h-3.5 w-3.5" />
            {pick("Abbrechen", "Abort")}
          </button>
        </div>
      </header>

      {/* Automatische Pause bei getrenntem Speicherort / Netzlaufwerk */}
      {scheduler.pauseReason && (
        <section
          role="status"
          aria-live="polite"
          className="flex flex-wrap items-center justify-between gap-3 rounded border px-4 py-2.5"
          style={{
            backgroundColor: "var(--mp-status-warn-bg)",
            borderColor: "var(--mp-status-warn)",
          }}
        >
          <div className="flex min-w-0 items-center gap-2.5">
            <AlertTriangle
              className="h-4 w-4 shrink-0"
              style={{ color: "var(--mp-status-warn)" }}
              aria-hidden="true"
            />
            <div className="min-w-0 text-xs">
              <div
                className="font-semibold"
                style={{ color: "var(--mp-status-warn)" }}
              >
                {pick("Verarbeitung automatisch pausiert", "Processing automatically paused")}
              </div>
              <div style={{ color: "var(--mp-text)" }}>
                {scheduler.pauseReason}
              </div>
            </div>
          </div>

          <button
            type="button"
            disabled={!canStart}
            onClick={() => void onStart()}
            className="mp-btn-primary"
          >
            <Play className="h-3.5 w-3.5" />
            {pick("Fortsetzen", "Resume")}
          </button>
        </section>
      )}

      {/* Update-Hinweis direkt im Dashboard */}
      {pendingUpdate && !updateBannerDismissed && (
        <section
          role="status"
          aria-live="polite"
          className="flex flex-wrap items-center justify-between gap-3 rounded border px-4 py-2.5"
          style={{
            backgroundColor: "var(--mp-accent-soft)",
            borderColor: "var(--mp-accent)",
          }}
        >
          <div className="flex min-w-0 items-center gap-2.5">
            <Download
              className="h-4 w-4 shrink-0"
              style={{ color: "var(--mp-accent)" }}
              aria-hidden="true"
            />
            <div className="min-w-0 text-xs">
              <div className="font-semibold" style={{ color: "var(--mp-accent)" }}>
                {pick("Update verfügbar:", "Update available:")} v{pendingUpdate.version}
              </div>
              <div style={{ color: "var(--mp-text-muted)" }}>
                {pick(
                  "Eine neue Version von Bitcrimp steht auf GitHub bereit.",
                  "A new version of Bitcrimp is ready on GitHub."
                )}
              </div>
              {updateInstallError && (
                <div
                  className="mt-1 break-all text-[11px]"
                  style={{ color: "var(--mp-status-err)" }}
                >
                  {updateInstallError}
                </div>
              )}
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={installingUpdate}
              onClick={() => void onInstallUpdate()}
              className="mp-btn-primary"
            >
              <Download className="h-3.5 w-3.5" />
              {installingUpdate
                ? updateProgressPct !== null
                  ? pick(
                      `Installiere (${updateProgressPct.toFixed(0)} %)...`,
                      `Installing (${updateProgressPct.toFixed(0)}%)...`
                    )
                  : pick("Installiere...", "Installing...")
                : updateInstallError
                  ? pick("Erneut versuchen", "Retry Update")
                  : pick("Jetzt aktualisieren", "Update Now")}
            </button>
            <button
              type="button"
              onClick={onOpenChangelog}
              className="mp-btn"
            >
              <ScrollText className="h-3.5 w-3.5" />
              {pick("Was ist neu?", "What's New")}
            </button>
            <button
              type="button"
              onClick={onDismissUpdateBanner}
              className="mp-icon-btn"
              title={pick("Hinweis ausblenden", "Dismiss notification")}
              aria-label={pick("Hinweis ausblenden", "Dismiss notification")}
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        </section>
      )}

      {/* 4 Kennzahlen-Karten */}
      <section className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
        <div
          className="rounded border px-3.5 py-3"
          style={{
            backgroundColor: "var(--mp-surface)",
            borderColor: "var(--mp-border)",
          }}
        >
          <div className="text-xs" style={{ color: "var(--mp-text-muted)" }}>
            {pick("Gesamtfortschritt & Restzeit", "Overall Progress & ETA")}
          </div>
          <div className="tabular-nums mt-1 flex items-baseline justify-between">
            <span className="text-lg font-semibold tracking-tight">
              {doneJobs} / {totalJobs}
            </span>
            <span className="text-xs" style={{ color: "var(--mp-text-muted)" }}>
              {overallPct.toFixed(0)}
              {pick(" %", "%")}
            </span>
          </div>
          <div
            className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full"
            style={{ backgroundColor: "var(--mp-surface-subtle)" }}
          >
            <div
              className="h-full transition-all"
              style={{
                width: `${overallPct}%`,
                backgroundColor: "var(--mp-accent)",
              }}
            />
          </div>
          <div
            className="tabular-nums mt-1 text-[11px]"
            style={{ color: "var(--mp-text-muted)" }}
          >
            {pick("Restzeit:", "ETA:")} {formatEta(scheduler.estimatedRemainingSecs, lang)}
          </div>
        </div>

        <MetricCard
          label={pick("Laufzeit des Auftrags", "Session Elapsed")}
          value={formatDurationHms(scheduler.sessionElapsedSecs)}
          sub={pick(
            `Offen: ${pending} · Aktiv: ${active} · Sitzung: ${scheduler.sessionCompletedCount}`,
            `Queued: ${pending} · Active: ${active} · Session: ${scheduler.sessionCompletedCount}`
          )}
        />

        <MetricCard
          label={pick("Eingesparter Speicherplatz", "Disk Space Saved")}
          value={formatGbPrecise(summary?.totalSavedBytes ?? 0, lang)}
          sub={pick(
            `Ersparnis: ${formatNumber(overallSavingsPct, lang, {
              minimumFractionDigits: 1,
              maximumFractionDigits: 1,
            })} % · Übersprungen: ${skipped} · Fehler: ${failed}`,
            `Saved: ${formatNumber(overallSavingsPct, lang, {
              minimumFractionDigits: 1,
              maximumFractionDigits: 1,
            })}% · Skipped: ${skipped} · Failed: ${failed}`
          )}
        />

        <MetricCard
          label={pick("Aktueller Durchsatz", "Current Throughput")}
          value={`${formatNumber(scheduler.totalFps, lang, {
            minimumFractionDigits: 1,
            maximumFractionDigits: 1,
          })} FPS`}
          sub={pick(
            `${formatNumber(scheduler.filesPerHour, lang, {
              minimumFractionDigits: 1,
              maximumFractionDigits: 1,
            })} Dateien/Std.`,
            `${formatNumber(scheduler.filesPerHour, lang, {
              minimumFractionDigits: 1,
              maximumFractionDigits: 1,
            })} files/hr`
          )}
        />
      </section>

      {/* Kompakte Hardware-Leiste */}
      <section
        className="rounded border px-4 py-2.5"
        style={{
          backgroundColor: "var(--mp-surface)",
          borderColor: "var(--mp-border)",
        }}
      >
        <div className="mb-1.5 flex flex-wrap items-center justify-between gap-2">
          <span
            className="text-xs font-medium"
            style={{ color: "var(--mp-text-muted)" }}
          >
            {pick("Hardware-Auslastung", "Hardware Utilization")}
            {hw.gpuName ? ` · ${hw.gpuName}` : ""}
          </span>
          <span
            className="rounded border px-1.5 py-0.5 text-[11px]"
            title={pick(
              "Schützt Festplatten & Netzlaufwerke durch sequenzielles Lesen/Schreiben",
              "Protects drives & network shares via sequential read/write"
            )}
            style={{
              backgroundColor: scheduler.nasIoBusy
                ? "var(--mp-accent-soft)"
                : "var(--mp-surface-subtle)",
              borderColor: "var(--mp-border)",
              color: scheduler.nasIoBusy
                ? "var(--mp-accent)"
                : "var(--mp-text-muted)",
            }}
          >
            {scheduler.nasIoBusy
              ? pick("Speicher-I/O aktiv", "Storage I/O busy")
              : pick("Speicher-I/O frei", "Storage I/O idle")}
          </span>
        </div>

        <div className="tabular-nums grid grid-cols-2 gap-x-6 gap-y-1.5 text-xs sm:grid-cols-3 lg:grid-cols-6">
          <HwStat
            label={pick("GPU-Encode", "GPU Encode")}
            value={
              hw.gpuEncodePct !== null ? `${Math.round(hw.gpuEncodePct)} %` : "— %"
            }
          />
          <HwStat
            label="VRAM"
            value={
              hw.vramUsedBytes !== null && hw.vramTotalBytes !== null
                ? `${formatGb(hw.vramUsedBytes, lang).replace(" GB", "")} / ${formatGb(hw.vramTotalBytes, lang)}`
                : "— / — GB"
            }
          />
          <HwStat
            label={pick("GPU-Temp", "GPU Temp")}
            value={hw.gpuTempC !== null ? `${hw.gpuTempC} °C` : "— °C"}
          />
          <HwStat label="CPU" value={`${Math.round(hw.cpuUsagePct)} %`} />
          <HwStat
            label="RAM"
            value={
              hw.ramTotalBytes > 0
                ? `${formatGb(hw.ramUsedBytes, lang).replace(" GB", "")} / ${formatGb(hw.ramTotalBytes, lang)}`
                : "— / — GB"
            }
          />
          <HwStat
            label={pick("RAM-Disk", "RAM Disk")}
            value={
              hw.ramdiskUsedBytes !== null && hw.ramdiskTotalBytes !== null
                ? `${formatGb(hw.ramdiskUsedBytes, lang).replace(" GB", "")} / ${formatGb(hw.ramdiskTotalBytes, lang)}`
                : "— / — GB"
            }
          />
        </div>
      </section>

      {/* Aktive Worker-Liste */}
      <section
        className="rounded border"
        style={{
          backgroundColor: "var(--mp-surface)",
          borderColor: "var(--mp-border)",
        }}
      >
        <div
          className="flex items-center justify-between border-b px-4 py-2.5"
          style={{ borderColor: "var(--mp-border)" }}
        >
          <h2
            className="text-xs font-semibold tracking-wide uppercase"
            style={{ color: "var(--mp-text-muted)" }}
          >
            {pick("Aktive Worker", "Active Workers")}
          </h2>
          <span
            className="tabular-nums text-xs"
            style={{ color: "var(--mp-text-muted)" }}
          >
            {scheduler.activeWorkers.length} {pick("aktiv", "active")}
          </span>
        </div>

        {scheduler.activeWorkers.length === 0 ? (
          <div
            className="px-4 py-8 text-center text-xs"
            style={{ color: "var(--mp-text-muted)" }}
          >
            {pick(
              "Keine aktiven Worker. Füge in der Warteschlange Ordner hinzu und klicke oben auf „Start“.",
              'No active workers. Add folders in the Queue tab and click "Start" above.'
            )}
          </div>
        ) : (
          <div className="divide-y" style={{ borderColor: "var(--mp-border)" }}>
            {scheduler.activeWorkers.map((w) => {
              const activeIdx = workerStageIndex(w.step);
              const stagePct =
                w.stageProgressPct !== null
                  ? Math.min(100, Math.max(0, w.stageProgressPct))
                  : null;
              const totalPct = Math.min(100, Math.max(0, w.progressPct));

              return (
                <div
                  key={w.jobId}
                  className="flex flex-col gap-2.5 px-4 py-3"
                  style={{ borderColor: "var(--mp-border)" }}
                >
                  {/* Kopfzeile des Workers */}
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex min-w-0 items-center gap-2">
                      <span
                        className="tabular-nums rounded border px-1.5 py-0.5 text-[11px] font-medium"
                        style={{
                          backgroundColor: "var(--mp-surface-subtle)",
                          borderColor: "var(--mp-border)",
                          color: "var(--mp-text-muted)",
                        }}
                      >
                        #{w.slotId}
                      </span>
                      <span className="truncate text-xs font-semibold">
                        {w.fileName}
                      </span>
                      {w.stagingLocation && (
                        <span
                          className="rounded border px-1.5 py-0.5 text-[10px] font-semibold uppercase"
                          style={{
                            backgroundColor:
                              w.stagingLocation === "ram"
                                ? "var(--mp-accent-soft)"
                                : "var(--mp-status-warn-bg)",
                            borderColor: "var(--mp-border)",
                            color:
                              w.stagingLocation === "ram"
                                ? "var(--mp-accent)"
                                : "var(--mp-status-warn)",
                          }}
                        >
                          {w.stagingLocation === "ram" ? "RAM" : "SSD"}
                        </span>
                      )}
                    </div>

                    <div
                      className="tabular-nums flex flex-wrap items-center gap-3 text-[11px]"
                      style={{ color: "var(--mp-text-muted)" }}
                    >
                      <span>{formatResolution(w.width, w.height)}</span>
                      <span>
                        CQ: {w.determinedCq !== null ? w.determinedCq : "—"}
                      </span>
                      <span>
                        {w.qualityMetric}{" "}
                        {formatNumber(w.qualityTarget, lang, {
                          minimumFractionDigits: 1,
                          maximumFractionDigits: 1,
                        })}
                      </span>
                      <span
                        className="rounded border px-1.5 py-0.5 font-medium"
                        style={{
                          backgroundColor: "var(--mp-surface-subtle)",
                          borderColor: "var(--mp-border)",
                          color: "var(--mp-text)",
                        }}
                      >
                        {pick("Gesamt", "Total")}: {totalPct.toFixed(0)} %
                      </span>
                    </div>
                  </div>

                  {/* 5-Schritte-Prozessleiste */}
                  <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-5">
                    {WORKER_STAGES.map((stage, idx) => {
                      const StageIcon = stage.icon;
                      const isDone = idx < activeIdx;
                      const isActive = idx === activeIdx;
                      const stageLabel = pick(stage.deLabel, stage.enLabel);

                      return (
                        <div
                          key={stage.key}
                          className="flex flex-col justify-between gap-1.5 rounded border px-2 py-1.5"
                          style={{
                            backgroundColor: isDone
                              ? "var(--mp-status-ok-bg)"
                              : isActive
                                ? "var(--mp-accent-soft)"
                                : "var(--mp-surface-subtle)",
                            borderColor: isActive
                              ? "var(--mp-accent)"
                              : "var(--mp-border)",
                            color: isDone
                              ? "var(--mp-status-ok)"
                              : isActive
                                ? "var(--mp-accent)"
                                : "var(--mp-text-muted)",
                          }}
                        >
                          <div className="flex items-center justify-between gap-1 text-[11px] font-medium">
                            <span className="flex min-w-0 items-center gap-1">
                              {isDone ? (
                                <Check className="h-3 w-3 shrink-0" aria-hidden="true" />
                              ) : (
                                <StageIcon className="h-3 w-3 shrink-0" aria-hidden="true" />
                              )}
                              <span className="truncate">{stageLabel}</span>
                            </span>
                            <span className="tabular-nums shrink-0 text-[10px]">
                              {isDone
                                ? "100 %"
                                : isActive
                                  ? stagePct !== null
                                    ? `${Math.round(stagePct)} %`
                                    : "…"
                                  : "—"}
                            </span>
                          </div>

                          <div
                            className="h-1 w-full overflow-hidden rounded-full"
                            style={{
                              backgroundColor: isActive
                                ? "var(--mp-surface)"
                                : "var(--mp-border)",
                            }}
                          >
                            {isDone ? (
                              <div
                                className="h-full w-full"
                                style={{ backgroundColor: "var(--mp-status-ok)" }}
                              />
                            ) : isActive ? (
                              stagePct !== null ? (
                                <div
                                  className="h-full transition-all"
                                  style={{
                                    width: `${stagePct}%`,
                                    backgroundColor: "var(--mp-accent)",
                                  }}
                                />
                              ) : (
                                <div
                                  className="mp-progress-indeterminate h-full rounded-full"
                                  style={{ backgroundColor: "var(--mp-accent)" }}
                                />
                              )
                            ) : null}
                          </div>
                        </div>
                      );
                    })}
                  </div>

                  {/* Live-Statusdetail & Geschwindigkeit */}
                  <div
                    className="flex flex-wrap items-center justify-between gap-3 text-[11px]"
                    style={{ color: "var(--mp-text-muted)" }}
                  >
                    <span className="min-w-0 truncate font-medium" style={{ color: "var(--mp-text)" }}>
                      {w.stageDetail ?? formatStepLabel(w.step, lang)}
                    </span>

                    <div className="tabular-nums flex items-center gap-3">
                      <div
                        className="h-1.5 w-24 overflow-hidden rounded-full"
                        style={{ backgroundColor: "var(--mp-surface-subtle)" }}
                        title={pick(
                          `Gesamtfortschritt: ${totalPct.toFixed(0)} %`,
                          `Overall progress: ${totalPct.toFixed(0)}%`
                        )}
                      >
                        <div
                          className="h-full transition-all"
                          style={{
                            width: `${totalPct}%`,
                            backgroundColor: "var(--mp-accent)",
                          }}
                        />
                      </div>
                      <span>
                        {w.fps !== null
                          ? `${formatNumber(w.fps, lang, {
                              maximumFractionDigits: 1,
                            })} FPS`
                          : "— FPS"}
                      </span>
                      <span>
                        {pick("Rest:", "ETA:")} {formatEta(w.etaSecs, lang)}
                      </span>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      <ConfirmDialog
        open={confirmAbortOpen}
        title={pick("Laufende Jobs sofort abbrechen?", "Abort running jobs immediately?")}
        description={pick(
          "Alle aktiven ab-av1- und FFmpeg-Prozesse werden beendet, unterbrochene Jobs wieder auf 'Wartend' gesetzt und temporäre Arbeitsordner auf RAM-Disk und SSD aufgeräumt.",
          "All active ab-av1 and FFmpeg processes will be terminated, interrupted jobs reset to 'Queued', and temporary folders on RAM disk and SSD cleaned up."
        )}
        confirmLabel={pick("Sofort abbrechen", "Abort Immediately")}
        destructive
        onConfirm={() => {
          setConfirmAbortOpen(false);
          void onAbortAndCleanup();
        }}
        onCancel={() => setConfirmAbortOpen(false)}
      />
    </div>
  );
}

function MetricCard({
  label,
  value,
  sub,
}: {
  label: string;
  value: string;
  sub: string;
}) {
  return (
    <div
      className="rounded border px-3.5 py-3"
      style={{
        backgroundColor: "var(--mp-surface)",
        borderColor: "var(--mp-border)",
      }}
    >
      <div className="text-xs" style={{ color: "var(--mp-text-muted)" }}>
        {label}
      </div>
      <div className="tabular-nums mt-1 text-lg font-semibold tracking-tight">
        {value}
      </div>
      <div
        className="tabular-nums mt-0.5 text-[11px]"
        style={{ color: "var(--mp-text-muted)" }}
      >
        {sub}
      </div>
    </div>
  );
}

function HwStat({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-center justify-between gap-2">
      <span style={{ color: "var(--mp-text-muted)" }}>{label}</span>
      <span className="font-medium">{value}</span>
    </div>
  );
}
