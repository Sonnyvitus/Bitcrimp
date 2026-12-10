import { ChevronLeft, ChevronRight, ChevronsLeft, ChevronsRight } from "lucide-react";
import { formatNumber } from "../lib/format";
import { useI18n } from "../lib/i18n";

interface PaginationBarProps {
  totalItems: number;
  page: number;
  pageSize: number;
  onPageChange: (nextPage: number) => void;
  onPageSizeChange: (nextSize: number) => void;
}

export function PaginationBar({
  totalItems,
  page,
  pageSize,
  onPageChange,
  onPageSizeChange,
}: PaginationBarProps) {
  const { lang, pick } = useI18n();
  if (totalItems === 0) return null;

  const totalPages = Math.max(1, Math.ceil(totalItems / pageSize));
  const safePage = Math.min(Math.max(1, page), totalPages);
  const startIdx = (safePage - 1) * pageSize + 1;
  const endIdx = Math.min(totalItems, safePage * pageSize);

  return (
    <div
      className="tabular-nums flex flex-wrap items-center justify-between gap-2 rounded border px-3 py-2 text-xs"
      style={{
        backgroundColor: "var(--mp-surface)",
        borderColor: "var(--mp-border)",
        color: "var(--mp-text-muted)",
      }}
    >
      <div>
        {pick("Zeige", "Showing")}{" "}
        <strong style={{ color: "var(--mp-text)" }}>
          {formatNumber(startIdx, lang)}–{formatNumber(endIdx, lang)}
        </strong>{" "}
        {pick("von", "of")}{" "}
        <strong style={{ color: "var(--mp-text)" }}>
          {formatNumber(totalItems, lang)}
        </strong>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <label className="flex items-center gap-1.5">
          <span>{pick("Pro Seite:", "Per page:")}</span>
          <select
            value={pageSize}
            onChange={(e) => onPageSizeChange(Number(e.target.value) || 100)}
            className="mp-input w-auto py-0.5 text-xs"
          >
            <option value={50}>50</option>
            <option value={100}>100</option>
            <option value={250}>250</option>
          </select>
        </label>

        <div className="flex items-center gap-1">
          <button
            type="button"
            disabled={safePage <= 1}
            onClick={() => onPageChange(1)}
            className="mp-icon-btn"
            aria-label={pick("Erste Seite", "First page")}
            title={pick("Erste Seite", "First page")}
          >
            <ChevronsLeft className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            disabled={safePage <= 1}
            onClick={() => onPageChange(safePage - 1)}
            className="mp-icon-btn"
            aria-label={pick("Vorherige Seite", "Previous page")}
            title={pick("Vorherige Seite", "Previous page")}
          >
            <ChevronLeft className="h-3.5 w-3.5" />
          </button>
          <span className="px-1.5 text-xs" style={{ color: "var(--mp-text)" }}>
            {pick("Seite", "Page")} {formatNumber(safePage, lang)} /{" "}
            {formatNumber(totalPages, lang)}
          </span>
          <button
            type="button"
            disabled={safePage >= totalPages}
            onClick={() => onPageChange(safePage + 1)}
            className="mp-icon-btn"
            aria-label={pick("Nächste Seite", "Next page")}
            title={pick("Nächste Seite", "Next page")}
          >
            <ChevronRight className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            disabled={safePage >= totalPages}
            onClick={() => onPageChange(totalPages)}
            className="mp-icon-btn"
            aria-label={pick("Letzte Seite", "Last page")}
            title={pick("Letzte Seite", "Last page")}
          >
            <ChevronsRight className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>
    </div>
  );
}
