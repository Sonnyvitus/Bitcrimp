import {
  useDeferredValue,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
} from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import {
  ArrowDown,
  ArrowUp,
  ChevronDown,
  ChevronUp,
  FolderOpen,
  FolderPlus,
  RotateCcw,
  Search,
  SkipForward,
  Star,
  Trash2,
  X,
} from "lucide-react";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { PaginationBar } from "../components/PaginationBar";
import {
  formatMb,
  formatResolution,
  formatStatusNote,
  formatStepLabel,
} from "../lib/format";
import { useI18n } from "../lib/i18n";
import { isTauriRuntime } from "../lib/tauri";
import type {
  QueueJob,
  QueueStatus,
  ScanProgress,
  ScanReport,
} from "../types/bitcrimp";

interface QueueViewProps {
  jobs: QueueJob[];
  scanning: boolean;
  scanProgress: ScanProgress | null;
  lastScanReport: ScanReport | null;
  onDismissScanReport: () => void;
  onScanFolders: (paths: string[]) => Promise<void>;
  onMoveJob: (jobId: string, direction: "up" | "down") => Promise<void>;
  onSetPriority: (jobId: string, priority: number) => Promise<void>;
  onSkipJob: (jobId: string) => Promise<void>;
  onRetryJob: (jobId: string) => Promise<void>;
  onRetryJobs: (jobIds: string[]) => Promise<void>;
  onRetryFailedJobs: () => Promise<void>;
  onRemoveJob: (jobId: string) => Promise<void>;
  onRemoveJobs: (jobIds: string[]) => Promise<void>;
  onClearQueue: () => Promise<void>;
  outputPathBySource: Record<string, string>;
  onRevealPath: (path: string) => Promise<void>;
  onOpenHistory: () => void;
}

type SortKey = "order" | "name" | "resolution" | "size";
type SortDir = "ascending" | "descending";
type StatusFilter = "all" | "pending" | "active" | "failed";

function isActiveStatus(status: QueueStatus): boolean {
  return (
    status === "analyzing" ||
    status === "staging" ||
    status === "encoding" ||
    status === "verifying" ||
    status === "copyingBack"
  );
}

function statusColors(status: QueueStatus): { bg: string; fg: string } {
  if (status === "completed") {
    return { bg: "var(--mp-status-ok-bg)", fg: "var(--mp-status-ok)" };
  }
  if (status === "skipped") {
    return { bg: "var(--mp-status-warn-bg)", fg: "var(--mp-status-warn)" };
  }
  if (status === "failed") {
    return { bg: "var(--mp-status-err-bg)", fg: "var(--mp-status-err)" };
  }
  if (isActiveStatus(status)) {
    return { bg: "var(--mp-accent-soft)", fg: "var(--mp-accent)" };
  }
  return { bg: "var(--mp-surface-subtle)", fg: "var(--mp-text-muted)" };
}

