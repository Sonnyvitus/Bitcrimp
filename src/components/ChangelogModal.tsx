import { useEffect, useId, useRef } from "react";
import type { Update } from "@tauri-apps/plugin-updater";
import { ScrollText, Sparkles } from "lucide-react";
import {
  APP_CHANGELOG,
  type ChangelogSectionType,
} from "../lib/changelog";
import { useI18n } from "../lib/i18n";

interface ChangelogModalProps {
  open: boolean;
  currentVersion: string;
  pendingUpdate: Update | null;
  onClose: () => void;
}

function sectionBadgeStyle(type: ChangelogSectionType): {
  bg: string;
  fg: string;
} {
  switch (type) {
    case "added":
      return { bg: "var(--mp-status-ok-bg)", fg: "var(--mp-status-ok)" };
    case "fixed":
      return { bg: "var(--mp-accent-soft)", fg: "var(--mp-accent)" };
    case "changed":
      return { bg: "var(--mp-status-warn-bg)", fg: "var(--mp-status-warn)" };
  }
}

export function ChangelogModal({
  open,
  currentVersion,
  pendingUpdate,
  onClose,
}: ChangelogModalProps) {
  const { lang, pick } = useI18n();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;

    if (open && !dialog.open) {
      dialog.returnValue = "";
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  function handleClose() {
    const dialog = dialogRef.current;
    if (dialog) {
      dialog.returnValue = "";
    }
    onClose();
  }

  function sectionLabel(type: ChangelogSectionType): string {
    switch (type) {
      case "added":
        return pick("Hinzugefügt", "Added");
      case "fixed":
        return pick("Behoben", "Fixed");
      case "changed":
        return pick("Geändert", "Changed");
    }
  }

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby={titleId}
      onClose={handleClose}
      className="w-[92vw] max-w-2xl"
    >
      <div className="p-4">
        <div className="flex items-start justify-between gap-3">
          <div className="flex items-center gap-2">
            <ScrollText
              className="h-4 w-4 shrink-0"
              style={{ color: "var(--mp-accent)" }}
            />
            <div>
              <h1 id={titleId} className="text-sm font-semibold">
                {pick("Was ist neu – Changelog", "What's New – Changelog")}
              </h1>
              <p
                className="tabular-nums text-[11px]"
                style={{ color: "var(--mp-text-muted)" }}
              >
                {pick("Installierte Version:", "Installed version:")} v
                {currentVersion}
              </p>
            </div>
          </div>
        </div>

        <div className="mt-3 flex max-h-[65vh] flex-col gap-3 overflow-y-auto pr-1">
          {pendingUpdate && (
            <div
              className="rounded border p-3 text-xs"
              style={{
                backgroundColor: "var(--mp-accent-soft)",
                borderColor: "var(--mp-border)",
              }}
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span
                  className="inline-flex items-center gap-1.5 font-semibold"
                  style={{ color: "var(--mp-accent)" }}
                >
                  <Sparkles className="h-3.5 w-3.5" />
                  {pick("Verfügbares GitHub-Update:", "Available GitHub Update:")}{" "}
                  v{pendingUpdate.version}
                </span>
                {pendingUpdate.date && (
                  <span
                    className="tabular-nums text-[11px]"
                    style={{ color: "var(--mp-text-muted)" }}
                  >
                    {pendingUpdate.date}
                  </span>
                )}
              </div>
              {pendingUpdate.body ? (
                <pre
                  className="mt-2 max-h-40 overflow-auto whitespace-pre-wrap font-sans text-[11px] leading-relaxed"
                  style={{ color: "var(--mp-text)" }}
                >
                  {pendingUpdate.body}
                </pre>
              ) : (
                <p
                  className="mt-1.5 text-[11px]"
                  style={{ color: "var(--mp-text-muted)" }}
                >
                  {pick(
                    "Für dieses Update liegen keine separaten Release-Notes auf GitHub vor.",
                    "No separate release notes were provided on GitHub for this update."
                  )}
                </p>
              )}
            </div>
          )}

          {APP_CHANGELOG.map((release) => (
            <section
              key={release.version}
              className="rounded border p-3 text-xs"
              style={{
                backgroundColor: "var(--mp-surface-subtle)",
                borderColor: "var(--mp-border)",
              }}
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="tabular-nums rounded border px-1.5 py-0.5 font-mono text-[11px] font-semibold"
                    style={{
                      backgroundColor: "var(--mp-surface)",
                      borderColor: "var(--mp-border)",
                    }}
                  >
                    v{release.version}
                  </span>
                  {release.isPreview && (
                    <span
                      className="rounded border px-1.5 py-0.5 text-[10px] font-semibold"
                      style={{
                        backgroundColor: "var(--mp-status-warn-bg)",
                        borderColor: "var(--mp-border)",
                        color: "var(--mp-status-warn)",
                      }}
                    >
                      {pick("Aktueller Stand", "Latest Changes")}
                    </span>
                  )}
                </div>
                <span
                  className="tabular-nums text-[11px]"
                  style={{ color: "var(--mp-text-muted)" }}
                >
                  {release.date}
                </span>
              </div>

              <p
                className="mt-2 text-xs leading-relaxed"
                style={{ color: "var(--mp-text)" }}
              >
                {release.summary[lang]}
              </p>

              <div className="mt-2.5 flex flex-col gap-2">
                {release.sections.map((section) => {
                  const badge = sectionBadgeStyle(section.type);
                  return (
                    <div key={section.type}>
                      <span
                        className="inline-block rounded border px-1.5 py-0.5 text-[10px] font-semibold uppercase"
                        style={{
                          backgroundColor: badge.bg,
                          borderColor: "var(--mp-border)",
                          color: badge.fg,
                        }}
                      >
                        {sectionLabel(section.type)}
                      </span>
                      <ul
                        className="mt-1 list-disc space-y-1 pl-4 text-[11px] leading-relaxed"
                        style={{ color: "var(--mp-text-muted)" }}
                      >
                        {section.items.map((item, idx) => (
                          <li key={idx}>{item[lang]}</li>
                        ))}
                      </ul>
                    </div>
                  );
                })}
              </div>
            </section>
          ))}
        </div>

        <form method="dialog" className="mt-3 flex justify-end">
          <button type="submit" value="close" autoFocus className="mp-btn">
            {pick("Schließen", "Close")}
          </button>
        </form>
      </div>
    </dialog>
  );
}
