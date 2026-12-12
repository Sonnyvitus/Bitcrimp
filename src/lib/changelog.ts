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
    version: "1.1.4",
    date: "2026-12-12",
    summary: {
      de: "Automatische Pause bei getrenntem Netzlaufwerk, Größenschutz nach dem Encode als „Übersprungen“, echte Prozessbaum-Abbrüche für FFmpeg-Worker und sofort sichtbare Kurzbegründungen im Verlauf.",
      en: "Automatic pause on disconnected storage, post-encode size guard counted as Skipped, full process-tree abort for FFmpeg workers, and at-a-glance short reasons in History.",
    },
    sections: [
      {
        type: "added",
        items: [
          {
            de: "Netzlaufwerk- & Laufwerks-Ausfallschutz: Ist ein Speicherort (z. B. Z:\\ oder \\\\NAS\\Share) nicht erreichbar, pausiert Bitcrimp den Scheduler automatisch mit Hinweisbanner und „Fortsetzen“-Button im Dashboard, statt Massen-Fehler zu erzeugen.",
            en: "Storage disconnect guard: When a drive or network share (e.g. Z:\\ or \\\\NAS\\Share) becomes unreachable, Bitcrimp automatically pauses the scheduler with a dashboard banner and Resume button instead of failing the queue.",
          },
        ],
      },
      {
        type: "fixed",
        items: [
          {
            de: "Klick auf „Abbrechen“ beendet laufende Jobs unter Windows jetzt inklusive des gesamten Prozessbaums (taskkill /F /T /PID), sodass keine verwaisten ffmpeg.exe-Worker mehr weiterlaufen; auch die Interlace-Prüfung (idet) ist direkt abbrechbar.",
            en: "Clicking 'Abort' on Windows now terminates the entire process tree (taskkill /F /T /PID) so no orphaned ffmpeg.exe workers keep running; interlace detection (idet) is also cancellable.",
          },
          {
            de: "Unterschreitet ein fertig kodiertes Video das Ersparnis-Minimum oder wird größer als das Original, landet es nun sauber als „Übersprungen“ in Verlauf und Merkliste statt als roter Fehler.",
            en: "If a finished encode falls below the minimum space savings or ends up larger than the original, it is now recorded as 'Skipped' in History and the Skip List instead of failing.",
          },
        ],
      },
      {
        type: "changed",
        items: [
          {
            de: "Der Verlauf zeigt direkt unter dem Status-Badge eine knappe Kurzbegründung für übersprungene und bekannte Fehlerfälle (z. B. „Wäre größer“, „Unter Minimum (< 12 %)“, „Bereits AV1“, „Datei/Laufwerk nicht gefunden“).",
            en: "History now displays a concise one-line reason directly beneath the status badge for skipped and known failed entries (e.g. 'Would be larger', 'Below min. (< 12%)', 'Already AV1', 'File/drive not found').",
          },
        ],
      },
    ],
  },
  {
    version: "1.1.3",
    date: "2026-12-12",
    summary: {
      de: "Windows-Shutdown-Abbrüche sauber als Pause/Wartend behandeln, Panic-Crash-Log ergänzen und fehlgeschlagene Jobs direkt in den Verlauf verschieben.",
      en: "Treat Windows shutdown process terminations cleanly as interrupted/queued jobs, add a panic crash log, and move failed jobs directly to History.",
    },
    sections: [
      {
        type: "fixed",
        items: [
          {
            de: "Prozessabbrüche durch Windows-Neustarts oder Herunterfahren (z. B. Exit-Code 1073807364 / 0x40010004) werden jetzt als Unterbrechung erkannt – die betroffenen Jobs bleiben auf „Wartend“ statt als Fehler zu landen.",
            en: "Subprocess terminations caused by Windows reboots or shutdowns (e.g. exit code 1073807364 / 0x40010004) are now recognized as interruptions and reset to 'Queued' instead of failing.",
          },
          {
            de: "Unerwartete Rust-Panics werden zusätzlich mit Zeitstempel in crash.log neben bitcrimp.db protokolliert.",
            en: "Unexpected Rust panics are now logged with a timestamp to crash.log next to bitcrimp.db.",
          },
        ],
      },
      {
        type: "changed",
        items: [
          {
            de: "Fehlgeschlagene Jobs werden sofort aus der Warteschlange entfernt und stehen mit Fehlerdetails sowie Neustart-Button im Bereich „Verlauf & Statistik“. Bereits vorhandene Fehler in der Warteschlange werden beim Start automatisch in den Verlauf übernommen.",
            en: "Failed jobs are now removed from the Queue immediately and kept in History & Stats with error logs and retry actions. Existing failed queue entries are migrated automatically on startup.",
          },
        ],
      },
    ],
  },
  {
    version: "1.1.2",
    date: "2026-12-11",
    summary: {
      de: "Stabilerer Windows-Auto-Updater über natives Schannel-TLS, automatischen Download-Retry und direkte Fehleranzeige im Dashboard-Banner.",
      en: "More reliable Windows auto-updater using native Schannel TLS, automatic download retry, and inline error reporting in the dashboard update banner.",
    },
    sections: [
      {
        type: "fixed",
        items: [
          {
            de: "Auto-Updater und HTTP-Client nutzen unter Windows jetzt natives Schannel-TLS (native-tls) statt rustls, versuchen fehlgeschlagene Downloads automatisch ein zweites Mal und zeigen Fehler inkl. „Erneut versuchen“ direkt im Dashboard-Banner an.",
            en: "Auto-updater and HTTP client on Windows now use native Schannel TLS (native-tls) instead of rustls, automatically retry failed downloads once, and display errors with a 'Retry Update' button directly in the dashboard banner.",
          },
        ],
      },
    ],
  },
  {
    version: "1.1.1",
    date: "2026-12-11",
    summary: {
      de: "Laufwerksneutrale Dashboard-Begriffe, direkter Update-Hinweis im Dashboard, aktualisierte Verlaufs-Fehlereinträge bei Neustart, freundlichere Analyse-Texte und flüssigere Restzeitanzeige.",
      en: "Storage-agnostic dashboard labels, direct startup update banner on the dashboard, in-place history updates when retrying failed jobs, friendlier quality search messages, and smoother ETA countdowns.",
    },
    sections: [
      {
        type: "added",
        items: [
          {
            de: "Update-Hinweis direkt im Dashboard: Verfügbare GitHub-Updates erscheinen nach dem Start als Banner mit „Jetzt aktualisieren“, „Was ist neu?“ und Ausblenden-Button.",
            en: "Dashboard update banner: Available GitHub updates appear right at the top of the dashboard after startup with 'Update Now', 'What's New', and dismiss controls.",
          },
        ],
      },
      {
        type: "changed",
        items: [
          {
            de: "Laufwerksneutrale Begriffe im Dashboard, Ablauf & Einstellungen (z. B. „5. Speichern“ und „Speicher-I/O frei“ statt NAS-spezifischer Labels).",
            en: "Storage-agnostic terminology across Dashboard, Workflow, and Settings (e.g. '5. Save' and 'Storage I/O idle' instead of NAS-only labels).",
          },
          {
            de: "Verlauf aktualisiert bestehende Fehlereinträge direkt, sobald ein neu angestoßener Job abgeschlossen wird oder erneut fehlschlägt.",
            en: "History updates the existing failed entry in place once a retried job finishes or fails again.",
          },
          {
            de: "Freundlichere Statusanzeige während der Qualitätsermittlung („Ermittle optimale Qualität (Test …)“) und weich geglättete, sekundengenau herunterzählende Restdaueranzeige.",
            en: "Friendlier quality search status text ('Finding optimal quality (Test …)') and smoothed, second-by-second ETA countdowns.",
          },
        ],
      },
    ],
  },
  {
    version: "1.1.0",
    date: "2026-12-10",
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