export function QueueView({
  jobs,
  scanning,
  scanProgress,
  lastScanReport,
  onDismissScanReport,
  onScanFolders,
  onMoveJob,
  onSetPriority,
  onSkipJob,
  onRetryJob,
  onRetryJobs,
  onRetryFailedJobs,
  onRemoveJob,
  onRemoveJobs,
  onClearQueue,
  outputPathBySource,
  onRevealPath,
  onOpenHistory,
}: QueueViewProps) {
  const { lang, pick } = useI18n();
  const collator = useMemo(
    () => new Intl.Collator(lang, { numeric: true, sensitivity: "base" }),
    [lang]
  );

  const [uncInput, setUncInput] = useState("");
  const [query, setQuery] = useState("");
  const deferredQuery = useDeferredValue(query);
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const [sortKey, setSortKey] = useState<SortKey>("order");
  const [sortDir, setSortDir] = useState<SortDir>("ascending");
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(100);
  const [dragHover, setDragHover] = useState(false);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(() => new Set());
  const [lastClickedId, setLastClickedId] = useState<string | null>(null);
  const [confirmClearOpen, setConfirmClearOpen] = useState(false);
  const selectAllRef = useRef<HTMLInputElement>(null);
  const headingId = useId();

  useEffect(() => {
    const deletableIds = new Set(
      jobs.filter((j) => !isActiveStatus(j.status)).map((j) => j.id)
    );
    setSelectedIds((prev) => {
      let changed = false;
      const next = new Set<string>();
      for (const id of prev) {
        if (deletableIds.has(id)) {
          next.add(id);
        } else {
          changed = true;
        }
      }
      return changed ? next : prev;
    });
  }, [jobs]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    let cancelled = false;

    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (cancelled) return;
        if (event.payload.type === "enter" || event.payload.type === "over") {
          setDragHover(true);
        } else if (event.payload.type === "leave") {
          setDragHover(false);
        } else if (event.payload.type === "drop") {
          setDragHover(false);
          if (event.payload.paths.length > 0) {
            void onScanFolders(event.payload.paths);
          }
        }
      })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      });

    return () => {
      cancelled = true;
      if (unlisten) unlisten();
    };
  }, [onScanFolders]);

  async function handlePickFolders() {
    if (!isTauriRuntime()) return;
    const selected = await open({
      directory: true,
      multiple: true,
      title: pick(
        "Medienordner (lokal oder SMB/UNC) auswählen",
        "Select media folders (local or SMB/UNC)"
      ),
    });
    if (!selected) return;
    const paths = Array.isArray(selected) ? selected : [selected];
    if (paths.length > 0) {
      await onScanFolders(paths);
    }
  }

  async function handleUncSubmit(e: React.FormEvent) {
    e.preventDefault();
    const trimmed = uncInput.trim();
    if (!trimmed) return;
    await onScanFolders([trimmed]);
    setUncInput("");
  }

  function toggleSort(key: SortKey) {
    if (sortKey === key) {
      setSortDir((prev) => (prev === "ascending" ? "descending" : "ascending"));
    } else {
      setSortKey(key);
      setSortDir(key === "size" || key === "resolution" ? "descending" : "ascending");
    }
  }

  const filtered = useMemo(() => {
    const q = deferredQuery.trim().toLowerCase();
    const base = jobs.filter((job) => {
      if (statusFilter === "pending" && job.status !== "pending") return false;
      if (statusFilter === "active" && !isActiveStatus(job.status)) return false;
      if (statusFilter === "failed" && job.status !== "failed") return false;

      if (!q) return true;
      return (
        job.fileName.toLowerCase().includes(q) ||
        job.sourcePath.toLowerCase().includes(q) ||
        (job.codec ?? "").toLowerCase().includes(q)
      );
    });

    const factor = sortDir === "ascending" ? 1 : -1;
    base.sort((a, b) => {
      switch (sortKey) {
        case "name":
          return factor * collator.compare(a.fileName, b.fileName);
        case "size":
          return factor * (a.sourceSizeBytes - b.sourceSizeBytes);
        case "resolution": {
          const pxA = (a.width ?? 0) * (a.height ?? 0);
          const pxB = (b.width ?? 0) * (b.height ?? 0);
          return factor * (pxA - pxB);
        }
        case "order":
        default: {
          if (a.priority !== b.priority) {
            return factor * (b.priority - a.priority);
          }
          return factor * (a.sortOrder - b.sortOrder);
        }
      }
    });

    return base;
  }, [jobs, deferredQuery, statusFilter, sortKey, sortDir, collator]);

  const totalPages = Math.max(1, Math.ceil(filtered.length / pageSize));
  const safePage = Math.min(page, totalPages);

  useEffect(() => {
    setPage(1);
  }, [deferredQuery, statusFilter, sortKey, sortDir, pageSize]);

  useEffect(() => {
    if (page > totalPages) setPage(totalPages);
  }, [page, totalPages]);

  const pagedJobs = useMemo(
    () => filtered.slice((safePage - 1) * pageSize, safePage * pageSize),
    [filtered, safePage, pageSize]
  );

  const selectableVisibleIds = useMemo(
    () => pagedJobs.filter((j) => !isActiveStatus(j.status)).map((j) => j.id),
    [pagedJobs]
  );

  const deletableTotalCount = useMemo(
    () => jobs.filter((j) => !isActiveStatus(j.status)).length,
    [jobs]
  );

  const selectedRetryableIds = useMemo(
    () =>
      jobs
        .filter(
          (j) =>
            selectedIds.has(j.id) &&
            (j.status === "failed" || j.status === "skipped")
        )
        .map((j) => j.id),
    [jobs, selectedIds]
  );

  const pipelineStats = useMemo(() => {
    let pending = 0;
    let inAnalysis = 0;
    let inTranscode = 0;
    let failed = 0;

    for (const j of jobs) {
      if (j.status === "pending" || j.status === "paused") {
        pending += 1;
      } else if (
        j.status === "analyzing" ||
        (j.status === "staging" && j.determinedCq === null)
      ) {
        inAnalysis += 1;
      } else if (
        j.status === "staging" ||
        j.status === "encoding" ||
        j.status === "verifying" ||
        j.status === "copyingBack"
      ) {
        inTranscode += 1;
      } else if (j.status === "failed") {
        failed += 1;
      }
    }

    const activeTotal = inAnalysis + inTranscode;
    const remainingTotal = pending + activeTotal;

    return {
      pending,
      inAnalysis,
      inTranscode,
      activeTotal,
      remainingTotal,
      failed,
    };
  }, [jobs]);

  const allVisibleSelected =
    selectableVisibleIds.length > 0 &&
    selectableVisibleIds.every((id) => selectedIds.has(id));
  const someVisibleSelected = selectableVisibleIds.some((id) =>
    selectedIds.has(id)
  );

  useEffect(() => {
    if (selectAllRef.current) {
      selectAllRef.current.indeterminate =
        someVisibleSelected && !allVisibleSelected;
    }
  }, [someVisibleSelected, allVisibleSelected]);

  function toggleSelectAllVisible() {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (allVisibleSelected) {
        for (const id of selectableVisibleIds) next.delete(id);
      } else {
        for (const id of selectableVisibleIds) next.add(id);
      }
      return next;
    });
  }

  function handleRowSelect(jobId: string, shiftKey: boolean) {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (shiftKey && lastClickedId && lastClickedId !== jobId) {
        const startIdx = selectableVisibleIds.indexOf(lastClickedId);
        const endIdx = selectableVisibleIds.indexOf(jobId);
        if (startIdx !== -1 && endIdx !== -1) {
          const [from, to] =
            startIdx <= endIdx ? [startIdx, endIdx] : [endIdx, startIdx];
          const shouldSelect = !prev.has(jobId);
          for (let i = from; i <= to; i += 1) {
            if (shouldSelect) next.add(selectableVisibleIds[i]);
            else next.delete(selectableVisibleIds[i]);
          }
          return next;
        }
      }

      if (next.has(jobId)) next.delete(jobId);
      else next.add(jobId);
      return next;
    });
    setLastClickedId(jobId);
  }

  async function handleRemoveSelected() {
    if (selectedIds.size === 0) return;
    const ids = [...selectedIds];
    setSelectedIds(new Set());
    await onRemoveJobs(ids);
  }

  async function handleRetrySelected() {
    if (selectedRetryableIds.length === 0) return;
    const ids = [...selectedRetryableIds];
    setSelectedIds((prev) => {
      const next = new Set(prev);
      for (const id of ids) next.delete(id);
      return next;
    });
    await onRetryJobs(ids);
  }

  return (
    <div className="flex flex-col gap-3">
      {/* Kopfzeile + SMB/UNC-Eingabe */}
      <header
        className="flex flex-col gap-3 rounded border px-4 py-3"
        style={{
          backgroundColor: "var(--mp-surface)",
          borderColor: dragHover ? "var(--mp-accent)" : "var(--mp-border)",
        }}
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 id={headingId} className="text-base font-semibold tracking-tight">
              {pick("Warteschlange", "Queue")}
            </h1>
            <p className="text-xs" style={{ color: "var(--mp-text-muted)" }}>
              {pick(
                "SMB-/UNC-Ordner per Dialog, Pfad-Eingabe oder Drag & Drop hinzufügen",
                "Add SMB/UNC folders via dialog, path input, or Drag & Drop"
              )}
            </p>
          </div>

          <button
            type="button"
            disabled={scanning}
            onClick={() => void handlePickFolders()}
            className="mp-btn-primary"
          >
            <FolderPlus className="h-3.5 w-3.5" />
            {scanning
              ? pick("Scanne Ordner...", "Scanning folders...")
              : pick("Ordner wählen", "Choose Folder")}
          </button>
        </div>

        <form onSubmit={handleUncSubmit} className="flex flex-wrap gap-2">
          <input
            type="text"
            value={uncInput}
            onChange={(e) => setUncInput(e.target.value)}
            placeholder={pick(
              "SMB-/UNC-Pfad direkt eingeben, z. B. \\\\NAS\\Filme\\4K",
              "Enter SMB/UNC path directly, e.g. \\\\NAS\\Movies\\4K"
            )}
            className="mp-input flex-1"
          />
          <button
            type="submit"
            disabled={scanning || !uncInput.trim()}
            className="mp-btn"
          >
            {pick("Scannen", "Scan")}
          </button>
        </form>
      </header>

      {/* Live-Fortschritt beim SMB-/Ordnerscan */}
      {scanning && scanProgress && (
        <section
          aria-live="polite"
          className="flex flex-col gap-1.5 rounded border px-3.5 py-2.5 text-xs"
          style={{
            backgroundColor: "var(--mp-surface)",
            borderColor: "var(--mp-border)",
          }}
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex min-w-0 items-center gap-2">
              <span className="font-semibold">
                {scanProgress.phase === "discovering"
                  ? pick("Durchsuche Ordnerstruktur...", "Scanning folder structure...")
                  : pick("Reihe Videodateien ein (Schnell-Scan)...", "Queueing video files (Fast Scan)...")}
              </span>
              <span
                className="truncate text-[11px]"
                style={{ color: "var(--mp-text-muted)" }}
                title={scanProgress.folderPath}
              >
                {scanProgress.folderPath}
              </span>
            </div>

            <span
              className="tabular-nums font-medium"
              style={{ color: "var(--mp-accent)" }}
            >
              {scanProgress.phase === "discovering"
                ? pick(
                    `${scanProgress.discoveredFiles} gefunden`,
                    `${scanProgress.discoveredFiles} found`
                  )
                : `${scanProgress.processedFiles} / ${scanProgress.totalFiles} (${
                    scanProgress.totalFiles > 0
                      ? Math.round(
                          (scanProgress.processedFiles / scanProgress.totalFiles) * 100
                        )
                      : 0
                  }%)`}
            </span>
          </div>

          <div
            className="h-1.5 w-full overflow-hidden rounded-full"
            style={{ backgroundColor: "var(--mp-surface-subtle)" }}
          >
            {scanProgress.phase === "discovering" ? (
              <div
                className="mp-progress-indeterminate h-full rounded-full"
                style={{ backgroundColor: "var(--mp-accent)" }}
              />
            ) : (
              <div
                className="h-full transition-all"
                style={{
                  width: `${
                    scanProgress.totalFiles > 0
                      ? Math.min(
                          100,
                          (scanProgress.processedFiles / scanProgress.totalFiles) * 100
                        )
                      : 0
                  }%`,
                  backgroundColor: "var(--mp-accent)",
                }}
              />
            )}
          </div>

          <div
            className="flex flex-wrap items-center justify-between gap-2 text-[11px]"
            style={{ color: "var(--mp-text-muted)" }}
          >
            <span className="max-w-[420px] truncate">
              {scanProgress.currentFile
                ? pick(
                    `Aktuell: ${scanProgress.currentFile}`,
                    `Current: ${scanProgress.currentFile}`
                  )
                : pick(
                    "Warte auf Antwort vom Share...",
                    "Waiting for response from share..."
                  )}
            </span>
            <span className="tabular-nums">
              +{scanProgress.enqueuedCount} {pick("eingereiht", "queued")} ·{" "}
              {scanProgress.skippedCount} {pick("übersprungen", "skipped")}
              {scanProgress.errorCount > 0
                ? pick(
                    ` · ${scanProgress.errorCount} Fehler`,
                    ` · ${scanProgress.errorCount} errors`
                  )
                : ""}
            </span>
          </div>
        </section>
      )}

      {/* Scan-Bericht */}
      {lastScanReport && (
        <div
          className="flex flex-wrap items-center justify-between gap-2 rounded border px-3 py-2 text-xs"
          style={{
            backgroundColor: "var(--mp-surface)",
            borderColor: "var(--mp-border)",
          }}
        >
          <div className="tabular-nums flex flex-wrap items-center gap-3">
            <span className="font-medium">
              Scan: {lastScanReport.folderPath}
            </span>
            <span style={{ color: "var(--mp-status-ok)" }}>
              +{lastScanReport.enqueuedCount} {pick("eingereiht", "queued")}
            </span>
            <span style={{ color: "var(--mp-text-muted)" }}>
              {pick("Bereits in Liste:", "Already queued:")}{" "}
              {lastScanReport.alreadyQueuedCount} ·{" "}
              {pick("Codec übersprungen:", "Codec skipped:")}{" "}
              {lastScanReport.skippedCodecCount} ·{" "}
              {pick("Kollisionen:", "Collisions:")}{" "}
              {lastScanReport.skippedCollisionCount} ·{" "}
              {pick("Disc-Ordner:", "Disc folders:")}{" "}
              {lastScanReport.skippedDiscCount} ·{" "}
              {pick("Merkliste:", "Skip list:")}{" "}
              {lastScanReport.skippedCachedCount}
              {lastScanReport.skippedTinyCount > 0 && (
                <>
                  {" · "}
                  {pick("Zu klein (< 1 MB):", "Too small (< 1 MB):")}{" "}
                  {lastScanReport.skippedTinyCount}
                </>
              )}
            </span>
            {lastScanReport.errorCount > 0 && (
              <span style={{ color: "var(--mp-status-err)" }}>
                {pick("Fehler:", "Errors:")} {lastScanReport.errorCount}
              </span>
            )}
          </div>
          <button
            type="button"
            onClick={onDismissScanReport}
            className="mp-icon-btn"
            aria-label={pick("Scan-Bericht schließen", "Close scan report")}
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {/* Verbleibende Warteschlange */}
      {jobs.length > 0 && (
        <section
          className="flex flex-col gap-2 rounded border px-3.5 py-2.5 text-xs"
          style={{
            backgroundColor: "var(--mp-surface)",
            borderColor: "var(--mp-border)",
          }}
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-semibold">
              {pick("Verbleibende Warteschlange", "Remaining Queue")}
            </span>
            <div className="flex flex-wrap items-center gap-2">
              <span
                className="tabular-nums"
                style={{ color: "var(--mp-text-muted)" }}
              >
                {pick("Noch offen:", "Remaining:")}{" "}
                <strong style={{ color: "var(--mp-text)" }}>
                  {pipelineStats.remainingTotal}
                </strong>{" "}
                {pick("Videos", "videos")}
              </span>
              {pipelineStats.failed > 0 && (
                <button
                  type="button"
                  onClick={() => void onRetryFailedJobs()}
                  className="mp-btn"
                  title={pick(
                    "Alle fehlgeschlagenen Jobs erneut auf 'Wartend' setzen",
                    "Reset all failed jobs back to 'Queued'"
                  )}
                >
                  <RotateCcw className="h-3.5 w-3.5" />
                  {pick("Alle Fehler neu einreihen", "Retry all failed")} ({pipelineStats.failed})
                </button>
              )}
              <button
                type="button"
                onClick={onOpenHistory}
                className="mp-btn"
              >
                {pick("Zum Verlauf", "Open History")}
              </button>
            </div>
          </div>

          <p className="text-[11px]" style={{ color: "var(--mp-text-muted)" }}>
            {pick(
              "Fertige und übersprungene Videos werden hier automatisch entfernt und stehen mit allen Details im Verlauf. Analyse läuft Just-in-Time direkt vor dem Transcode.",
              "Finished and skipped videos are removed automatically and recorded in History with full details. Analysis runs just-in-time right before each transcode."
            )}
          </p>

          <div className="tabular-nums grid grid-cols-2 gap-2 sm:grid-cols-4">
            <div
              className="rounded border px-2.5 py-1.5"
              style={{
                backgroundColor: "var(--mp-surface-subtle)",
                borderColor: "var(--mp-border)",
              }}
            >
              <div className="text-[11px]" style={{ color: "var(--mp-text-muted)" }}>
                {pick("Verbleibend (Wartend)", "Remaining (Queued)")}
              </div>
              <div className="mt-0.5 text-sm font-semibold">
                {pipelineStats.pending}
              </div>
            </div>
            <div
              className="rounded border px-2.5 py-1.5"
              style={{
                backgroundColor: "var(--mp-surface-subtle)",
                borderColor: "var(--mp-border)",
              }}
            >
              <div className="text-[11px]" style={{ color: "var(--mp-text-muted)" }}>
                {pick("In Voranalyse", "Analyzing")}
              </div>
              <div
                className="mt-0.5 text-sm font-semibold"
                style={{ color: "var(--mp-accent)" }}
              >
                {pipelineStats.inAnalysis}
              </div>
            </div>
            <div
              className="rounded border px-2.5 py-1.5"
              style={{
                backgroundColor: "var(--mp-surface-subtle)",
                borderColor: "var(--mp-border)",
              }}
            >
              <div className="text-[11px]" style={{ color: "var(--mp-text-muted)" }}>
                {pick("Im Transcode", "Transcoding")}
              </div>
              <div
                className="mt-0.5 text-sm font-semibold"
                style={{ color: "var(--mp-accent)" }}
              >
                {pipelineStats.inTranscode}
              </div>
            </div>
            <div
              className="rounded border px-2.5 py-1.5"
              style={{
                backgroundColor: "var(--mp-surface-subtle)",
                borderColor: "var(--mp-border)",
              }}
            >
              <div className="text-[11px]" style={{ color: "var(--mp-text-muted)" }}>
                {pick("Fehlgeschlagen", "Failed")}
              </div>
              <div
                className="mt-0.5 text-sm font-semibold"
                style={{
                  color:
                    pipelineStats.failed > 0
                      ? "var(--mp-status-err)"
                      : "var(--mp-text-muted)",
                }}
              >
                {pipelineStats.failed}
              </div>
            </div>
          </div>
        </section>
      )}

      {/* Such- & Filterleiste */}
      <div
        className="flex flex-wrap items-center justify-between gap-2 rounded border px-3 py-2"
        style={{
          backgroundColor: "var(--mp-surface)",
          borderColor: "var(--mp-border)",
        }}
      >
        <div className="relative min-w-[220px] flex-1">
          <Search
            className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2"
            style={{ color: "var(--mp-text-muted)" }}
          />
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={pick(
              "Dateiname, Codec oder UNC-Pfad filtern...",
              "Filter filename, codec or UNC path..."
            )}
            className="mp-input pl-8"
          />
        </div>

        <div className="flex flex-wrap items-center gap-2 text-xs">
          <label htmlFor="queue-status-filter" style={{ color: "var(--mp-text-muted)" }}>
            Status:
          </label>
          <select
            id="queue-status-filter"
            value={statusFilter}
            onChange={(e) => setStatusFilter(e.target.value as StatusFilter)}
            className="mp-input w-auto"
          >
            <option value="all">{pick("Alle", "All")} ({jobs.length})</option>
            <option value="pending">{pick("Wartend", "Queued")}</option>
            <option value="active">{pick("Aktiv", "Active")}</option>
            <option value="failed">{pick("Fehler", "Failed")}</option>
          </select>

          {selectedRetryableIds.length > 0 && (
            <button
              type="button"
              onClick={() => void handleRetrySelected()}
              className="mp-btn"
              title={pick(
                "Ausgewählte fehlgeschlagene oder übersprungene Videos erneut einreihen",
                "Re-queue selected failed or skipped videos"
              )}
            >
              <RotateCcw className="h-3.5 w-3.5" />
              {pick("Auswahl erneut versuchen", "Retry selected")} ({selectedRetryableIds.length})
            </button>
          )}

          {selectedIds.size > 0 && (
            <button
              type="button"
              onClick={() => void handleRemoveSelected()}
              className="mp-btn-danger"
            >
              <Trash2 className="h-3.5 w-3.5" />
              {pick("Auswahl entfernen", "Remove selected")} ({selectedIds.size})
            </button>
          )}

          {deletableTotalCount > 0 && (
            <button
              type="button"
              onClick={() => setConfirmClearOpen(true)}
              className="mp-btn-danger"
              title={pick(
                "Alle nicht-aktiven Einträge aus der Warteschlange entfernen",
                "Remove all non-active entries from the queue"
              )}
            >
              <Trash2 className="h-3.5 w-3.5" />
              {pick("Warteschlange leeren", "Clear Queue")}
            </button>
          )}
        </div>
      </div>

      {/* Sortierbare Tabelle */}
      <div
        role="region"
        aria-labelledby={headingId}
        tabIndex={0}
        className="overflow-x-auto rounded border"
        style={{
          backgroundColor: "var(--mp-surface)",
          borderColor: "var(--mp-border)",
        }}
      >
        <table className="w-full min-w-[780px] border-collapse text-left text-xs">
          <thead>
            <tr
              className="border-b"
              style={{
                backgroundColor: "var(--mp-surface-subtle)",
                borderColor: "var(--mp-border)",
                color: "var(--mp-text-muted)",
              }}
            >
              <th scope="col" className="w-8 px-2.5 py-1.5">
                <input
                  ref={selectAllRef}
                  type="checkbox"
                  disabled={selectableVisibleIds.length === 0}
                  checked={allVisibleSelected}
                  onChange={toggleSelectAllVisible}
                  aria-label={pick(
                    "Alle sichtbaren Einträge auswählen",
                    "Select all visible entries"
                  )}
                />
              </th>
              <SortableTh
                label={pick("Datei", "File")}
                columnKey="name"
                activeKey={sortKey}
                sortDir={sortDir}
                onSort={toggleSort}
              />
              <SortableTh
                label={pick("Auflösung", "Resolution")}
                columnKey="resolution"
                activeKey={sortKey}
                sortDir={sortDir}
                onSort={toggleSort}
              />
              <th scope="col" className="px-2.5 py-1.5 font-medium">
                Codec
              </th>
              <SortableTh
                label={pick("Größe", "Size")}
                columnKey="size"
                activeKey={sortKey}
                sortDir={sortDir}
                onSort={toggleSort}
                alignRight
              />
              <SortableTh
                label={pick("Reihenfolge", "Order")}
                columnKey="order"
                activeKey={sortKey}
                sortDir={sortDir}
                onSort={toggleSort}
                alignRight
              />
              <th scope="col" className="px-2.5 py-1.5 font-medium">
                Status
              </th>
              <th scope="col" className="px-2.5 py-1.5 text-right font-medium">
                {pick("Aktionen", "Actions")}
              </th>
            </tr>
          </thead>
          <tbody>
            {filtered.length === 0 ? (
              <tr>
                <td
                  colSpan={8}
                  className="px-4 py-8 text-center"
                  style={{ color: "var(--mp-text-muted)" }}
                >
                  {jobs.length === 0
                    ? pick(
                        "Die Warteschlange ist leer. Wähle oben einen Ordner oder ziehe einen Ordner direkt ins Fenster.",
                        "The queue is empty. Choose a folder above or drag & drop one into this window."
                      )
                    : pick(
                        "Keine Einträge passend zum aktuellen Filter.",
                        "No entries matching the current filter."
                      )}
                </td>
              </tr>
            ) : (
              pagedJobs.map((job) => {
                const badge = statusColors(job.status);
                const pending = job.status === "pending";
                const active = isActiveStatus(job.status);
                const retryable = job.status === "failed" || job.status === "skipped";
                const selected = selectedIds.has(job.id);
                const outputPath =
                  job.status === "completed"
                    ? (outputPathBySource[job.sourcePath] ?? job.sourcePath)
                    : null;

                return (
                  <tr
                    key={job.id}
                    className="border-b last:border-b-0"
                    style={{
                      borderColor: "var(--mp-border)",
                      backgroundColor: selected
                        ? "var(--mp-accent-soft)"
                        : undefined,
                    }}
                  >
                    <td className="w-8 px-2.5 py-2">
                      <input
                        type="checkbox"
                        disabled={active}
                        checked={selected}
                        onChange={(e) =>
                          handleRowSelect(
                            job.id,
                            (e.nativeEvent as MouseEvent).shiftKey
                          )
                        }
                        aria-label={pick(
                          `${job.fileName} auswählen`,
                          `Select ${job.fileName}`
                        )}
                      />
                    </td>
                    <td className="max-w-[300px] px-2.5 py-2">
                      <div className="flex items-center gap-1.5">
                        {job.priority > 0 && (
                          <Star
                            className="h-3.5 w-3.5 shrink-0"
                            style={{ color: "var(--mp-accent)" }}
                          />
                        )}
                        <span className="truncate font-medium" title={job.sourcePath}>
                          {job.fileName}
                        </span>
                      </div>
                      {outputPath ? (
                        <button
                          type="button"
                          onClick={() => void onRevealPath(outputPath)}
                          className="flex max-w-full cursor-pointer items-center gap-1 truncate text-left text-[11px] hover:underline"
                          style={{ color: "var(--mp-accent)" }}
                          title={pick(
                            `Im Explorer öffnen: ${outputPath}`,
                            `Reveal in Explorer: ${outputPath}`
                          )}
                        >
                          <FolderOpen className="h-3 w-3 shrink-0" aria-hidden="true" />
                          <span className="truncate">{outputPath}</span>
                        </button>
                      ) : (
                        <div
                          className="truncate text-[11px]"
                          style={{ color: "var(--mp-text-muted)" }}
                          title={job.sourcePath}
                        >
                          {job.folderGroup}
                        </div>
                      )}
                    </td>
                    <td
                      className="tabular-nums px-2.5 py-2 whitespace-nowrap"
                      title={
                        job.width === null
                          ? pick(
                              "Wird direkt vor dem Transcode geprüft",
                              "Checked right before transcoding"
                            )
                          : undefined
                      }
                    >
                      {formatResolution(job.width, job.height)}
                    </td>
                    <td
                      className="px-2.5 py-2 uppercase"
                      title={
                        job.codec === null
                          ? pick(
                              "Wird direkt vor dem Transcode geprüft",
                              "Checked right before transcoding"
                            )
                          : undefined
                      }
                    >
                      {job.codec ?? "—"}
                    </td>
                    <td className="tabular-nums px-2.5 py-2 text-right whitespace-nowrap">
                      {formatMb(job.sourceSizeBytes, lang)}
                    </td>
                    <td className="tabular-nums px-2.5 py-2 text-right">
                      {job.priority > 0 ? `Prio · #${job.sortOrder}` : `#${job.sortOrder}`}
                    </td>
                    <td className="px-2.5 py-2">
                      <span
                        className="inline-block rounded border px-1.5 py-0.5 text-[11px] font-medium"
                        style={{
                          backgroundColor: badge.bg,
                          borderColor: "var(--mp-border)",
                          color: badge.fg,
                        }}
                        title={
                          formatStatusNote(
                            job.errorMessage,
                            job.predictedSavingsPct,
                            lang
                          ) ?? undefined
                        }
                      >
                        {formatStepLabel(job.status, lang)}
                      </span>
                    </td>
                    <td className="px-2.5 py-2">
                      <div className="flex items-center justify-end gap-0.5">
                        <button
                          type="button"
                          className="mp-icon-btn"
                          title={
                            outputPath
                              ? pick(
                                  "Fertige Datei im Explorer anzeigen",
                                  "Reveal finished file in Explorer"
                                )
                              : pick(
                                  "Quellordner im Explorer öffnen",
                                  "Open source folder in Explorer"
                                )
                          }
                          onClick={() =>
                            void onRevealPath(outputPath ?? job.sourcePath)
                          }
                        >
                          <FolderOpen className="h-3.5 w-3.5" />
                        </button>
                        {pending && (
                          <>
                            <button
                              type="button"
                              className="mp-icon-btn"
                              title={
                                job.priority > 0
                                  ? pick("Priorität zurücksetzen", "Reset priority")
                                  : pick("Priorisieren", "Prioritize")
                              }
                              onClick={() =>
                                void onSetPriority(job.id, job.priority > 0 ? 0 : 10)
                              }
                            >
                              <Star className="h-3.5 w-3.5" />
                            </button>
                            <button
                              type="button"
                              className="mp-icon-btn"
                              title={pick("Nach oben", "Move up")}
                              onClick={() => void onMoveJob(job.id, "up")}
                            >
                              <ArrowUp className="h-3.5 w-3.5" />
                            </button>
                            <button
                              type="button"
                              className="mp-icon-btn"
                              title={pick("Nach unten", "Move down")}
                              onClick={() => void onMoveJob(job.id, "down")}
                            >
                              <ArrowDown className="h-3.5 w-3.5" />
                            </button>
                            <button
                              type="button"
                              className="mp-icon-btn"
                              title={pick(
                                "Überspringen (auf Merkliste)",
                                "Skip (add to skip list)"
                              )}
                              onClick={() => void onSkipJob(job.id)}
                            >
                              <SkipForward className="h-3.5 w-3.5" />
                            </button>
                          </>
                        )}
                        {retryable && (
                          <button
                            type="button"
                            className="mp-icon-btn"
                            title={pick(
                              "Erneut in Warteschlange einreihen",
                              "Re-queue job"
                            )}
                            onClick={() => void onRetryJob(job.id)}
                          >
                            <RotateCcw className="h-3.5 w-3.5" />
                          </button>
                        )}
                        <button
                          type="button"
                          disabled={active}
                          className="mp-icon-btn"
                          title={pick(
                            "Aus Warteschlange entfernen",
                            "Remove from queue"
                          )}
                          onClick={() => void onRemoveJob(job.id)}
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </td>
                  </tr>
                );
              })
            )}
          </tbody>
        </table>
      </div>

      <PaginationBar
        totalItems={filtered.length}
        page={safePage}
        pageSize={pageSize}
        onPageChange={setPage}
        onPageSizeChange={(next) => {
          setPageSize(next);
          setPage(1);
        }}
      />

      <ConfirmDialog
        open={confirmClearOpen}
        title={pick("Gesamte Warteschlange leeren?", "Clear entire queue?")}
        description={pick(
          `Alle ${deletableTotalCount} nicht-aktiven Einträge werden aus der Warteschlange entfernt. Falls aktuell Worker laufen, bleiben diese unberührt.`,
          `All ${deletableTotalCount} non-active entries will be removed from the queue. Currently running workers stay untouched.`
        )}
        confirmLabel={pick("Warteschlange leeren", "Clear Queue")}
        destructive
        onConfirm={() => {
          setConfirmClearOpen(false);
          setSelectedIds(new Set());
          void onClearQueue();
        }}
        onCancel={() => setConfirmClearOpen(false)}
      />
    </div>
  );
}

function SortableTh({
  label,
  columnKey,
  activeKey,
  sortDir,
  onSort,
  alignRight = false,
}: {
  label: string;
  columnKey: SortKey;
  activeKey: SortKey;
  sortDir: SortDir;
  onSort: (key: SortKey) => void;
  alignRight?: boolean;
}) {
  const { pick } = useI18n();
  const active = activeKey === columnKey;
  return (
    <th
      scope="col"
      aria-sort={active ? sortDir : undefined}
      className={alignRight ? "text-right" : undefined}
    >
      <button
        type="button"
        aria-description={pick("Sortierbar", "Sortable")}
        onClick={() => onSort(columnKey)}
        className={`mp-th-sort-btn ${alignRight ? "justify-end" : ""}`}
      >
        <span>{label}</span>
        {active &&
          (sortDir === "ascending" ? (
            <ChevronUp className="h-3 w-3 shrink-0" aria-hidden="true" />
          ) : (
            <ChevronDown className="h-3 w-3 shrink-0" aria-hidden="true" />
          ))}
      </button>
    </th>
  );
}
