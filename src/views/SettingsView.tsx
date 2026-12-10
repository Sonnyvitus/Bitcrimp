import { useEffect, useId, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import type { Update } from "@tauri-apps/plugin-updater";
import {
  AlertTriangle,
  CheckCircle2,
  ChevronRight,
  Download,
  FolderOpen,
  Info,
  RefreshCw,
  Save,
  ScrollText,
  SlidersHorizontal,
  Trash2,
  Workflow,
} from "lucide-react";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { HelpTip } from "../components/HelpTip";
import { formatMb } from "../lib/format";
import { useI18n } from "../lib/i18n";
import {
  checkTools,
  cleanupTempFiles,
  detectEncoders,
  downloadTool,
  isTauriRuntime,
} from "../lib/tauri";
import type {
  AppInfo,
  AppLanguage,
  AppSettings,
  AudioMode,
  EncoderBackend,
  EncoderCapabilities,
  EncoderProbeInfo,
  EncoderProfile,
  OutputFormat,
  QualityMetric,
  SearchSpeed,
  SmartAudioSurround,
  ThemePreference,
  ToolsStatus,
  VideoCodec,
} from "../types/bitcrimp";

interface SettingsViewProps {
  appInfo: AppInfo | null;
  settings: AppSettings;
  onSave: (updated: AppSettings) => Promise<void>;
  onOpenPipeline: () => void;
  onOpenChangelog: () => void;
  pendingUpdate: Update | null;
  updateStatusText: string | null;
  checkingUpdate: boolean;
  installingUpdate: boolean;
  updateProgressPct: number | null;
  onCheckUpdates: () => Promise<void>;
  onInstallUpdate: () => Promise<void>;
}

export function SettingsView({
  appInfo,
  settings,
  onSave,
  onOpenPipeline,
  onOpenChangelog,
  pendingUpdate,
  updateStatusText,
  checkingUpdate,
  installingUpdate,
  updateProgressPct,
  onCheckUpdates,
  onInstallUpdate,
}: SettingsViewProps) {
  const { lang, pick } = useI18n();
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [skipCodecsInput, setSkipCodecsInput] = useState(
    settings.skipCodecs.join(", ")
  );
  const [keepAudioLangsInput, setKeepAudioLangsInput] = useState(
    settings.keepAudioLanguages.join(", ")
  );
  const [keepSubtitleLangsInput, setKeepSubtitleLangsInput] = useState(
    settings.keepSubtitleLanguages.join(", ")
  );
  const [saving, setSaving] = useState(false);
  const [saveMessage, setSaveMessage] = useState<string | null>(null);
  const [confirmReplaceOpen, setConfirmReplaceOpen] = useState(false);

  const [toolsStatus, setToolsStatus] = useState<ToolsStatus | null>(null);
  const [checkingTools, setCheckingTools] = useState(false);
  const [encoderCaps, setEncoderCaps] = useState<EncoderCapabilities | null>(null);
  const [checkingEncoders, setCheckingEncoders] = useState(false);
  const [downloadingTool, setDownloadingTool] = useState<string | null>(null);
  const [toolMessage, setToolMessage] = useState<string | null>(null);
  const [cleanupMessage, setCleanupMessage] = useState<string | null>(null);

  useEffect(() => {
    setDraft(settings);
    setSkipCodecsInput(settings.skipCodecs.join(", "));
    setKeepAudioLangsInput(settings.keepAudioLanguages.join(", "));
    setKeepSubtitleLangsInput(settings.keepSubtitleLanguages.join(", "));
  }, [settings]);

  useEffect(() => {
    void refreshTools();
    void refreshEncoders(false);
  }, []);

  async function refreshTools() {
    setCheckingTools(true);
    try {
      const status = await checkTools();
      setToolsStatus(status);
    } finally {
      setCheckingTools(false);
    }
  }

  async function refreshEncoders(forceRefresh: boolean) {
    setCheckingEncoders(true);
    try {
      const caps = await detectEncoders(forceRefresh);
      setEncoderCaps(caps);
    } catch {
      setEncoderCaps(null);
    } finally {
      setCheckingEncoders(false);
    }
  }

  async function handleDownloadTool(name: "ab-av1" | "ffmpeg") {
    setDownloadingTool(name);
    setToolMessage(null);
    try {
      const res = await downloadTool(name);
      setToolMessage(
        pick(
          `${res.tool} geladen${res.version ? ` (${res.version})` : ""}.`,
          `${res.tool} downloaded${res.version ? ` (${res.version})` : ""}.`
        )
      );
      await refreshTools();
      await refreshEncoders(false);
    } catch (err) {
      setToolMessage(
        pick(
          `Download fehlgeschlagen: ${String(err)}`,
          `Download failed: ${String(err)}`
        )
      );
    } finally {
      setDownloadingTool(null);
    }
  }

  async function handleCleanupTemp() {
    try {
      const report = await cleanupTempFiles();
      setCleanupMessage(
        report.removedDirs > 0
          ? pick(
              `${report.removedDirs} verwaiste Temp-Ordner entfernt (${formatMb(report.freedBytes, lang)} freigegeben).`,
              `Removed ${report.removedDirs} orphaned temp folders (${formatMb(report.freedBytes, lang)} freed).`
            )
          : pick(
              "Keine verwaisten Temp-Ordner vorhanden.",
              "No orphaned temp folders found."
            )
      );
    } catch (err) {
      setCleanupMessage(
        pick(
          `Bereinigung fehlgeschlagen: ${String(err)}`,
          `Cleanup failed: ${String(err)}`
        )
      );
    }
  }

  async function pickFolder(
    field: "dryRunOutputDir" | "ramdiskPath" | "ssdFallbackPath"
  ) {
    if (!isTauriRuntime()) return;
    const selected = await open({
      directory: true,
      multiple: false,
      title: pick("Ordner auswählen", "Select Folder"),
    });
    if (typeof selected === "string" && selected.trim()) {
      setDraft((prev) => ({ ...prev, [field]: selected }));
    }
  }

  function requestEnableReplace() {
    setConfirmReplaceOpen(true);
  }

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    setSaving(true);
    setSaveMessage(null);
    try {
      const parsedCodecs = skipCodecsInput
        .split(",")
        .map((c) => c.trim().toLowerCase())
        .filter((c) => c.length > 0);
      const parsedAudioLangs = keepAudioLangsInput
        .split(",")
        .map((c) => c.trim().toLowerCase())
        .filter((c) => c.length > 0);
      const parsedSubtitleLangs = keepSubtitleLangsInput
        .split(",")
        .map((c) => c.trim().toLowerCase())
        .filter((c) => c.length > 0);

      const saved = {
        ...draft,
        skipCodecs: parsedCodecs.length > 0 ? parsedCodecs : ["av1", "hevc"],
        keepAudioLanguages: parsedAudioLangs,
        keepSubtitleLanguages: parsedSubtitleLangs,
      };
      await onSave(saved);
      setSaveMessage(
        saved.language === "en"
          ? "Settings saved to SQLite."
          : "Einstellungen in SQLite gespeichert."
      );
      await refreshTools();
      await refreshEncoders(false);
    } catch (err) {
      setSaveMessage(
        pick(
          `Fehler beim Speichern: ${String(err)}`,
          `Failed to save settings: ${String(err)}`
        )
      );
    } finally {
      setSaving(false);
    }
  }

  return (
    <form onSubmit={handleSubmit} className="flex flex-col gap-4">
      <header
        className="flex flex-wrap items-center justify-between gap-3 rounded border px-4 py-3"
        style={{
          backgroundColor: "var(--mp-surface)",
          borderColor: "var(--mp-border)",
        }}
      >
        <div>
          <h1 className="text-base font-semibold tracking-tight">
            {pick("Einstellungen & Updates", "Settings & Updates")}
          </h1>
          <p className="text-xs" style={{ color: "var(--mp-text-muted)" }}>
            {pick(
              "Basis-Einstellungen für den Alltag und ein separater Experten-Bereich für Feintuning",
              "Core everyday settings plus a separate advanced section for fine-tuning"
            )}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button type="button" onClick={onOpenPipeline} className="mp-btn">
            <Workflow className="h-3.5 w-3.5" />
            {pick("Wie funktioniert die Logik?", "How does the logic work?")}
          </button>
          <button type="submit" disabled={saving} className="mp-btn-primary">
            <Save className="h-3.5 w-3.5" />
            {saving
              ? pick("Speichere...", "Saving...")
              : pick("Speichern", "Save")}
          </button>
        </div>
      </header>

      {saveMessage && (
        <div
          className="rounded border px-3 py-2 text-xs"
          style={{
            backgroundColor: "var(--mp-surface)",
            borderColor: "var(--mp-border)",
            color: "var(--mp-accent)",
          }}
        >
          {saveMessage}
        </div>
      )}

      {/* Betriebsmodus & Datensicherheit */}
      <Section title={pick("Betriebsmodus & Datensicherheit", "Operation Mode & Data Safety")}>
        <div className="flex flex-col gap-2.5 text-xs">
          <div className="flex items-start gap-2">
            <label className="flex items-start gap-2.5">
              <input
                type="checkbox"
                checked={draft.dryRun}
                onChange={(e) => {
                  const checked = e.target.checked;
                  if (checked) {
                    setDraft({ ...draft, dryRun: true, replaceOriginals: false });
                  } else {
                    requestEnableReplace();
                  }
                }}
                className="mt-0.5"
              />
              <span>
                <strong>
                  {pick("Testmodus (Dry-Run) aktiv", "Dry-Run Mode active")}
                </strong>{" "}
                {pick(
                  "– Originale werden niemals gelöscht; neue Dateien landen als",
                  "– originals are never deleted; new files are saved as"
                )}{" "}
                <code>.{draft.videoCodec}.{draft.outputFormat}</code>{" "}
                {pick(
                  "neben dem Original oder im Test-Ausgabeordner.",
                  "next to the original or in the test output folder."
                )}
              </span>
            </label>
            <HelpTip
              label={pick("Testmodus (Dry-Run)", "Dry-Run Mode")}
              text={pick(
                `Schützt deine Originale: Im Testmodus wird die neue Datei nur zusätzlich als .${draft.videoCodec}.${draft.outputFormat} gespeichert, damit du Bildqualität und Größe risikofrei prüfen kannst.`,
                `Protects your originals: in Dry-Run mode the new file is saved alongside as .${draft.videoCodec}.${draft.outputFormat} so you can safely inspect picture quality and size.`
              )}
            />
          </div>

          <div className="flex items-start gap-2">
            <label className="flex items-start gap-2.5">
              <input
                type="checkbox"
                checked={!draft.dryRun && draft.replaceOriginals}
                onChange={(e) => {
                  if (e.target.checked) {
                    requestEnableReplace();
                  } else {
                    setDraft({ ...draft, dryRun: true, replaceOriginals: false });
                  }
                }}
                className="mt-0.5"
              />
              <span>
                <strong>
                  {pick(
                    "Originale nach Verifizierung sicher ersetzen",
                    "Safely replace originals after verification"
                  )}
                </strong>{" "}
                {pick(
                  "(Laufzeit- & Größenschutz + Temp-Kopie + exakter Byte-Vergleich vor dem Löschen)",
                  "(duration & size guard + temp copy + exact byte comparison before deletion)"
                )}
              </span>
            </label>
            <HelpTip
              label={pick("Originale sicher ersetzen", "Safely replace originals")}
              text={pick(
                "Löscht das Original erst ganz am Ende, nachdem Laufzeit (max. 3 % / 5 s Toleranz), Platzersparnis und ein exakter Byte-Vergleich der Zieldatei bestanden wurden.",
                "Only deletes the original at the very end after duration (max 3% / 5s tolerance), space savings, and an exact byte comparison of the target temp copy succeed."
              )}
            />
          </div>

          <Field
            label={pick(
              "Optionaler Zielordner im Testmodus (leer = neben Original)",
              "Optional Dry-Run output folder (empty = next to original)"
            )}
            tooltip={pick(
              `Bleibt das Feld leer, landet die Testdatei (.${draft.videoCodec}.${draft.outputFormat}) direkt im selben Ordner wie das Original. Mit Ordnerpfad werden alle Testdateien zentral dort abgelegt.`,
              `When left empty, the test file (.${draft.videoCodec}.${draft.outputFormat}) is placed in the same folder as the original. With a folder path set, all test outputs go there.`
            )}
          >
            <div className="flex gap-2">
              <input
                type="text"
                value={draft.dryRunOutputDir}
                onChange={(e) =>
                  setDraft({ ...draft, dryRunOutputDir: e.target.value })
                }
                placeholder={pick(
                  "z. B. D:\\Bitcrimp_Testausgabe",
                  "e.g. D:\\Bitcrimp_DryRun"
                )}
                className="mp-input flex-1"
              />
              <button
                type="button"
                onClick={() => void pickFolder("dryRunOutputDir")}
                className="mp-btn"
              >
                <FolderOpen className="h-3.5 w-3.5" />
                {pick("Wählen", "Browse")}
              </button>
            </div>
          </Field>
        </div>
      </Section>

      {/* Intelligente Automatik (Qualität, Smart Audio & HDR) */}
      <Section
        title={pick(
          "Intelligente Automatik (Empfohlen)",
          "Smart Automation (Recommended)"
        )}
      >
        <div
          className="mb-3 flex items-start gap-2 rounded border px-3 py-2 text-xs leading-relaxed"
          style={{
            backgroundColor: "var(--mp-surface-subtle)",
            borderColor: "var(--mp-border)",
          }}
        >
          <Info
            className="mt-0.5 h-4 w-4 shrink-0"
            style={{ color: "var(--mp-accent)" }}
            aria-hidden="true"
          />
          <span style={{ color: "var(--mp-text-muted)" }}>
            {pick(
              "Bitcrimp wählt pro Video automatisch den sparsamsten CQ-Wert für maximale Nähe zum Original, erkennt Halbbilder (Interlacing) und schützt deine Laufwerke sowie deinen GPU-Speicher.",
              "Bitcrimp automatically finds the most efficient CQ value per video to stay visually close to the original, detects interlacing, and protects your drives and GPU VRAM."
            )}
          </span>
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <Field
            label={pick("Ziel-Codec", "Target Codec")}
            tooltip={pick(
              "AV1 spart am meisten Speicherplatz (empfohlen). HEVC (H.265) wird auch von älteren Grafikkarten per Hardware unterstützt; H.264 bietet maximale Geräte-Kompatibilität.",
              "AV1 delivers the highest space savings (recommended). HEVC (H.265) is hardware-accelerated even on older GPUs; H.264 offers maximum device compatibility."
            )}
          >
            <select
              value={draft.videoCodec}
              onChange={(e) =>
                setDraft({ ...draft, videoCodec: e.target.value as VideoCodec })
              }
              className="mp-input"
            >
              <option value="av1">
                {pick(
                  "AV1 (Empfohlen – beste Ersparnis)",
                  "AV1 (Recommended – best savings)"
                )}
              </option>
              <option value="hevc">
                {pick(
                  "HEVC / H.265 (ideal für ältere GPUs)",
                  "HEVC / H.265 (great for older GPUs)"
                )}
              </option>
              <option value="h264">
                {pick(
                  "H.264 / AVC (maximale Kompatibilität)",
                  "H.264 / AVC (maximum compatibility)"
                )}
              </option>
            </select>
          </Field>

          <Field
            label={pick("Hardware / Encoder", "Hardware / Encoder")}
            tooltip={pick(
              "Automatisch (Empfohlen) wählt automatisch die schnellste funktionierende Hardware auf diesem PC (NVIDIA NVENC → Intel QSV → AMD AMF → CPU-Software).",
              "Auto (Recommended) automatically picks the fastest working encoder on this PC (NVIDIA NVENC → Intel QSV → AMD AMF → CPU software)."
            )}
          >
            <select
              value={draft.encoderBackend}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  encoderBackend: e.target.value as EncoderBackend,
                })
              }
              className="mp-input"
            >
              <option value="auto">
                {pick(
                  "Automatisch (Empfohlen – beste verfügbare Hardware)",
                  "Automatic (Recommended – best available hardware)"
                )}
              </option>
              <option value="nvenc">NVIDIA (NVENC)</option>
              <option value="qsv">Intel (Quick Sync / Arc)</option>
              <option value="amf">AMD (AMF / Radeon)</option>
              <option value="cpu">
                {pick(
                  "CPU (Software – libsvtav1 / x265 / x264)",
                  "CPU (Software – libsvtav1 / x265 / x264)"
                )}
              </option>
            </select>
          </Field>

          <Field
            label={pick("Zielformat (Container)", "Output Format (Container)")}
            tooltip={pick(
              "MKV (Matroska) unterstützt praktisch alle Tonspuren (inkl. DTS/TrueHD), Kapitel und Untertitel verlustfrei. MP4 bietet maximale Kompatibilität mit Apple, Browsern und Smart-TVs (inkl. faststart & hvc1; Bild-Untertitel wie PGS werden automatisch weggelassen).",
              "MKV (Matroska) supports almost all audio tracks (including DTS/TrueHD), chapters, and subtitles losslessly. MP4 offers maximum compatibility with Apple devices, browsers, and Smart TVs (adds faststart & hvc1; bitmap subtitles like PGS are automatically omitted)."
            )}
          >
            <select
              value={draft.outputFormat}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  outputFormat: e.target.value as OutputFormat,
                })
              }
              className="mp-input"
            >
              <option value="mkv">
                {pick(
                  "MKV (Matroska – Empfohlen für alle Spuren)",
                  "MKV (Matroska – Recommended for all tracks)"
                )}
              </option>
              <option value="mp4">
                {pick(
                  "MP4 (Maximale Geräte-Kompatibilität)",
                  "MP4 (Maximum device compatibility)"
                )}
              </option>
            </select>
          </Field>

          <Field
            label={pick("Tonspuren (Audio)", "Audio Tracks")}
            tooltip={pick(
              "Smart (Empfohlen) prüft jede Tonspur automatisch: Opus und kleines AAC (≤128k Stereo) bleiben 1:1 kopiert, Mono wird Opus 64k, Stereo wird Opus 112k, Surround 5.1/7.1 folgt der Surround-Regel.",
              "Smart (Recommended) inspects every audio stream: existing Opus or small AAC (≤128k stereo) is copied 1:1, mono becomes Opus 64k, stereo becomes Opus 112k, and 5.1/7.1 follows the surround rule."
            )}
          >
            <select
              value={draft.audioMode}
              onChange={(e) =>
                setDraft({ ...draft, audioMode: e.target.value as AudioMode })
              }
              className="mp-input"
            >
              <option value="auto">
                {pick(
                  "Automatisch (Smart – Empfohlen)",
                  "Automatic (Smart – Recommended)"
                )}
              </option>
              <option value="passthrough">
                {pick(
                  "Passthrough (Alle Tonspuren 1:1 behalten)",
                  "Passthrough (Keep all audio streams 1:1)"
                )}
              </option>
              <option value="opus96">Opus 96 kbps Stereo</option>
            </select>
          </Field>

          <Field
            label={pick(
              "Surround-Verhalten im Smart-Modus (5.1 / 7.1)",
              "Surround behavior in Smart Mode (5.1 / 7.1)"
            )}
            tooltip={pick(
              "Legt fest, was bei Mehrkanal-Ton (z. B. AC3 5.1, DTS, TrueHD) im Smart-Modus passiert: 1:1 behalten für AVR/Heimkino oder platzsparend in Opus 5.1 (256k) / 7.1 (320k) wandeln.",
              "Defines how multi-channel audio (e.g. AC3 5.1, DTS, TrueHD) is handled in Smart Mode: keep 1:1 for home theater receivers or compress to Opus 5.1 (256k) / 7.1 (320k)."
            )}
          >
            <select
              value={draft.smartAudioSurround}
              disabled={draft.audioMode !== "auto"}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  smartAudioSurround: e.target.value as SmartAudioSurround,
                })
              }
              className="mp-input disabled:opacity-50"
            >
              <option value="copy">
                {pick(
                  "Surround 1:1 behalten (Heimkino / AVR schützen)",
                  "Keep Surround 1:1 (Protect Home Theater / AVR)"
                )}
              </option>
              <option value="opus">
                {pick(
                  "Platzsparend als Opus (5.1: 256k · 7.1: 320k)",
                  "Compress as Opus (5.1: 256k · 7.1: 320k)"
                )}
              </option>
            </select>
          </Field>

          <Field
            label={pick(
              "Tonspuren-Sprachen behalten (leer = alle)",
              "Keep Audio Languages (empty = all)"
            )}
            tooltip={pick(
              "Filtert fremde Tonspuren vorab heraus (z. B. de, en). Kommagetrennt eingeben (de/ger/deutsch, en/eng, ja/jpn). Schutz: Passt keine Tonspur, bleiben sicherheitshalber alle erhalten.",
              "Filters out unwanted audio tracks before encoding (e.g. de, en). Enter comma-separated codes. Safety guard: if no audio track matches, all audio tracks are kept."
            )}
          >
            <input
              type="text"
              value={keepAudioLangsInput}
              onChange={(e) => setKeepAudioLangsInput(e.target.value)}
              placeholder={pick("Alle behalten (z. B. de, en)", "Keep all (e.g. de, en)")}
              className="mp-input"
            />
            <div className="mt-1 flex flex-wrap gap-1">
              {[
                { label: pick("Alle", "All"), val: "" },
                { label: pick("Deutsch", "German"), val: "de" },
                { label: pick("DE + EN", "DE + EN"), val: "de, en" },
                { label: pick("Englisch", "English"), val: "en" },
              ].map((preset) => (
                <button
                  key={preset.label}
                  type="button"
                  onClick={() => setKeepAudioLangsInput(preset.val)}
                  className="rounded border px-1.5 py-0.5 text-[11px] hover:opacity-80"
                  style={{
                    backgroundColor: "var(--mp-surface-subtle)",
                    borderColor: "var(--mp-border)",
                    color: "var(--mp-text-muted)",
                  }}
                >
                  {preset.label}
                </button>
              ))}
            </div>
          </Field>

          <Field
            label={pick(
              "Untertitel-Sprachen behalten (leer = alle)",
              "Keep Subtitle Languages (empty = all)"
            )}
            tooltip={pick(
              "Behält nur Untertitel in diesen Sprachen (z. B. de, en). Mit „none“ werden alle Untertitel entfernt; leer lässt alle Spuren unverändert.",
              "Keeps only subtitles in these languages (e.g. de, en). Enter 'none' to remove all subtitles, or leave empty to keep all tracks."
            )}
          >
            <input
              type="text"
              value={keepSubtitleLangsInput}
              onChange={(e) => setKeepSubtitleLangsInput(e.target.value)}
              placeholder={pick(
                "Alle behalten (z. B. de, en oder none)",
                "Keep all (e.g. de, en or none)"
              )}
              className="mp-input"
            />
            <div className="mt-1 flex flex-wrap gap-1">
              {[
                { label: pick("Alle", "All"), val: "" },
                { label: pick("Deutsch", "German"), val: "de" },
                { label: pick("DE + EN", "DE + EN"), val: "de, en" },
                { label: pick("Keine", "None"), val: "none" },
              ].map((preset) => (
                <button
                  key={preset.label}
                  type="button"
                  onClick={() => setKeepSubtitleLangsInput(preset.val)}
                  className="rounded border px-1.5 py-0.5 text-[11px] hover:opacity-80"
                  style={{
                    backgroundColor: "var(--mp-surface-subtle)",
                    borderColor: "var(--mp-border)",
                    color: "var(--mp-text-muted)",
                  }}
                >
                  {preset.label}
                </button>
              ))}
            </div>
          </Field>

          <Field
            className="sm:col-span-2"
            label={pick("Stichproben-Analyse", "Sample Analysis")}
            tooltip={pick(
              "Ausgewogen (Empfohlen) verkürzt besonders 4K-Analysen von ~10 Min. auf ~30–60 Sek. (4× 10s Stichproben, intelligentes VMAF-Subsampling und gezielter NVENC-CQ-Suchbereich 18–44) bei nahezu identischem CQ. Gründlich nutzt den klassischen ab-av1-Standard.",
              "Balanced (Recommended) speeds up 4K sample search from ~10 min to ~30–60 sec (4× 10s samples, smart VMAF frame subsampling, targeted NVENC CQ range 18–44) with nearly identical CQ. Thorough uses the full ab-av1 default."
            )}
          >
            <select
              value={draft.searchSpeed}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  searchSpeed: e.target.value as SearchSpeed,
                })
              }
              className="mp-input"
            >
              <option value="balanced">
                {pick(
                  "Ausgewogen (Empfohlen – ~10× schneller bei 4K)",
                  "Balanced (Recommended – ~10× faster on 4K)"
                )}
              </option>
              <option value="fast">
                {pick(
                  "Schnell (4K-Turbo, 3 kurze Stichproben)",
                  "Fast (4K Turbo, 3 short samples)"
                )}
              </option>
              <option value="thorough">
                {pick(
                  "Gründlich (ab-av1 Standard, sehr langsam bei 4K)",
                  "Thorough (ab-av1 default, slow on 4K)"
                )}
              </option>
            </select>
          </Field>
        </div>

        <div className="mt-3 flex items-start gap-2 text-xs">
          <label className="flex items-start gap-2">
            <input
              type="checkbox"
              checked={draft.preserveHdrMetadata}
              onChange={(e) =>
                setDraft({ ...draft, preserveHdrMetadata: e.target.checked })
              }
              className="mt-0.5"
            />
            <span>
              <strong>
                {pick(
                  "HDR-Farbraum automatisch erhalten (HDR10 / HLG / BT.2020)",
                  "Preserve HDR color space automatically (HDR10 / HLG / BT.2020)"
                )}
              </strong>{" "}
              <span style={{ color: "var(--mp-text-muted)" }}>
                {pick(
                  "– Erkennt HDR-Signale über ffprobe und übergibt exakte Farbraum-Flags bei 10-Bit-Codecs (AV1 / HEVC).",
                  "– detects HDR via ffprobe and passes exact color space metadata on 10-bit codecs (AV1 / HEVC)."
                )}
              </span>
            </span>
          </label>
          <HelpTip
            label={pick("HDR-Farbraum erhalten", "Preserve HDR color space")}
            text={pick(
              "Verhindert blasse Farben oder falsche Helligkeit bei HDR-Filmen: Erkennt smpte2084 (HDR10), arib-std-b67 (HLG) und bt2020 und schreibt color_primaries, color_trc und colorspace mit in den Stream.",
              "Prevents washed-out colors or broken brightness on HDR movies: detects smpte2084 (HDR10), arib-std-b67 (HLG), and bt2020 and writes color_primaries, color_trc, and colorspace."
            )}
          />
        </div>

        <EncoderDetectionBox
          codec={draft.videoCodec}
          backend={draft.encoderBackend}
          capabilities={encoderCaps}
          checking={checkingEncoders}
          onRefresh={() => void refreshEncoders(true)}
        />
      </Section>

      {/* Sprache & Erscheinungsbild */}
      <Section title={pick("Sprache & Erscheinungsbild", "Language & Appearance")}>
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <Field
            label={pick("Sprache der Oberfläche & Logs", "Interface & Log Language")}
            tooltip={pick(
              "Stellt die gesamte App (Menüs, Erklärungen, Tooltips und neue Verlaufs-Hinweise) auf Deutsch oder Englisch um.",
              "Switches the entire app (menus, explanations, tooltips, and new skip notes) between German and English."
            )}
          >
            <select
              value={draft.language}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  language: e.target.value as AppLanguage,
                })
              }
              className="mp-input"
            >
              <option value="de">Deutsch</option>
              <option value="en">English</option>
            </select>
          </Field>

          <Field
            label={pick("Farbschema", "Color Theme")}
            tooltip={pick(
              "Übernimmt automatisch dein Windows-Theme (Hell/Dunkel) oder legt eines fest.",
              "Automatically follows your Windows theme (Light/Dark) or forces one."
            )}
          >
            <select
              value={draft.theme}
              onChange={(e) =>
                setDraft({ ...draft, theme: e.target.value as ThemePreference })
              }
              className="mp-input"
            >
              <option value="system">
                {pick("Windows-Systemtheme", "Windows System Theme")}
              </option>
              <option value="light">{pick("Hell", "Light")}</option>
              <option value="dark">{pick("Dunkel", "Dark")}</option>
            </select>
          </Field>
        </div>
      </Section>

      {/* Pfade & Vorladen */}
      <Section title={pick("Speicherpfade (RAM-Disk & SSD-Fallback)", "Storage Paths (RAM Disk & SSD Fallback)")}>
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <Field
            label={pick("RAM-Disk-Pfad", "RAM Disk Path")}
            tooltip={pick(
              "Sehr schneller Zwischenspeicher im Arbeitsspeicher. Das Video wird zuerst vom Ziellaufwerk hierhin kopiert, damit der Encoder nie auf Festplatte oder NAS warten muss und deine SSD geschont wird.",
              "High-speed in-memory scratch folder. Files are staged here from the source drive first so the encoder never stalls on disk or network I/O and SSD wear stays low."
            )}
          >
            <div className="flex gap-2">
              <input
                type="text"
                value={draft.ramdiskPath}
                onChange={(e) =>
                  setDraft({ ...draft, ramdiskPath: e.target.value })
                }
                className="mp-input flex-1"
              />
              <button
                type="button"
                onClick={() => void pickFolder("ramdiskPath")}
                className="mp-btn"
              >
                <FolderOpen className="h-3.5 w-3.5" />
              </button>
            </div>
          </Field>

          <Field
            label={pick("SSD-Fallback-Pfad", "SSD Fallback Path")}
            tooltip={pick(
              "Ausweichordner auf der SSD: Passt eine sehr große Datei nicht mehr auf die RAM-Disk, weicht nur dieser eine Worker automatisch hierhin aus.",
              "Fallback folder on SSD: if a very large file exceeds free RAM disk space, only that worker falls back here automatically."
            )}
          >
            <div className="flex gap-2">
              <input
                type="text"
                value={draft.ssdFallbackPath}
                onChange={(e) =>
                  setDraft({ ...draft, ssdFallbackPath: e.target.value })
                }
                className="mp-input flex-1"
              />
              <button
                type="button"
                onClick={() => void pickFolder("ssdFallbackPath")}
                className="mp-btn"
              >
                <FolderOpen className="h-3.5 w-3.5" />
              </button>
            </div>
          </Field>
        </div>

        <div className="mt-3 flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => void handleCleanupTemp()}
            className="mp-btn"
          >
            <Trash2 className="h-3.5 w-3.5" />
            {pick("Verwaiste Temp-Ordner aufräumen", "Clean Up Orphaned Temp Folders")}
          </button>
          <HelpTip
            label={pick("Temp-Ordner aufräumen", "Clean up temp folders")}
            text={pick(
              "Löscht übrig gebliebene Arbeitsordner (mp_job_*) auf RAM-Disk und SSD, z. B. nach einem harten Programmabbruch.",
              "Removes leftover working folders (mp_job_*) on RAM disk and SSD, e.g. after a hard crash."
            )}
          />
          {cleanupMessage && (
            <span
              className="text-[11px]"
              style={{ color: "var(--mp-text-muted)" }}
            >
              {cleanupMessage}
            </span>
          )}
        </div>
      </Section>

      {/* Externe Medien-Tools (Tool-Manager) */}
      <Section title={pick("Externe Medien-Tools (ffmpeg, ffprobe & ab-av1)", "External Media Tools (ffmpeg, ffprobe & ab-av1)")}>
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={checkingTools}
              onClick={() => void refreshTools()}
              className="mp-btn"
            >
              <RefreshCw
                className={`h-3.5 w-3.5 ${checkingTools ? "animate-spin" : ""}`}
              />
              {pick("Versionen prüfen", "Check Versions")}
            </button>
            <button
              type="button"
              disabled={downloadingTool !== null}
              onClick={() => void handleDownloadTool("ab-av1")}
              className="mp-btn"
            >
              <Download className="h-3.5 w-3.5" />
              {downloadingTool === "ab-av1"
                ? pick("Lade ab-av1...", "Downloading ab-av1...")
                : pick("Neuestes ab-av1 laden", "Download latest ab-av1")}
            </button>
            <button
              type="button"
              disabled={downloadingTool !== null}
              onClick={() => void handleDownloadTool("ffmpeg")}
              className="mp-btn"
            >
              <Download className="h-3.5 w-3.5" />
              {downloadingTool === "ffmpeg"
                ? pick("Lade FFmpeg...", "Downloading FFmpeg...")
                : pick("Neuestes FFmpeg laden", "Download latest FFmpeg")}
            </button>
          </div>

          {toolMessage && (
            <span className="text-xs" style={{ color: "var(--mp-accent)" }}>
              {toolMessage}
            </span>
          )}
        </div>

        <div
          className="overflow-x-auto rounded border"
          style={{ borderColor: "var(--mp-border)" }}
        >
          <table className="w-full border-collapse text-left text-xs">
            <thead>
              <tr
                className="border-b"
                style={{
                  backgroundColor: "var(--mp-surface-subtle)",
                  borderColor: "var(--mp-border)",
                  color: "var(--mp-text-muted)",
                }}
              >
                <th className="px-3 py-1.5 font-medium">Tool</th>
                <th className="px-3 py-1.5 font-medium">Status</th>
                <th className="px-3 py-1.5 font-medium">Version</th>
                <th className="px-3 py-1.5 font-medium">
                  {pick("Aktiver Pfad", "Active Path")}
                </th>
              </tr>
            </thead>
            <tbody>
              {[toolsStatus?.abAv1, toolsStatus?.ffmpeg, toolsStatus?.ffprobe].map(
                (tool, idx) => {
                  const fallbackName = ["ab-av1", "ffmpeg", "ffprobe"][idx];
                  const ok = tool?.available ?? false;
                  return (
                    <tr
                      key={fallbackName}
                      className="border-b last:border-b-0"
                      style={{ borderColor: "var(--mp-border)" }}
                    >
                      <td className="px-3 py-1.5 font-medium">
                        {tool?.name ?? fallbackName}
                      </td>
                      <td className="px-3 py-1.5">
                        <span
                          className="inline-flex items-center gap-1 rounded border px-1.5 py-0.5 text-[11px] font-medium"
                          style={{
                            backgroundColor: ok
                              ? "var(--mp-status-ok-bg)"
                              : "var(--mp-status-warn-bg)",
                            borderColor: "var(--mp-border)",
                            color: ok
                              ? "var(--mp-status-ok)"
                              : "var(--mp-status-warn)",
                          }}
                        >
                          {ok ? (
                            <CheckCircle2 className="h-3 w-3" />
                          ) : (
                            <AlertTriangle className="h-3 w-3" />
                          )}
                          {ok
                            ? pick("Bereit", "Ready")
                            : pick("Fehlt", "Missing")}
                        </span>
                      </td>
                      <td
                        className="max-w-[260px] truncate px-3 py-1.5"
                        title={tool?.version ?? undefined}
                      >
                        {tool?.version ?? "—"}
                      </td>
                      <td
                        className="max-w-[260px] truncate px-3 py-1.5 font-mono text-[11px]"
                        style={{ color: "var(--mp-text-muted)" }}
                        title={tool?.path ?? undefined}
                      >
                        {tool?.path ?? pick("Nicht gefunden", "Not found")}
                      </td>
                    </tr>
                  );
                }
              )}
            </tbody>
          </table>
        </div>
      </Section>

      {/* Eigener Bereich für Fortgeschrittene (Standardmäßig zugeklappt) */}
      <details
        className="group rounded border"
        style={{
          backgroundColor: "var(--mp-surface)",
          borderColor: "var(--mp-border)",
        }}
      >
        <summary className="flex cursor-pointer list-none items-center justify-between gap-2 px-4 py-3 text-xs font-semibold select-none">
          <span className="flex items-center gap-2 tracking-wide uppercase">
            <ChevronRight className="h-3.5 w-3.5 transition-transform group-open:rotate-90" />
            <SlidersHorizontal className="h-3.5 w-3.5" style={{ color: "var(--mp-accent)" }} />
            {pick(
              "Für Fortgeschrittene (Qualitätsziele, Worker & Tool-Pfade)",
              "Advanced Settings (Quality Targets, Workers & Custom Paths)"
            )}
          </span>
          <span
            className="text-[11px] font-normal"
            style={{ color: "var(--mp-text-muted)" }}
          >
            {pick(
              "Standardwerte bereits optimal · Nur bei Bedarf anpassen",
              "Defaults already optimal · Adjust only if needed"
            )}
          </span>
        </summary>

        <div
          className="flex flex-col gap-4 border-t p-4"
          style={{ borderColor: "var(--mp-border)" }}
        >
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <Field
              label={pick("Qualitätsmetrik", "Quality Metric")}
              tooltip={pick(
                "VMAF bewertet Bildqualität so, wie das menschliche Auge sie sieht (empfohlen). XPSNR ist ein schnellerer mathematischer Schärfe-Vergleich.",
                "VMAF scores picture quality like human vision (recommended). XPSNR is a faster mathematical fidelity comparison."
              )}
            >
              <select
                value={draft.qualityMetric}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    qualityMetric: e.target.value as QualityMetric,
                  })
                }
                className="mp-input"
              >
                <option value="vmaf">VMAF (v1.0.16)</option>
                <option value="xpsnr">XPSNR</option>
              </select>
            </Field>

            <Field
              label={
                draft.qualityMetric === "vmaf"
                  ? pick("VMAF-Zielwert", "VMAF Target")
                  : pick("XPSNR-Zielwert", "XPSNR Target")
              }
              tooltip={
                draft.qualityMetric === "vmaf"
                  ? pick(
                      "Qualitätsziel von 0–100. Höher = schärfer, aber größere Dateien. 95,5–96,0 gilt als visuell praktisch nicht vom Original unterscheidbar.",
                      "Quality target 0–100. Higher = sharper, larger files. 95.5–96.0 is virtually indistinguishable from the original."
                    )
                  : pick(
                      "Mathematisches Qualitätsziel in dB (typisch 40–44). Höhere Werte liefern bessere Qualität bei größeren Dateien.",
                      "Mathematical target in dB (typically 40–44). Higher values preserve more detail at larger file sizes."
                    )
              }
            >
              <input
                type="number"
                step="0.1"
                value={
                  draft.qualityMetric === "vmaf"
                    ? draft.vmafTarget
                    : draft.xpsnrTarget
                }
                onChange={(e) => {
                  const val = Number(e.target.value);
                  if (draft.qualityMetric === "vmaf") {
                    setDraft({ ...draft, vmafTarget: val });
                  } else {
                    setDraft({ ...draft, xpsnrTarget: val });
                  }
                }}
                className="mp-input tabular-nums"
              />
            </Field>

            <Field
              label={pick("Mindestersparnis (%)", "Minimum Savings (%)")}
              tooltip={pick(
                "Schätzt die Voranalyse weniger als diese Ersparnis (Standard: 12 %), bricht Bitcrimp nach ~30 s sofort ab und merkt die Datei auf der Merkliste.",
                "If sample analysis predicts less savings than this threshold (default: 12%), Bitcrimp aborts after ~30s and adds the file to the skip list."
              )}
            >
              <input
                type="number"
                step="0.5"
                min={0}
                max={90}
                value={draft.minSavingsPercent}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    minSavingsPercent: Number(e.target.value) || 0,
                  })
                }
                className="mp-input tabular-nums"
              />
            </Field>

            <Field
              label={pick("Encoder-Profil", "Encoder Profile")}
              tooltip={pick(
                "Maximale Qualität (UHQ / Slow) holt die kleinsten Dateien bei höchster Detailtreue heraus (ideal für 24/7). Schnell / Ausgewogen (HQ / Medium) spart Encode-Zeit bei minimal größeren Dateien.",
                "Maximum Quality (UHQ / Slow) delivers the smallest files at highest detail retention (ideal 24/7). Fast / Balanced (HQ / Medium) saves time with slightly larger files."
              )}
            >
              <select
                value={draft.encoderProfile}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    encoderProfile: e.target.value as EncoderProfile,
                  })
                }
                className="mp-input"
              >
                <option value="uhq">
                  {pick(
                    "24/7 Maximale Qualität (UHQ / Slow)",
                    "24/7 Maximum Quality (UHQ / Slow)"
                  )}
                </option>
                <option value="hq">
                  {pick(
                    "Schnell / Ausgewogen (HQ / Medium)",
                    "Fast / Balanced (HQ / Medium)"
                  )}
                </option>
              </select>
            </Field>

            <Field
              label={pick(
                "AQ-Stärke (nur NVIDIA NVENC)",
                "AQ Strength (NVIDIA NVENC only)"
              )}
              tooltip={pick(
                "Adaptive Quantization für NVIDIA NVENC (1–15, Standard: 8). Höhere Werte schützen feine Strukturen wie Hauttöne und dunkle Szenen vor Blockbildung.",
                "Adaptive Quantization for NVIDIA NVENC (1–15, default: 8). Higher values protect subtle textures like skin tones and dark gradients from blocking."
              )}
            >
              <input
                type="number"
                min={1}
                max={15}
                disabled={
                  draft.encoderBackend !== "auto" &&
                  draft.encoderBackend !== "nvenc"
                }
                value={draft.aqStrength}
                onChange={(e) =>
                  setDraft({ ...draft, aqStrength: Number(e.target.value) || 8 })
                }
                className="mp-input tabular-nums disabled:opacity-50"
              />
            </Field>

            <Field
              label={pick("RAM-Disk Sicherheitsreserve (MB)", "RAM Disk Safety Reserve (MB)")}
              tooltip={pick(
                "Puffer, der auf der RAM-Disk immer frei bleiben muss (Standard: 1024 MB). So läuft die RAM-Disk beim parallelen Vorladen nie voll.",
                "Free buffer always kept on the RAM disk (default: 1024 MB) so parallel staging never fills it completely."
              )}
            >
              <input
                type="number"
                min={256}
                max={65536}
                value={draft.ramdiskReserveMb}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    ramdiskReserveMb: Number(e.target.value) || 1024,
                  })
                }
                className="mp-input tabular-nums"
              />
            </Field>

            <Field
              label={pick("Max. Worker bei 4K (VRAM-Schutz)", "Max 4K Workers (VRAM Guard)")}
              tooltip={pick(
                "Begrenzt gleichzeitige 4K-Encodes (Standard: 2), damit 16 GB VRAM im UHQ-Modus auch bei komplexen Filmen nie vollaufen.",
                "Caps concurrent 4K encodes (default: 2) so 16 GB VRAM in UHQ mode never runs out of memory."
              )}
            >
              <input
                type="number"
                min={1}
                max={8}
                value={draft.maxWorkers4k}
                onChange={(e) =>
                  setDraft({ ...draft, maxWorkers4k: Number(e.target.value) || 2 })
                }
                className="mp-input tabular-nums"
              />
            </Field>

            <Field
              label={pick("Max. Worker bei 1080p / kleiner", "Max Workers for ≤ 1080p")}
              tooltip={pick(
                "Für 1080p/720p/SD startet der Scheduler bis zu so viele Worker parallel (Standard: 3–4), solange NVML genug freien VRAM meldet.",
                "For 1080p/720p/SD the scheduler launches up to this many parallel workers (default: 3–4) while NVML reports enough free VRAM."
              )}
            >
              <input
                type="number"
                min={1}
                max={12}
                value={draft.maxWorkersHd}
                onChange={(e) =>
                  setDraft({ ...draft, maxWorkersHd: Number(e.target.value) || 4 })
                }
                className="mp-input tabular-nums"
              />
            </Field>

            <Field
              label={pick("Übersprungene Codecs (kommagetrennt)", "Skipped Codecs (comma-separated)")}
              tooltip={pick(
                "Dateien, die bereits einen dieser Codecs nutzen (z. B. av1, hevc), werden schon beim Ordner-Scan direkt übersprungen.",
                "Files already using one of these codecs (e.g. av1, hevc) are skipped directly during folder scanning."
              )}
            >
              <input
                type="text"
                value={skipCodecsInput}
                onChange={(e) => setSkipCodecsInput(e.target.value)}
                placeholder="av1, hevc"
                className="mp-input"
              />
            </Field>
          </div>

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <Field
              label={pick("ab-av1.exe Pfad (leer = Auto)", "ab-av1.exe Path (empty = Auto)")}
              tooltip={pick(
                "Leer lassen nutzt automatisch die oben geladene Version oder den Windows-PATH. Nur ausfüllen, wenn du eine eigene ab-av1.exe testen willst.",
                "Leave empty to automatically use the managed download or Windows PATH. Only set if testing a custom ab-av1.exe."
              )}
            >
              <input
                type="text"
                value={draft.abAv1Path}
                onChange={(e) => setDraft({ ...draft, abAv1Path: e.target.value })}
                placeholder={pick("Automatische Erkennung", "Auto-detect")}
                className="mp-input"
              />
            </Field>
            <Field
              label={pick("ffmpeg.exe Pfad (leer = Auto)", "ffmpeg.exe Path (empty = Auto)")}
              tooltip={pick(
                "Leer lassen nutzt automatisch die geladene FFmpeg-Version oder den Windows-PATH.",
                "Leave empty to use the downloaded FFmpeg version or Windows PATH automatically."
              )}
            >
              <input
                type="text"
                value={draft.ffmpegPath}
                onChange={(e) => setDraft({ ...draft, ffmpegPath: e.target.value })}
                placeholder={pick("Automatische Erkennung", "Auto-detect")}
                className="mp-input"
              />
            </Field>
            <Field
              label={pick("ffprobe.exe Pfad (leer = Auto)", "ffprobe.exe Path (empty = Auto)")}
              tooltip={pick(
                "Leer lassen nutzt automatisch das passende ffprobe zur FFmpeg-Installation.",
                "Leave empty to use the matching ffprobe next to FFmpeg automatically."
              )}
            >
              <input
                type="text"
                value={draft.ffprobePath}
                onChange={(e) => setDraft({ ...draft, ffprobePath: e.target.value })}
                placeholder={pick("Automatische Erkennung", "Auto-detect")}
                className="mp-input"
              />
            </Field>
          </div>
        </div>
      </details>

      {/* GitHub-Updates & Datenbankpfad */}
      <Section title={pick("App-Info & GitHub-Updates", "App Info & GitHub Updates")}>
        <div className="flex flex-wrap items-center justify-between gap-3 text-xs">
          <div className="flex flex-col gap-1">
            <div className="tabular-nums">
              {pick("Installierte Version:", "Installed version:")}{" "}
              <strong>v{appInfo?.version ?? "0.1.0"}</strong>
            </div>
            <div style={{ color: "var(--mp-text-muted)" }}>
              {pick("Datenbank:", "Database:")}{" "}
              <code className="text-[11px]">{appInfo?.dbPath ?? "—"}</code>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-3">
            <div className="flex items-center gap-1.5">
              <label className="flex items-center gap-1.5">
                <input
                  type="checkbox"
                  checked={draft.autoCheckUpdates}
                  onChange={(e) =>
                    setDraft({ ...draft, autoCheckUpdates: e.target.checked })
                  }
                />
                {pick("Beim Start prüfen", "Check on startup")}
              </label>
              <HelpTip
                label={pick("Automatische Update-Prüfung", "Automatic update check")}
                text={pick(
                  "Prüft beim App-Start im Hintergrund auf neue signierte Releases auf GitHub.",
                  "Checks GitHub for new signed releases in the background on app startup."
                )}
              />
            </div>

            <button
              type="button"
              onClick={onOpenChangelog}
              className="mp-btn"
            >
              <ScrollText className="h-3.5 w-3.5" />
              Changelog
            </button>

            <button
              type="button"
              onClick={() => void onCheckUpdates()}
              disabled={checkingUpdate || installingUpdate}
              className="mp-btn"
            >
              <RefreshCw
                className={`h-3.5 w-3.5 ${checkingUpdate ? "animate-spin" : ""}`}
              />
              {pick("Nach Updates suchen", "Check for Updates")}
            </button>
          </div>
        </div>

        {updateStatusText && (
          <p className="mt-2 text-xs" style={{ color: "var(--mp-text-muted)" }}>
            {updateStatusText}
          </p>
        )}

        {pendingUpdate && (
          <div
            className="mt-3 rounded border p-3 text-xs"
            style={{
              backgroundColor: "var(--mp-surface-subtle)",
              borderColor: "var(--mp-border)",
            }}
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="font-semibold">
                {pick("Update verfügbar:", "Update available:")} v{pendingUpdate.version}
                {pendingUpdate.date ? ` (${pendingUpdate.date})` : ""}
              </div>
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
                  : pick("Jetzt aktualisieren & neu starten", "Update & Restart Now")}
              </button>
            </div>
            {pendingUpdate.body && (
              <pre
                className="mt-2 max-h-40 overflow-auto whitespace-pre-wrap text-[11px]"
                style={{ color: "var(--mp-text-muted)" }}
              >
                {pendingUpdate.body}
              </pre>
            )}
          </div>
        )}
      </Section>

      <ConfirmDialog
        open={confirmReplaceOpen}
        title={pick("Ersetzen-Modus wirklich aktivieren?", "Enable Replace Mode?")}
        description={pick(
          `Im Ersetzen-Modus werden Originaldateien nach erfolgreichem Encoding, Laufzeit- und Größenschutzprüfung sowie exaktem Byte-Vergleich am Zielort durch die neue ${draft.outputFormat.toUpperCase()}-Datei ersetzt und anschließend gelöscht.`,
          `In Replace Mode, original files are replaced with the new ${draft.outputFormat.toUpperCase()} file and deleted once encoding, duration/size guards, and exact byte-level verification at the destination succeed.`
        )}
        confirmLabel={pick("Ersetzen-Modus aktivieren", "Enable Replace Mode")}
        destructive
        onConfirm={() => {
          setConfirmReplaceOpen(false);
          setDraft((prev) => ({
            ...prev,
            dryRun: false,
            replaceOriginals: true,
          }));
        }}
        onCancel={() => setConfirmReplaceOpen(false)}
      />
    </form>
  );
}

