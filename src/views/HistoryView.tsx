import { useDeferredValue, useEffect, useId, useMemo, useState } from "react";
import {
  ChevronDown,
  ChevronUp,
  FileWarning,
  FolderOpen,
  Info,
  RotateCcw,
  Search,
  Trash2,
} from "lucide-react";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { HelpTip } from "../components/HelpTip";
import { LogModal } from "../components/LogModal";
import { PaginationBar } from "../components/PaginationBar";
import type { AppLanguage } from "../types/bitcrimp";
import {
  formatDurationHms,
  formatGbPrecise,
  formatHistoryShortReason,
  formatHistoryStatus,
  formatMb,
  formatNumber,
  formatPredictedSavings,
  formatSkipReason,
  formatStatusNote,
  formatTimestamp,
} from "../lib/format";
import { useI18n } from "../lib/i18n";
import type {
  HistoryStatus,
  JobHistoryEntry,
  SkipListEntry,
} from "../types/bitcrimp";

interface HistoryViewProps {
  history: JobHistoryEntry[];
  skipList: SkipListEntry[];
  onRemoveSkipEntry: (sourcePath: string) => Promise<void>;
  onClearSkipList: () => Promise<void>;
  onClearHistory: () => Promise<void>;
  onRetryHistoryEntry: (historyId: string) => Promise<void>;
  onRetryFailedHistory: () => Promise<void>;
  onRevealPath: (path: string) => Promise<void>;
}

type HistorySortKey = "finishedAt" | "fileName" | "savingsPct" | "durationSecs";
type SortDir = "ascending" | "descending";

function historyBadgeColors(status: HistoryStatus): { bg: string; fg: string } {
  switch (status) {
    case "replaced":
      return { bg: "var(--mp-status-ok-bg)", fg: "var(--mp-status-ok)" };
    case "dryRunSaved":
      return { bg: "var(--mp-accent-soft)", fg: "var(--mp-accent)" };
    case "skipped":
      return { bg: "var(--mp-status-warn-bg)", fg: "var(--mp-status-warn)" };
    case "failed":
      return { bg: "var(--mp-status-err-bg)", fg: "var(--mp-status-err)" };
  }
}

function buildStatusTooltip(item: JobHistoryEntry, lang: AppLanguage): string {
  if (item.status === "skipped" || item.status === "failed") {
    return (
      formatStatusNote(item.errorLog, item.savingsPct, lang) ??
      (lang === "en"
        ? "No additional details recorded."
        : "Keine weiteren Details gespeichert.")
    );
  }

  const parts: string[] = [
    item.status === "replaced"
      ? lang === "en"
        ? "Original safely replaced"
        : "Original sicher ersetzt"
      : lang === "en"
        ? "Dry-Run output saved (.av1.mkv)"
        : "Testdatei gespeichert (.av1.mkv)",
  ];
  if (item.encoderProfile) {
    parts.push(
      lang === "en"
        ? `Profile ${item.encoderProfile.toUpperCase()}`
        : `Profil ${item.encoderProfile.toUpperCase()}`
    );
  }
  if (item.determinedCq !== null) {
    parts.push(`CQ ${item.determinedCq}`);
  }
  if (item.qualityMetric && item.qualityScore !== null) {
    const scoreStr = formatNumber(item.qualityScore, lang, {
      minimumFractionDigits: 1,
      maximumFractionDigits: 1,
    });
    parts.push(`${item.qualityMetric.toUpperCase()} ${scoreStr}`);
  }
  if (item.savingsBytes > 0 && item.savingsPct !== null) {
    const pctStr = formatNumber(item.savingsPct, lang, {
      minimumFractionDigits: 1,
      maximumFractionDigits: 1,
    });
    parts.push(
      lang === "en"
        ? `${formatMb(item.savingsBytes, lang)} saved (${pctStr}%)`
        : `${formatMb(item.savingsBytes, lang)} gespart (${pctStr} %)`
    );
  }
  return parts.join(" · ");
}

