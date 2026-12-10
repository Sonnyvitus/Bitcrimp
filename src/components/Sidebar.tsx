import {
  Activity,
  History,
  ListOrdered,
  ScrollText,
  Settings,
  ShieldAlert,
  ShieldCheck,
  Workflow,
} from "lucide-react";
import { formatSchedulerState } from "../lib/format";
import { useI18n } from "../lib/i18n";
import type {
  AppLanguage,
  NavSection,
  SchedulerState,
} from "../types/bitcrimp";

interface SidebarProps {
  activeSection: NavSection;
  onSelect: (section: NavSection) => void;
  version: string;
  dryRun: boolean;
  queueOpenCount: number;
  schedulerState: SchedulerState;
  updateAvailable: boolean;
  language: AppLanguage;
  onChangeLanguage: (lang: AppLanguage) => void;
  onOpenChangelog: () => void;
}

export function Sidebar({
  activeSection,
  onSelect,
  version,
  dryRun,
  queueOpenCount,
  schedulerState,
  updateAvailable,
  language,
  onChangeLanguage,
  onOpenChangelog,
}: SidebarProps) {
  const { lang, pick } = useI18n();

  const navItems: {
    id: NavSection;
    label: string;
    icon: typeof Activity;
    badge?: string;
    dot?: boolean;
  }[] = [
    { id: "dashboard", label: pick("Dashboard", "Dashboard"), icon: Activity },
    {
      id: "queue",
      label: pick("Warteschlange", "Queue"),
      icon: ListOrdered,
      badge: queueOpenCount > 0 ? String(queueOpenCount) : undefined,
    },
    {
      id: "history",
      label: pick("Verlauf & Statistik", "History & Stats"),
      icon: History,
    },
    {
      id: "pipeline",
      label: pick("Ablauf & Logik", "Workflow & Logic"),
      icon: Workflow,
    },
    {
      id: "settings",
      label: pick("Einstellungen & Updates", "Settings & Updates"),
      icon: Settings,
      dot: updateAvailable,
    },
  ];

  return (
    <aside
      className="flex h-full w-56 shrink-0 flex-col justify-between border-r select-none"
      style={{
        backgroundColor: "var(--mp-surface)",
        borderColor: "var(--mp-border)",
      }}
    >
      <div>
        <div
          className="flex items-center justify-between border-b px-4 py-3"
          style={{ borderColor: "var(--mp-border)" }}
        >
          <div className="min-w-0">
            <div className="text-sm font-semibold tracking-tight">Bitcrimp</div>
            <div
              className="tabular-nums text-[11px]"
              style={{ color: "var(--mp-text-muted)" }}
            >
              v{version} · {formatSchedulerState(schedulerState, lang)}
            </div>
          </div>
          <button
            type="button"
            onClick={onOpenChangelog}
            className="mp-icon-btn shrink-0"
            title={pick(
              "Changelog / Was ist neu anzeigen",
              "Show changelog / What's new"
            )}
          >
            <ScrollText className="h-3.5 w-3.5" />
          </button>
        </div>

        <nav
          className="flex flex-col gap-0.5 p-2"
          aria-label={pick("Hauptnavigation", "Main navigation")}
        >
          {navItems.map((item) => {
            const Icon = item.icon;
            const active = activeSection === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => onSelect(item.id)}
                className="flex w-full items-center justify-between gap-2 rounded px-2.5 py-2 text-left text-[13px] font-medium transition-colors"
                style={{
                  backgroundColor: active ? "var(--mp-accent-soft)" : "transparent",
                  color: active ? "var(--mp-accent)" : "var(--mp-text)",
                }}
              >
                <span className="flex min-w-0 items-center gap-2.5">
                  <Icon className="h-4 w-4 shrink-0" strokeWidth={1.8} />
                  <span className="truncate">{item.label}</span>
                </span>
                {item.badge && (
                  <span
                    className="tabular-nums rounded px-1.5 py-0.5 text-[10px] font-semibold"
                    style={{
                      backgroundColor: "var(--mp-surface-subtle)",
                      color: "var(--mp-text-muted)",
                    }}
                  >
                    {item.badge}
                  </span>
                )}
                {item.dot && (
                  <span
                    title={pick("Update verfügbar", "Update available")}
                    className="h-2 w-2 shrink-0 rounded-full"
                    style={{ backgroundColor: "var(--mp-accent)" }}
                  />
                )}
              </button>
            );
          })}
        </nav>
      </div>

      <div
        className="flex flex-col gap-2 border-t p-3"
        style={{ borderColor: "var(--mp-border)" }}
      >
        <div className="flex items-center justify-between gap-2 text-[11px]">
          <span style={{ color: "var(--mp-text-muted)" }}>
            {pick("Sprache", "Language")}
          </span>
          <div
            className="inline-flex rounded border p-0.5"
            style={{
              backgroundColor: "var(--mp-surface-subtle)",
              borderColor: "var(--mp-border)",
            }}
            role="group"
            aria-label={pick("Sprache umschalten", "Switch language")}
          >
            {(["de", "en"] as const).map((code) => {
              const active = language === code;
              return (
                <button
                  key={code}
                  type="button"
                  onClick={() => onChangeLanguage(code)}
                  className="rounded px-2 py-0.5 text-[11px] font-semibold uppercase transition-colors"
                  style={{
                    backgroundColor: active
                      ? "var(--mp-accent-soft)"
                      : "transparent",
                    color: active ? "var(--mp-accent)" : "var(--mp-text-muted)",
                  }}
                >
                  {code}
                </button>
              );
            })}
          </div>
        </div>

        <div
          className="flex items-center gap-2 rounded border px-2.5 py-2 text-xs font-medium"
          style={{
            backgroundColor: dryRun
              ? "var(--mp-status-warn-bg)"
              : "var(--mp-status-ok-bg)",
            borderColor: "var(--mp-border)",
            color: dryRun ? "var(--mp-status-warn)" : "var(--mp-status-ok)",
          }}
        >
          {dryRun ? (
            <ShieldCheck className="h-4 w-4 shrink-0" strokeWidth={1.9} />
          ) : (
            <ShieldAlert className="h-4 w-4 shrink-0" strokeWidth={1.9} />
          )}
          <div className="leading-tight">
            <div>
              {dryRun
                ? pick("Testmodus aktiv", "Dry-Run active")
                : pick("Ersetzen aktiv", "Replace active")}
            </div>
            <div
              className="text-[11px] font-normal"
              style={{ color: "var(--mp-text-muted)" }}
            >
              {dryRun
                ? pick("Originale bleiben unberührt", "Originals stay untouched")
                : pick("Originale werden ersetzt", "Originals will be replaced")}
            </div>
          </div>
        </div>
      </div>
    </aside>
  );
}