function Section({
  title,
  children,
}: {
  title: string;
  children: React.ReactNode;
}) {
  return (
    <section
      className="rounded border p-4"
      style={{
        backgroundColor: "var(--mp-surface)",
        borderColor: "var(--mp-border)",
      }}
    >
      <h2
        className="mb-3 text-xs font-semibold tracking-wide uppercase"
        style={{ color: "var(--mp-text-muted)" }}
      >
        {title}
      </h2>
      {children}
    </section>
  );
}

function Field({
  label,
  tooltip,
  className = "",
  children,
}: {
  label: string;
  tooltip?: string;
  className?: string;
  children: React.ReactNode;
}) {
  const headingId = useId();
  return (
    <div
      role="group"
      aria-labelledby={headingId}
      className={`flex flex-col gap-1 text-xs ${className}`.trim()}
    >
      <div className="flex items-center gap-1.5">
        <span id={headingId} style={{ color: "var(--mp-text-muted)" }}>
          {label}
        </span>
        {tooltip && <HelpTip label={label} text={tooltip} />}
      </div>
      {children}
    </div>
  );
}

const BACKEND_PRIORITY: Exclude<EncoderBackend, "auto">[] = [
  "nvenc",
  "qsv",
  "amf",
  "cpu",
];

function fallbackEncoderName(
  codec: VideoCodec,
  backend: Exclude<EncoderBackend, "auto">
): string {
  if (backend === "cpu") {
    if (codec === "av1") return "libsvtav1";
    if (codec === "hevc") return "libx265";
    return "libx264";
  }
  return `${codec}_${backend}`;
}