export function HistoryView({
  history,
  skipList,
  onRemoveSkipEntry,
  onClearSkipList,
  onClearHistory,
  onRetryHistoryEntry,
  onRetryFailedHistory,
  onRevealPath,
}: HistoryViewProps) {
  const { lang, pick } = useI18n();
  const collator = useMemo(
    () => new Intl.Collator(lang, { numeric: true, sensitivity: "base" }),
    [lang]
  );

  const [tab, setTab] = useState<"history" | "skiplist">("history");
  const [query, setQuery] = useState("");
  const deferredQuery = useDeferredValue(query);
  const [statusFilter, setStatusFilter] = useState<"all" | HistoryStatus>("all");
  const [sortKey, setSortKey] = useState<HistorySortKey>("finishedAt");
  const [sortDir, setSortDir] = useState<SortDir>("descending");
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(100);
  const [selectedLog, setSelectedLog] = useState<JobHistoryEntry | null>(null);
  const [confirmClearSkipOpen, setConfirmClearSkipOpen] = useState(false);
  const [confirmClearHistoryOpen, setConfirmClearHistoryOpen] = useState(false);
  const headingId = useId();

  function toggleSort(key: HistorySortKey) {
    if (sortKey === key) {
      setSortDir((prev) => (prev === "ascending" ? "descending" : "ascending"));
    } else {
      setSortKey(key);
      setSortDir(key === "fileName" ? "ascending" : "descending");
    }
  }

  const filteredHistory = useMemo(() => {
    const q = deferredQuery.trim().toLowerCase();
    const list = history.filter((h) => {
      if (statusFilter !== "all" && h.status !== statusFilter) return false;
      if (!q) return true;
      return (
        h.fileName.toLowerCase().includes(q) ||
        h.sourcePath.toLowerCase().includes(q)
      );
    });

    const factor = sortDir === "ascending" ? 1 : -1;
    list.sort((a, b) => {
      switch (sortKey) {
        case "fileName":
          return factor * collator.compare(a.fileName, b.fileName);
        case "savingsPct":
          return factor * ((a.savingsPct ?? -999) - (b.savingsPct ?? -999));
        case "durationSecs":
          return factor * (a.durationSecs - b.durationSecs);
        case "finishedAt":
        default:
          return factor * a.finishedAt.localeCompare(b.finishedAt);
      }
    });
    return list;
  }, [history, deferredQuery, statusFilter, sortKey, sortDir, collator]);

  const filteredSkip = useMemo(() => {
    const q = deferredQuery.trim().toLowerCase();
    if (!q) return skipList;
    return skipList.filter(
      (s) =>
        s.fileName.toLowerCase().includes(q) ||
        s.sourcePath.toLowerCase().includes(q)
    );
  }, [skipList, deferredQuery]);

  const activeTotalItems =
    tab === "history" ? filteredHistory.length : filteredSkip.length;
  const totalPages = Math.max(1, Math.ceil(activeTotalItems / pageSize));
  const safePage = Math.min(page, totalPages);

  useEffect(() => {
    setPage(1);
  }, [tab, deferredQuery, statusFilter, sortKey, sortDir, pageSize]);

  useEffect(() => {
    if (page > totalPages) setPage(totalPages);
  }, [page, totalPages]);

  const pagedHistory = useMemo(
    () => filteredHistory.slice((safePage - 1) * pageSize, safePage * pageSize),
    [filteredHistory, safePage, pageSize]
  );

  const pagedSkip = useMemo(
    () => filteredSkip.slice((safePage - 1) * pageSize, safePage * pageSize),
    [filteredSkip, safePage, pageSize]
  );

  const stats = useMemo(() => {
    return history.reduce(
      (acc, h) => {
        if (h.status === "replaced") acc.replaced += 1;
        else if (h.status === "dryRunSaved") acc.dryRun += 1;
        else if (h.status === "skipped") acc.skipped += 1;
        else if (h.status === "failed") acc.failed += 1;
        acc.savedBytes += Math.max(0, h.savingsBytes);
        return acc;
      },
      { replaced: 0, dryRun: 0, skipped: 0, failed: 0, savedBytes: 0 }
    );
  }, [history]);

  return (
    <div className="flex flex-col gap-3">
      <header
        className="flex flex-wrap items-center justify-between gap-3 rounded border px-4 py-3"
        style={{
          backgroundColor: "var(--mp-surface)",
          borderColor: "var(--mp-border)",
        }}
      >
        <div>
          <h1 id={headingId} className="text-base font-semibold tracking-tight">
            {pick("Verlauf & Statistik", "History & Stats")}
          </h1>
          <p className="text-xs" style={{ color: "var(--mp-text-muted)" }}>
            {pick(
              "Durchsuchbarer SQLite-Verlauf und Verwaltung der Merkliste",
              "Searchable SQLite history and skip list management"
            )}
          </p>
        </div>

        <div className="flex items-center gap-2">
          <div
            className="inline-flex rounded border p-0.5 text-xs"
            style={{
              backgroundColor: "var(--mp-surface-subtle)",
              borderColor: "var(--mp-border)",
            }}
          >
            <button
              type="button"
              onClick={() => setTab("history")}
              className="rounded px-2.5 py-1 font-medium"
              style={{
                backgroundColor:
                  tab === "history" ? "var(--mp-accent-soft)" : "transparent",
                color: tab === "history" ? "var(--mp-accent)" : "var(--mp-text)",
              }}
            >
              {pick("Verlauf", "History")} ({history.length})
            </button>
            <button
              type="button"
              onClick={() => setTab("skiplist")}
              className="rounded px-2.5 py-1 font-medium"
              style={{
                backgroundColor:
                  tab === "skiplist" ? "var(--mp-accent-soft)" : "transparent",
                color: tab === "skiplist" ? "var(--mp-accent)" : "var(--mp-text)",
              }}
            >
              {pick("Merkliste", "Skip List")} ({skipList.length})
            </button>
          </div>

          {tab === "history" && stats.failed > 0 && (
            <button
              type="button"
              onClick={() => void onRetryFailedHistory()}
              className="mp-btn"
              title={pick(
                "Alle fehlgeschlagenen Videos erneut einreihen und starten",
                "Re-enqueue and restart all failed videos"
              )}
            >
              <RotateCcw className="h-3.5 w-3.5" />
              {pick("Fehler neu starten", "Retry Failed")} ({stats.failed})
            </button>
          )}

          {tab === "history" && history.length > 0 && (
            <button
              type="button"
              onClick={() => setConfirmClearHistoryOpen(true)}
              className="mp-btn-danger"
            >
              <Trash2 className="h-3.5 w-3.5" />
              {pick("Verlauf leeren", "Clear History")}
            </button>
          )}

          {tab === "skiplist" && skipList.length > 0 && (
            <button
              type="button"
              onClick={() => setConfirmClearSkipOpen(true)}
              className="mp-btn-danger"
            >
              <Trash2 className="h-3.5 w-3.5" />
              {pick("Alle zurücksetzen", "Reset All")}
            </button>
          )}
        </div>
      </header>

      {/* Kompakte Statistik-Leiste */}
      {tab === "history" && (
        <div
          className="tabular-nums flex flex-wrap items-center gap-4 rounded border px-3.5 py-2 text-xs"
          style={{
            backgroundColor: "var(--mp-surface)",
            borderColor: "var(--mp-border)",
            color: "var(--mp-text-muted)",
          }}
        >
          <span>
            {pick("Ersetzt:", "Replaced:")}{" "}
            <strong style={{ color: "var(--mp-status-ok)" }}>{stats.replaced}</strong>
          </span>
          <span>
            {pick("Testmodus:", "Dry-Run:")}{" "}
            <strong style={{ color: "var(--mp-accent)" }}>{stats.dryRun}</strong>
          </span>
          <span>
            {pick("Übersprungen:", "Skipped:")}{" "}
            <strong style={{ color: "var(--mp-status-warn)" }}>{stats.skipped}</strong>
          </span>
          <span>
            {pick("Fehler:", "Failed:")}{" "}
            <strong style={{ color: "var(--mp-status-err)" }}>{stats.failed}</strong>
          </span>
          <span className="ml-auto">
            {pick("Gesamt gespart:", "Total saved:")}{" "}
            <strong style={{ color: "var(--mp-text)" }}>
              {formatGbPrecise(stats.savedBytes, lang)}
            </strong>
          </span>
        </div>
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
              "Im Verlauf oder in der Merkliste suchen...",
              "Search history or skip list..."
            )}
            className="mp-input pl-8"
          />
        </div>

        {tab === "history" && (
          <div className="flex items-center gap-2 text-xs">
            <label htmlFor="hist-status" style={{ color: "var(--mp-text-muted)" }}>
              Status:
            </label>
            <select
              id="hist-status"
              value={statusFilter}
              onChange={(e) =>
                setStatusFilter(e.target.value as "all" | HistoryStatus)
              }
              className="mp-input w-auto"
            >
              <option value="all">{pick("Alle", "All")}</option>
              <option value="replaced">{pick("Ersetzt", "Replaced")}</option>
              <option value="dryRunSaved">{pick("Testmodus", "Dry-Run")}</option>
              <option value="skipped">{pick("Übersprungen", "Skipped")}</option>
              <option value="failed">{pick("Fehler", "Failed")}</option>
            </select>
          </div>
        )}
      </div>

      {tab === "skiplist" && (
        <aside
          className="flex items-start gap-2.5 rounded border px-3.5 py-2.5 text-xs leading-relaxed"
          style={{
            backgroundColor: "var(--mp-surface)",
            borderColor: "var(--mp-border)",
          }}
        >
          <Info
            className="mt-0.5 h-4 w-4 shrink-0"
            style={{ color: "var(--mp-accent)" }}
            aria-hidden="true"
          />
          <div>
            <div className="font-semibold">
              {pick(
                "Warum stehen Videos auf der Merkliste? Das ist kein Fehler.",
                "Why are videos on the skip list? This is not an error."
              )}
            </div>
            <p className="mt-0.5" style={{ color: "var(--mp-text-muted)" }}>
              {pick(
                "Alte oder bereits stark komprimierte Dateien (z. B. kleine SD-.avi-Videos mit niedriger Bitrate) lassen sich bei hoher Qualität oft nicht weiter verkleinern – manchmal würde eine neue Datei sogar größer werden. Bitcrimp schützt dann automatisch das Original. Die größte Platzersparnis entsteht bei größeren HD- und 4K-Videos mit hoher Datenrate.",
                "Old or already heavily compressed files (such as small low-bitrate SD .avi videos) often cannot shrink further at high visual quality – sometimes a re-encode would even be larger. Bitcrimp automatically protects those originals. The biggest space savings come from larger high-bitrate HD and 4K videos."
              )}
            </p>
          </div>
        </aside>
      )}

      {/* Tabelle */}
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
        {tab === "history" ? (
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
                <SortableTh
                  label={pick("Zeitstempel", "Timestamp")}
                  columnKey="finishedAt"
                  activeKey={sortKey}
                  sortDir={sortDir}
                  onSort={toggleSort}
                />
                <SortableTh
                  label={pick("Datei", "File")}
                  columnKey="fileName"
                  activeKey={sortKey}
                  sortDir={sortDir}
                  onSort={toggleSort}
                />
                <th scope="col" className="px-2.5 py-1.5 text-right font-medium">
                  {pick("Alt → Neu", "Old → New")}
                </th>
                <SortableTh
                  label={pick("Ersparnis", "Savings")}
                  columnKey="savingsPct"
                  activeKey={sortKey}
                  sortDir={sortDir}
                  onSort={toggleSort}
                  alignRight
                  helpText={pick(
                    "Prozentuale Platzersparnis gegenüber dem Original. Bei übersprungenen Videos bedeutet „+X % größer“, dass ein Neukodieren das Video bei gleicher Qualität vergrößert hätte.",
                    'Space saved compared to the original file. For skipped videos, "+X% larger" means re-encoding at target quality would have increased file size.'
                  )}
                />
                <th scope="col" className="px-2.5 py-1.5 text-right font-medium">
                  <span className="inline-flex items-center justify-end gap-1">
                    <span>{pick("CQ / Qualität", "CQ / Quality")}</span>
                    <HelpTip
                      label={pick("CQ / Qualität", "CQ / Quality")}
                      text={pick(
                        "CQ = von ab-av1 automatisch gewählte Kompressionsstufe (höher = kleiner). Daneben steht der gemessene VMAF-/XPSNR-Wert der Stichprobe.",
                        "CQ = compression level chosen automatically by ab-av1 (higher = smaller). Next to it is the measured sample VMAF/XPSNR score."
                      )}
                    />
                  </span>
                </th>
                <SortableTh
                  label={pick("Dauer", "Duration")}
                  columnKey="durationSecs"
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
              {filteredHistory.length === 0 ? (
                <tr>
                  <td
                    colSpan={8}
                    className="px-4 py-8 text-center"
                    style={{ color: "var(--mp-text-muted)" }}
                  >
                    {pick(
                      "Keine passenden Verlaufseinträge vorhanden.",
                      "No matching history entries found."
                    )}
                  </td>
                </tr>
              ) : (
                pagedHistory.map((item) => {
                  const badge = historyBadgeColors(item.status);
                  const targetPath = item.outputPath ?? item.sourcePath;
                  const hasOutput =
                    (item.status === "replaced" || item.status === "dryRunSaved") &&
                    item.outputPath !== null;
                  const statusTooltip = buildStatusTooltip(item, lang);
                  const shortReason = formatHistoryShortReason(
                    item.status,
                    item.errorLog,
                    item.savingsPct,
                    lang
                  );
                  const savingsTooltip =
                    item.savingsBytes > 0
                      ? pick(
                          `Eingespart: ${formatMb(item.savingsBytes, lang)} (${formatGbPrecise(item.savingsBytes, lang)})`,
                          `Saved: ${formatMb(item.savingsBytes, lang)} (${formatGbPrecise(item.savingsBytes, lang)})`
                        )
                      : undefined;
                  const qualityTooltip = [
                    item.determinedCq !== null ? `CQ ${item.determinedCq}` : null,
                    item.qualityMetric && item.qualityScore !== null
                      ? `${item.qualityMetric.toUpperCase()} ${formatNumber(item.qualityScore, lang, {
                          minimumFractionDigits: 1,
                          maximumFractionDigits: 1,
                        })}`
                      : null,
                    item.encoderProfile
                      ? `${pick("Profil", "Profile")}: ${item.encoderProfile.toUpperCase()}`
                      : null,
                  ]
                    .filter((part): part is string => part !== null)
                    .join(" · ");
                  return (
                    <tr
                      key={item.id}
                      className="border-b last:border-b-0"
                      style={{ borderColor: "var(--mp-border)" }}
                    >
                      <td className="tabular-nums px-2.5 py-2 whitespace-nowrap">
                        {formatTimestamp(item.finishedAt, lang)}
                      </td>
                      <td className="max-w-[260px] px-2.5 py-2">
                        <div className="truncate font-medium" title={item.sourcePath}>
                          {item.fileName}
                        </div>
                        <button
                          type="button"
                          onClick={() => void onRevealPath(targetPath)}
                          className="flex max-w-full cursor-pointer items-center gap-1 truncate text-left text-[11px] hover:underline"
                          style={{
                            color: hasOutput
                              ? "var(--mp-accent)"
                              : "var(--mp-text-muted)",
                          }}
                          title={pick(
                            `Im Explorer anzeigen: ${targetPath}`,
                            `Reveal in Explorer: ${targetPath}`
                          )}
                        >
                          <FolderOpen className="h-3 w-3 shrink-0" aria-hidden="true" />
                          <span className="truncate">{targetPath}</span>
                        </button>
                      </td>
                      <td
                        className="tabular-nums px-2.5 py-2 text-right whitespace-nowrap"
                        title={savingsTooltip}
                      >
                        {formatMb(item.oldSizeBytes, lang)} →{" "}
                        {item.newSizeBytes !== null
                          ? formatMb(item.newSizeBytes, lang)
                          : "—"}
                      </td>
                      <td
                        className="tabular-nums px-2.5 py-2 text-right whitespace-nowrap"
                        title={savingsTooltip ?? statusTooltip}
                      >
                        {item.savingsPct !== null
                          ? item.status === "skipped" || item.savingsPct < 0
                            ? formatPredictedSavings(item.savingsPct, lang)
                            : `${formatNumber(item.savingsPct, lang, {
                                minimumFractionDigits: 1,
                                maximumFractionDigits: 1,
                              })} %`
                          : "—"}
                      </td>
                      <td
                        className="tabular-nums px-2.5 py-2 text-right whitespace-nowrap"
                        title={qualityTooltip || undefined}
                      >
                        {item.determinedCq ?? "—"} /{" "}
                        {item.qualityScore !== null
                          ? formatNumber(item.qualityScore, lang, {
                              minimumFractionDigits: 1,
                              maximumFractionDigits: 1,
                            })
                          : "—"}
                      </td>
                      <td className="tabular-nums px-2.5 py-2 text-right whitespace-nowrap">
                        {formatDurationHms(item.durationSecs)}
                      </td>
                      <td className="px-2.5 py-2">
                        <span className="inline-flex items-center gap-1">
                          <span
                            className="inline-block rounded border px-1.5 py-0.5 text-[11px] font-medium"
                            style={{
                              backgroundColor: badge.bg,
                              borderColor: "var(--mp-border)",
                              color: badge.fg,
                            }}
                            title={statusTooltip}
                          >
                            {formatHistoryStatus(item.status, lang)}
                          </span>
                          <HelpTip
                            label={formatHistoryStatus(item.status, lang)}
                            text={statusTooltip}
                          />
                        </span>
                        {shortReason && (
                          <div
                            className="mt-0.5 max-w-[180px] truncate text-[11px]"
                            style={{ color: "var(--mp-text-muted)" }}
                            title={statusTooltip}
                          >
                            {shortReason}
                          </div>
                        )}
                      </td>
                      <td className="px-2.5 py-2 text-right">
                        <div className="flex items-center justify-end gap-0.5">
                          <button
                            type="button"
                            onClick={() => void onRevealPath(targetPath)}
                            className="mp-icon-btn"
                            title={pick(
                              "Ordner im Windows Explorer öffnen",
                              "Open folder in Windows Explorer"
                            )}
                          >
                            <FolderOpen className="h-3.5 w-3.5" />
                          </button>
                          {item.status === "failed" && (
                            <button
                              type="button"
                              onClick={() => void onRetryHistoryEntry(item.id)}
                              className="mp-icon-btn"
                              title={pick(
                                "Fehlgeschlagenes Video neu starten",
                                "Restart failed video"
                              )}
                            >
                              <RotateCcw className="h-3.5 w-3.5" />
                            </button>
                          )}
                          {item.errorLog && (
                            <button
                              type="button"
                              onClick={() => setSelectedLog(item)}
                              className="mp-icon-btn"
                              title={
                                item.status === "skipped"
                                  ? pick(
                                      "Grund für das Überspringen anzeigen",
                                      "Show skip reason"
                                    )
                                  : pick(
                                      "Fehler-/Status-Log anzeigen",
                                      "Show error/status log"
                                    )
                              }
                            >
                              {item.status === "skipped" ? (
                                <Info className="h-3.5 w-3.5" />
                              ) : (
                                <FileWarning className="h-3.5 w-3.5" />
                              )}
                            </button>
                          )}
                        </div>
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        ) : (
          <table className="w-full min-w-[660px] border-collapse text-left text-xs">
            <thead>
              <tr
                className="border-b"
                style={{
                  backgroundColor: "var(--mp-surface-subtle)",
                  borderColor: "var(--mp-border)",
                  color: "var(--mp-text-muted)",
                }}
              >
                <th scope="col" className="px-3 py-2 font-medium">
                  {pick("Datei", "File")}
                </th>
                <th scope="col" className="px-3 py-2 font-medium">
                  {pick("Grund", "Reason")}
                </th>
                <th scope="col" className="px-3 py-2 text-right font-medium">
                  {pick("Geschätzte Ersparnis", "Predicted Savings")}
                </th>
                <th scope="col" className="px-3 py-2 font-medium">
                  {pick("Erfasst am", "Recorded At")}
                </th>
                <th scope="col" className="px-3 py-2 text-right font-medium">
                  {pick("Aktion", "Action")}
                </th>
              </tr>
            </thead>
            <tbody>
              {filteredSkip.length === 0 ? (
                <tr>
                  <td
                    colSpan={5}
                    className="px-4 py-8 text-center"
                    style={{ color: "var(--mp-text-muted)" }}
                  >
                    {pick("Die Merkliste ist leer.", "The skip list is empty.")}
                  </td>
                </tr>
              ) : (
                pagedSkip.map((entry) => (
                  <tr
                    key={entry.sourcePath}
                    className="border-b last:border-b-0"
                    style={{ borderColor: "var(--mp-border)" }}
                  >
                    <td className="max-w-[280px] px-3 py-2">
                      <div className="truncate font-medium" title={entry.sourcePath}>
                        {entry.fileName}
                      </div>
                      <div
                        className="truncate text-[11px]"
                        style={{ color: "var(--mp-text-muted)" }}
                        title={
                          formatStatusNote(
                            entry.details,
                            entry.predictedSavingsPct,
                            lang
                          ) ?? entry.sourcePath
                        }
                      >
                        {formatStatusNote(
                          entry.details,
                          entry.predictedSavingsPct,
                          lang
                        ) ?? entry.sourcePath}
                      </div>
                    </td>
                    <td className="px-3 py-2">
                      <span
                        className="inline-block rounded border px-1.5 py-0.5 text-[11px] font-medium"
                        style={{
                          backgroundColor: "var(--mp-status-warn-bg)",
                          borderColor: "var(--mp-border)",
                          color: "var(--mp-status-warn)",
                        }}
                      >
                        {formatSkipReason(entry.reason, lang)}
                      </span>
                    </td>
                    <td className="tabular-nums px-3 py-2 text-right whitespace-nowrap">
                      {formatPredictedSavings(entry.predictedSavingsPct, lang)}
                    </td>
                    <td className="tabular-nums px-3 py-2">
                      {formatTimestamp(entry.createdAt, lang)}
                    </td>
                    <td className="px-3 py-2 text-right">
                      <div className="flex items-center justify-end gap-1.5">
                        <button
                          type="button"
                          onClick={() => void onRevealPath(entry.sourcePath)}
                          className="mp-icon-btn"
                          title={pick(
                            "Ordner im Windows Explorer öffnen",
                            "Open folder in Windows Explorer"
                          )}
                        >
                          <FolderOpen className="h-3.5 w-3.5" />
                        </button>
                        <button
                          type="button"
                          onClick={() => void onRemoveSkipEntry(entry.sourcePath)}
                          className="mp-btn"
                          title={pick(
                            "Eintrag für einen neuen Durchlauf zurücksetzen",
                            "Remove from skip list for a retry"
                          )}
                        >
                          <RotateCcw className="h-3 w-3" />
                          {pick("Zurücksetzen", "Reset")}
                        </button>
                      </div>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        )}
      </div>

      <PaginationBar
        totalItems={activeTotalItems}
        page={safePage}
        pageSize={pageSize}
        onPageChange={setPage}
        onPageSizeChange={(next) => {
          setPageSize(next);
          setPage(1);
        }}
      />

      <LogModal
        open={selectedLog !== null}
        title={
          selectedLog
            ? selectedLog.status === "skipped"
              ? pick(
                  `Hinweis (Übersprungen): ${selectedLog.fileName}`,
                  `Note (Skipped): ${selectedLog.fileName}`
                )
              : `Log: ${selectedLog.fileName}`
            : "Log"
        }
        subtitle={selectedLog?.sourcePath}
        logText={
          formatStatusNote(
            selectedLog?.errorLog ?? null,
            selectedLog?.savingsPct ?? null,
            lang
          ) ?? ""
        }
        onClose={() => setSelectedLog(null)}
      />

      <ConfirmDialog
        open={confirmClearSkipOpen}
        title={pick("Gesamte Merkliste zurücksetzen?", "Reset entire skip list?")}
        description={pick(
          "Alle Einträge auf der Merkliste werden entfernt. Beim nächsten Ordner-Scan werden diese Dateien wieder neu geprüft.",
          "All skip list entries will be removed. On the next folder scan, these files will be evaluated again."
        )}
        confirmLabel={pick("Alle zurücksetzen", "Reset All")}
        destructive
        onConfirm={() => {
          setConfirmClearSkipOpen(false);
          void onClearSkipList();
        }}
        onCancel={() => setConfirmClearSkipOpen(false)}
      />

      <ConfirmDialog
        open={confirmClearHistoryOpen}
        title={pick("Gesamten Verlauf leeren?", "Clear entire history?")}
        description={pick(
          "Alle Einträge im Verlauf sowie die kumulierten Speicherersparnis-Zähler werden zurückgesetzt. Warteschlange und Merkliste bleiben unverändert.",
          "All history entries and cumulative space-saving counters will be cleared. Queue and skip list remain untouched."
        )}
        confirmLabel={pick("Verlauf leeren", "Clear History")}
        destructive
        onConfirm={() => {
          setConfirmClearHistoryOpen(false);
          void onClearHistory();
        }}
        onCancel={() => setConfirmClearHistoryOpen(false)}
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
  helpText,
}: {
  label: string;
  columnKey: HistorySortKey;
  activeKey: HistorySortKey;
  sortDir: SortDir;
  onSort: (key: HistorySortKey) => void;
  alignRight?: boolean;
  helpText?: string;
}) {
  const { pick } = useI18n();
  const active = activeKey === columnKey;
  return (
    <th
      scope="col"
      aria-sort={active ? sortDir : undefined}
      className={alignRight ? "text-right" : undefined}
    >
      <div className={`inline-flex w-full items-center gap-1 ${alignRight ? "justify-end" : ""}`}>
        <button
          type="button"
          aria-description={pick("Sortierbar", "Sortable")}
          onClick={() => onSort(columnKey)}
          className="mp-th-sort-btn"
        >
          <span>{label}</span>
          {active &&
            (sortDir === "ascending" ? (
              <ChevronUp className="h-3 w-3 shrink-0" aria-hidden="true" />
            ) : (
              <ChevronDown className="h-3 w-3 shrink-0" aria-hidden="true" />
            ))}
        </button>
        {helpText && <HelpTip label={label} text={helpText} />}
      </div>
    </th>
  );
}
