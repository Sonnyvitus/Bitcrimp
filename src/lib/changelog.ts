export type ChangelogSectionType = "added" | "fixed" | "changed";

export interface LocalizedText {
  de: string;
  en: string;
}

export interface ChangelogSection {
  type: ChangelogSectionType;
  items: LocalizedText[];
}

export interface ChangelogRelease {
  version: string;
  date: string;
  isPreview?: boolean;
  summary: LocalizedText;
  sections: ChangelogSection[];
}

export const APP_CHANGELOG: ChangelogRelease[] = [
  {
    version: "1.1.0-dev",
    date: "2026-12-10",
    isPreview: true,
    summary: {
      de: "Universelle Unterstützung für NVIDIA, Intel, AMD und CPU-Encoding (AV1, HEVC, H.264), Verlaufs-Neustart für fehlgeschlagene Videos sowie Container- & Audio-Fixes.",
      en: "Universal support for NVIDIA, Intel, AMD, and CPU encoding (AV1, HEVC, H.264), retry for failed history entries, plus container & audio fixes.",
    },
    sections: [
      {
        type: "added",
        items: [
          {
            de: "Optionaler Sprachfilter für Tonspuren & Untertitel (z. B. nur Deutsch/Englisch behalten oder Untertitel per „none“ entfernen) mit automatischem Stumm-Schutz.",
            en: "Optional language filter for audio tracks & subtitles (e.g. keep only German/English or drop subtitles via 'none') with automatic mute protection.",
          },
          {
            de: "Universelle GPU- & Codec-Auswahl: Ziel-Codec (AV1, HEVC, H.264), Zielformat (.mkv / .mp4 inkl. faststart & hvc1) und Backend (Automatisch, NVIDIA NVENC, Intel QSV, AMD AMF, CPU) inklusive Hardware-Erkennung in den Einstellungen – bei voller VMAF-/XPSNR-Zielsuche.",
            en: "Universal GPU, codec & container selection: target codec (AV1, HEVC, H.264), output format (.mkv / .mp4 with faststart & hvc1), and backend (Auto, NVIDIA NVENC, Intel QSV, AMD AMF, CPU) with live hardware detection in Settings – keeping full VMAF/XPSNR target search.",
          },
          {
            de: "Fehlgeschlagene Videos direkt im Verlauf neu starten (einzeln pro Zeile oder gesammelt über „Fehler neu starten“ im Header).",
            en: "Restart failed videos directly from History (individually per row or all at once via 'Retry Failed' in the header).",
          },
          {
            de: "In-App-Changelog-Ansicht über die Versionsanzeige in der Seitenleiste und unter „App-Info & GitHub-Updates“ (inkl. Release-Notes zu verfügbaren Updates).",
            en: "In-app changelog viewer accessible from the sidebar version badge and 'App Info & GitHub Updates' (including release notes for pending updates).",
          },
        ],
      },
      {
        type: "fixed",
        items: [
          {
            de: "Eingebettete Vorschaubilder (attached_pic) und Legacy-Container (.wmv, .asf, .avi, .flv, .mpg, .mpeg, .vob) werden vor ab-av1 verlustfrei nach MKV bereinigt.",
            en: "Embedded cover streams (attached_pic) and legacy containers (.wmv, .asf, .avi, .flv, .mpg, .mpeg, .vob) are losslessly remuxed to MKV before ab-av1.",
          },
          {
            de: "Alle libopus-Tonumwandlungen nutzen automatisch af=aresample=async=1 gegen rückwärts springende Audio-Timestamps (Non-monotonic DTS).",
            en: "All libopus audio encodes automatically apply af=aresample=async=1 to prevent Non-monotonic DTS errors.",
          },
        ],
      },
    ],
  },
  {
    version: "1.0.0",
    date: "2026-12-10",
    summary: {
      de: "Erstes öffentliches Windows-Release mit NSIS-Installer, signiertem GitHub-Auto-Updater, 5-Schritte-Dashboard, Smart Audio und Stichproben-Beschleunigung.",
      en: "First public Windows release with NSIS installer, signed GitHub auto-updater, 5-step dashboard, Smart Audio, and accelerated sample search.",
    },
    sections: [
      {
        type: "added",
        items: [
          {
            de: "Intelligente Stichproben-Beschleunigung („Ausgewogen“ / „Schnell“ / „Gründlich“) verkürzt besonders 4K-Analysen deutlich.",
            en: "Smart sample-search acceleration (Balanced / Fast / Thorough) significantly speeds up 4K analysis.",
          },
          {
            de: "5-Schritte-Live-Dashboard (Holen → Analyse → Kodieren → Prüfen → NAS) mit GPU-/VRAM-/CPU-/RAM-Telemetrie und RAM-Disk-/SSD-Staging.",
            en: "5-step live dashboard (Stage → Analyze → Encode → Verify → NAS) with GPU/VRAM/CPU/RAM telemetry and RAM-disk/SSD staging.",
          },
          {
            de: "Smart Audio (Opus/Passthrough), automatischer HDR10-/HLG-/BT.2020-Farbraum-Erhalt, Blitz-Ordnerscan, Tool-Downloader sowie DE/EN-Oberfläche.",
            en: "Smart Audio (Opus/passthrough), automatic HDR10/HLG/BT.2020 preservation, fast folder scan, tool downloader, and DE/EN UI.",
          },
        ],
      },
    ],
  },
];