function resolvePreviewEncoder(
  codec: VideoCodec,
  backend: EncoderBackend,
  encoders: EncoderProbeInfo[]
): { encoder: string; backend: Exclude<EncoderBackend, "auto">; available: boolean } {
  if (backend === "auto") {
    for (const candidate of BACKEND_PRIORITY) {
      const match = encoders.find(
        (e) => e.codec === codec && e.backend === candidate && e.available
      );
      if (match) {
        return {
          encoder: match.encoder,
          backend: candidate,
          available: true,
        };
      }
    }
    return {
      encoder: fallbackEncoderName(codec, "cpu"),
      backend: "cpu",
      available: false,
    };
  }

  const exact = encoders.find((e) => e.codec === codec && e.backend === backend);
  return {
    encoder: exact?.encoder ?? fallbackEncoderName(codec, backend),
    backend,
    available: exact?.available ?? false,
  };
}

function EncoderDetectionBox({
  codec,
  backend,
  capabilities,
  checking,
  onRefresh,
}: {
  codec: VideoCodec;
  backend: EncoderBackend;
  capabilities: EncoderCapabilities | null;
  checking: boolean;
  onRefresh: () => void;
}) {
  const { pick } = useI18n();
  const encoders = capabilities?.encoders ?? [];
  const hasProbes = encoders.length > 0;
  const preview = resolvePreviewEncoder(codec, backend, encoders);
  const availableEncoders = encoders.filter((e) => e.available);

  return (
    <div
      className="mt-3 rounded border px-3 py-2.5 text-xs"
      style={{
        backgroundColor: "var(--mp-surface-subtle)",
        borderColor: "var(--mp-border)",
      }}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <span style={{ color: "var(--mp-text-muted)" }}>
            {pick("Aktiver Encoder:", "Active Encoder:")}
          </span>
          <code
            className="rounded border px-1.5 py-0.5 font-mono text-[11px] font-semibold"
            style={{
              backgroundColor: "var(--mp-surface)",
              borderColor: "var(--mp-border)",
            }}
          >
            {preview.encoder}
          </code>
          {hasProbes && (
            <span
              className="inline-flex items-center gap-1 rounded border px-1.5 py-0.5 text-[11px] font-medium"
              style={{
                backgroundColor: preview.available
                  ? "var(--mp-status-ok-bg)"
                  : "var(--mp-status-warn-bg)",
                borderColor: "var(--mp-border)",
                color: preview.available
                  ? "var(--mp-status-ok)"
                  : "var(--mp-status-warn)",
              }}
            >
              {preview.available ? (
                <CheckCircle2 className="h-3 w-3" />
              ) : (
                <AlertTriangle className="h-3 w-3" />
              )}
              {preview.available
                ? pick("Bereit", "Ready")
                : pick("Nicht unterstützt", "Not supported")}
            </span>
          )}
        </div>

        <button
          type="button"
          disabled={checking}
          onClick={onRefresh}
          className="mp-btn"
        >
          <RefreshCw
            className={`h-3 w-3 ${checking ? "animate-spin" : ""}`}
          />
          {checking
            ? pick("Prüfe Hardware...", "Checking hardware...")
            : pick("Hardware neu prüfen", "Re-check Hardware")}
        </button>
      </div>

      {hasProbes && !preview.available && (
        <p
          className="mt-2 text-[11px]"
          style={{ color: "var(--mp-status-warn)" }}
        >
          {pick(
            "Diese Kombination wird auf diesem PC aktuell nicht unterstützt. Wähle unter „Hardware / Encoder“ am besten „Automatisch“ oder einen anderen Ziel-Codec (z. B. HEVC / H.264).",
            "This combination is not supported on this PC. Switch 'Hardware / Encoder' to 'Automatic' or select another target codec (e.g. HEVC / H.264)."
          )}
        </p>
      )}

      {availableEncoders.length > 0 && (
        <div className="mt-2 flex flex-wrap items-center gap-1.5">
          <span
            className="text-[11px]"
            style={{ color: "var(--mp-text-muted)" }}
          >
            {pick("Erkannt:", "Detected:")}
          </span>
          {availableEncoders.map((item) => (
            <span
              key={item.encoder}
              className="rounded border px-1.5 py-0.5 font-mono text-[11px]"
              style={{
                backgroundColor:
                  item.encoder === preview.encoder
                    ? "var(--mp-accent-soft)"
                    : "var(--mp-surface)",
                borderColor: "var(--mp-border)",
                color:
                  item.encoder === preview.encoder
                    ? "var(--mp-accent)"
                    : "var(--mp-text-muted)",
              }}
            >
              {item.encoder}
            </span>
          ))}
        </div>
      )}
    </div>
  );
}
