# Changelog

Alle relevanten Änderungen an **Bitcrimp** werden hier festgehalten.

## [Unreleased]

## [1.5.0] – 2026-12-15

### Hinzugefügt
- **Dauerhafte, intelligente Ordner-Überwachung (`src/db/schema.sql`, `src/db/mod.rs`, `src/media/scanner.rs`, `src/service.rs`, `src/ui/queue.rs`, `src/ui/mod.rs`):** Lokale Ordner und NAS-/SMB-Pfade lassen sich jetzt dauerhaft als überwachte Ordner direkt in einer kompakten, einklappbaren Karte oben in der Warteschlange eintragen. Bitcrimp prüft sie automatisch im wählbaren Intervall (5 / 15 / 30 / 60 Min.), optional beim Programmstart sowie jederzeit per „Jetzt prüfen“.
- **Intelligente Erkennung bereits verarbeiteter & noch wachsender Videos (`src/db/mod.rs`, `src/media/scanner.rs`):** Der Scanner gleicht neue Funde jetzt zusätzlich gegen den Verlauf (`job_history`, inkl. Originaldateien im Testmodus sowie erzeugter Ausgabedateien) ab und überspringt bei der Überwachung frisch geänderte Dateien (< 30 s Ruhezeit), damit laufende Downloads oder Kopiervorgänge nicht zu früh angefasst werden. Ändert sich die Dateigröße eines Videos, wird es automatisch wieder als neu erkannt.
- **Optionaler Auto-Start für überwachte Ordner (`src/models/mod.rs`, `src/service.rs`, `src/ui/queue.rs`):** Neue Videos werden ab Werk sicher nur in die Warteschlange eingereiht; über den Schalter „Automatisch starten“ kann die Verarbeitung bei Funden auch vollautomatisch loslaufen.

## [1.4.0] – 2026-12-13

### Hinzugefügt
- **SSD-schonende „Sample-First“-Qualitätsmessung direkt im Rust-RAM (`src/media/ram_crf.rs`, `src/media/mod.rs`):** Bevor ein großes Video komplett geladen wird, zieht Bitcrimp unter dem `NasIoLock` zuerst nur 3–5 kurze Ausschnitte (8–10 s) direkt in den System-RAM (`Vec<u8>`), führt `idet` (Halbbild-Erkennung) direkt im RAM aus und ermittelt die optimale CQ-Stufe per VMAF/XPSNR vollständig über `ffmpeg`-Pipes und Windows Named Pipes (`0 Bytes` SSD-Schreiblast für alle verworfenen Test-Encodes). Wird ein Video wegen zu geringer Ersparnis übersprungen, wird die große Quelldatei gar nicht erst heruntergeladen oder auf die SSD geschrieben.
- **Dynamischer RAM-Quellpuffer beim finalen Encode (`src/media/ram_encode.rs`, `src/media/mod.rs`):** Nach bestandener Qualitätsmessung puffert Bitcrimp die Quelldatei (inkl. verlustfreier Container-Bereinigung/Sprachfilterung im selben Durchgang) automatisch direkt im freien System-RAM, solange mindestens 8 GiB Sicherheitsreserve frei bleiben, und streamt sie per `pipe:0` an `ffmpeg` – die SSD sieht dann nur noch die fertige, geschrumpfte Ausgabedatei. Übergroße Dateien weichen automatisch auf den SSD-Arbeitsordner aus.
- **Single-Pass-Container-Remux im SSD-Fallback (`src/media/preprocess.rs`):** Muss eine Datei auf der SSD vorgeladen *und* bereinigt werden (Cover-Bild, Sprachfilter, `.avi`/`.wmv`), packt `ffmpeg` sie jetzt direkt von der Quelle in einem Durchgang um statt erst `src_...` und danach `clean_...` doppelt zu schreiben.

### Geändert
- **Einstellungen & Dashboard vereinfacht – keine manuelle RAM-Disk mehr nötig (`src/ui/settings.rs`, `src/ui/dashboard.rs`, `src/ui/mod.rs`, `src/ui/pipeline.rs`):** Da Bitcrimp freien System-RAM nun vollautomatisch für Qualitätsmessungen und Quellpuffer nutzt, wurden die manuellen RAM-Disk-Felder aus den Einstellungen und die RAM-Disk-Kachel aus dem Dashboard entfernt (bestehende Datenbanken bleiben per `#[serde(default)]` voll kompatibel).
- **SQLite- & `ab-av1`-Schreiblast deutlich reduziert (`src/db/mod.rs`, `src/media/ab_av1.rs`, `src/media/mod.rs`):** SQLite nutzt jetzt `PRAGMA temp_store = MEMORY`, 64 MiB Page-Cache (`cache_size = -65536`), 256 MiB `mmap_size` sowie einen RAM-Cache für `AppSettings`; Live-Phasenwechsel eines laufenden Jobs werden nur noch im Arbeitsspeicher statt bei jedem Schritt in die WAL-Datei geschrieben. Im `ab-av1`-Fallback ist zudem `--cache false` aktiv, damit keine unnötigen Cache-Dateien mehr unter `%LOCALAPPDATA%` landen.

## [1.3.0] – 2026-12-12

### Hinzugefügt
- **Automatischer System-RAM-Schutz im Scheduler (`src/scheduler/hardware.rs`, `src/scheduler/policy.rs`, `src/scheduler/engine.rs`):** Der Scheduler prüft neben freiem GPU-VRAM jetzt auch den freien System-RAM inklusive 2 GiB Sicherheitsreserve (`RAM_SAFETY_HEADROOM_BYTES`), bevor zusätzliche parallele Worker gestartet werden (der erste Worker darf für garantierten Fortschritt immer starten).

### Geändert
- **SSD-Arbeitsordner mit Windows-RAM-Cache als Standard (`src/models/mod.rs`, `src/ui/settings.rs`, `src/ui/dashboard.rs`, `src/ui/pipeline.rs`):** `ramdisk_path` ist ab Werk leer, sodass Bitcrimp laufende Jobs standardmäßig direkt im schnellen SSD-Arbeitsordner (`C:\Temp_Encode`) ablegt und Windows freien Arbeitsspeicher automatisch als Dateisystem-Cache nutzt – ohne zwingende RAM-Disk-Einrichtung.
- **Optionale RAM-Disk in den Expertenbereich verschoben (`src/ui/settings.rs`, `src/ui/dashboard.rs`):** Die optionale RAM-Disk-Konfiguration samt Reserve-Puffer sitzt jetzt sauber im eingeklappten Bereich „Für Fortgeschrittene“; im Dashboard wird die RAM-Disk-Anzeige nur noch eingeblendet, wenn tatsächlich eine erreichbare RAM-Disk aktiv ist.

## [1.2.4] – 2026-12-12

### Behoben
- **Widersprüchliche Ersparnis-Meldungen bei übersprungenen Videos (`src/media/ab_av1.rs`, `src/media/mod.rs`, `src/ui/i18n.rs`):** Nach einem Abbruch der `crf-search`-Stichprobe wertet Bitcrimp jetzt alle getesteten Stichproben statt blind dem letzten Zwischenversuch aus. Hatte ein Versuch das Qualitätsziel erreicht, wird nur dessen (tatsächlich unter dem Minimum liegende) Ersparnis gemeldet; wurde das Qualitätsziel bei keinem getesteten CQ erreicht, erscheint eine klare Meldung mit maximal erreichtem CQ/Score statt einer irreführenden Ersparnis-Zahl.

### Geändert
- **Klare Farbcodierung in Verlauf & Merkliste (`src/ui/theme.rs`, `src/ui/history.rs`):** Unterschiedliche Status- und Überspring-Gründe erhalten eigene ruhige Semantik-Farben (Grün: Ersetzt, Blau: Testmodus/Namenskollision, Rot: Fehler/Prüfung fehlgeschlagen, Amber: Ersparnis unter Minimum, Rostorange: Wäre größer als Original, Violett: Qualitätsziel nicht erreichbar, Grau: Bereits Ziel-Codec/Zu klein/Manuell) über Status-Badge, Kurzbegründung, Ersparnis-Wert und Log-Button.

## [1.2.3] – 2026-12-12

### Behoben
- **FFmpeg-/FFprobe-Download & GitHub-API-Robustheit (`src/media/tools.rs`):** Der Tool-Downloader nutzt jetzt den aktuellen GitHub-Endpoint `FFmpeg-Builds/FFmpeg-Builds`, streamt große Archive speicherschonend direkt auf die Platte (statt ~205 MB im RAM zu puffern) und wiederholt Anfragen automatisch mit IPv4-Fallback, um Verbindungsabbrüche (`error sending request`) beim Download über GitHub/Azure zu vermeiden.

### Hinzugefügt
- **Echter Online-Versionsabgleich für `ab-av1`, `ffmpeg` & `ffprobe` (`src/media/tools.rs`, `src/service.rs`, `src/ui/settings.rs`, `src/ui/mod.rs`):** „Auf Updates prüfen“ (und beim Start mit aktiviertem Auto-Update-Check) gleicht die lokal gefundenen Versionen jetzt gegen die aktuellen GitHub-Releases ab. Die Tabelle in den Einstellungen zeigt nun getrennt die Spalten **Status** (`Aktuell`, `Update verfügbar`, `Installiert (ungeprüft)`, `Installiert (Offline)`, `Fehlt`), **Installiert**, **Neueste** und **Aktiver Pfad** statt nur pauschal „Bereit“.

### Geändert
- **Klarer Hinweis zu HDR10/HLG vs. Dolby Vision (`src/ui/settings.rs`):** Der Tooltip der HDR-Option erklärt jetzt eindeutig, dass statische HDR10/HLG/BT.2020-Metadaten in 10-Bit-Encodes erhalten bleiben, dynamisches Dolby Vision (RPU) beim Neukodieren über FFmpeg/ab-av1 jedoch nicht übernommen wird (DV-Dateien bleiben per Standard-Skip für HEVC/AV1 ohnehin unangetastet).

## [1.2.2] – 2026-12-12

### Hinzugefügt
- **Warteschlange: Ausgewählte Videos ganz nach vorne/hinten verschieben (`src/ui/queue.rs`, `src/db/mod.rs`, `src/service.rs`, `src/ui/icons.rs`):** In der Werkzeugleiste der Warteschlange erscheinen bei ausgewählten wartenden/pausierten Videos die Buttons „Nach vorne (N)“ und „Nach hinten (N)“, um einzelne oder mehrere Einträge inklusive Prioritätsanpassung direkt an den Anfang oder ans Ende der Jobreihenfolge zu setzen.
- **Verlauf und Langzeitstatistik getrennt zurücksetzen (`src/db/schema.sql`, `src/db/mod.rs`, `src/ui/history.rs`, `src/ui/dashboard.rs`, `src/ui/charts.rs`):** „Verlauf leeren“ löscht jetzt ausschließlich die Verlaufsliste, während der gesamte eingesparte Speicherplatz seit Installation und die Ergebnisverteilung in `app_stats` erhalten bleiben. Über den neuen Button „Statistik zurücksetzen“ lassen sich die Langzeitzähler unabhängig vom Verlauf auf 0 zurücksetzen.

### Geändert
- **Verständlichere Kurz-Angaben bei aktiven Dashboard-Workern (`src/ui/dashboard.rs`):** Statt kryptischer Rohwerte zeigen aktive Worker nun knappe, selbsterklärende Angaben (`Video: 1080p`, `Stufe: CQ 37`, `Ziel: VMAF 95,5`, `Job: 42 %`) inklusive hilfreicher Tooltips für RAM/SSD-Staging und Qualitätsstufe.

### Behoben
- **Fehlgeschlagene Verlaufseinträge bei Pfadvarianten zuverlässig aktualisiert (`src/db/mod.rs`, `src/service.rs`):** Der Abgleich fehlgeschlagener Verlaufseinträge bei erfolgreichem Wiederholungslauf normalisiert jetzt Dateipfade (Groß-/Kleinschreibung, `/` vs. `\`, `\\?\`-Präfix) und bereinigt beim App-Start automatisch eventuell noch verbliebene Alt-Fehlereinträge bereits erfolgreich verarbeiteter Videos.

## [1.2.1] – 2026-12-12

### Geändert
- **Echte Release-Notes auf GitHub & im Auto-Updater (`.github/workflows/release.yml`, `AGENTS.md`):** Der Release-Workflow extrahiert bei jedem Release-Tag automatisch den passenden Abschnitt aus `CHANGELOG.md` nach `release-notes.md` und nutzt ihn sowohl als vollständigen Release-Text auf GitHub (`body_path`) als auch für `notes` in `latest.json` (kein Platzhalter mehr).

## [1.2.0] – 2026-12-12

### Hinzugefügt
- **100 % native Rust-GUI (`iced 0.14` mit `wgpu` + `tiny-skia` Fallback):** Tauri 2, TypeScript, React, Vite und WebView2 wurden vollständig entfernt. Das gesamte Projekt läuft jetzt als schlankes natives Rust-Binary direkt auf dem OS-Grafiktreiber (`DirectX 12`/`Vulkan`) mit 0 % Leerlauf-Redraws.
- **GPU-beschleunigte Live-Graphen im Dashboard & Ablauf (`src/ui/charts.rs`, `src/ui/dashboard.rs`, `src/ui/pipeline.rs`):**
  - 2-Minuten-Live-Verlaufsgraph (`TelemetryChart`) mit Umschalter (`FPS` vs. `GPU & CPU %` inkl. VRAM-Linie), Eased-Gradient-Fills und interaktiven Hover-Tooltips.
  - Ersparnis- & Ergebnis-Chart (`SavingsChart`) für die letzten 24 abgeschlossenen Encodes (mit Ø-Referenzlinie und Hover-Details zu Dateiname, GB-Ersparnis & CQ) sowie Verteilungs-Ansicht.
  - Kompakte Auslastungs-Gauges (`mini_gauge`) unter jedem Hardware-Sensor und ein Vektor-Flussdiagramm (`pipeline_flow_chart`) unter „Ablauf & Logik“.
- **Nativer Rust-Auto-Updater & schlanker NSIS-Workflow (`src/updater.rs`, `installer/bitcrimp.nsi`, `.github/workflows/release.yml`):** GitHub-Update-Check (`latest.json` + Releases-API-Fallback), SHA-256-Prüfung, Streaming-Download mit Retry sowie native Ordnerdialoge über `rfd` und automatische Windows-Light/Dark-Theme-Erkennung über `dark-light`.

### Geändert
- **Projektstruktur in den Repository-Root verschoben (`Cargo.toml`, `build.rs`, `src/`):** Kein `src-tauri/`-Unterordner und kein `node_modules/` mehr nötig; direkte Anbindung der UI an `AppCore` (`src/service.rs`) ohne IPC-/JSON-Serialisierung.
- **Alle 5 Views, Modals & Workflows vollständig in Rust portiert (`src/ui/*.rs`):** Inklusive Windows-11-Workstation-Palette, gestochen scharfer SVG-Icons, Sortierung, Paginierung, Shift+Klick-Mehrfachauswahl, Drag-&-Drop-Ordnerscan, `LogModal` (mit Clipboard-Copy), `ChangelogModal`, `ConfirmDialog` und DE/EN-Umschaltung.

## [1.1.4] – 2026-12-12

### Hinzugefügt
- **Netzlaufwerk- & Laufwerks-Ausfallschutz (`media/tools.rs`, `models/mod.rs`, `scheduler/engine.rs`, `views/DashboardView.tsx`):** Ist ein Laufwerk oder UNC-Share (z. B. `Z:\` oder `\\NAS\Share`) plötzlich nicht mehr erreichbar, pausiert der Scheduler automatisch mit einem Hinweisbanner im Dashboard (inkl. „Fortsetzen“-Button) statt die Warteschlange mit Hunderten Fehlern abzuarbeiten.

### Behoben
- **Vollständiger Prozessbaum-Abbruch beim Klick auf „Abbrechen“ (`media/tools.rs`, `media/ab_av1.rs`, `media/preprocess.rs`, `media/idet.rs`, `media/mod.rs`):** Unter Windows beendet Bitcrimp laufende Jobs jetzt per `taskkill /F /T /PID` inklusive aller von `ab-av1.exe` gestarteten `ffmpeg.exe`-Unterprozesse, und auch die Interlace-Prüfung (`idet`) ist direkt abbrechbar – es bleiben keine verwaisten FFmpeg-Worker mehr aktiv.
- **Größenschutz nach Kodierung als „Übersprungen“ statt „Fehler“ (`error.rs`, `media/safe_replace.rs`, `media/mod.rs`):** Unterschreitet das fertig kodierte Video die konfigurierte Mindestersparnis oder wird größer als das Original (`AppError::InsufficientSavings`), verbucht Bitcrimp den Job nun sauber als „Übersprungen“ inkl. Merkliste statt als roten Fehler.

### Geändert
- **Kurzbegründung im Verlauf auf einen Blick (`lib/format.ts`, `views/HistoryView.tsx`):** Unter dem Status-Badge bei „Übersprungen“ und bekannten „Fehler“-Fällen zeigt der Verlauf jetzt direkt eine knappe, einzeilige Ursache (z. B. `Wäre größer`, `Unter Minimum (< 12 %)`, `Bereits AV1`, `Datei/Laufwerk nicht gefunden`).

## [1.1.3] – 2026-12-12

### Behoben
- **Windows-Neustart-/Shutdown-Abbruch nicht mehr als Job-Fehler gewertet (`media/tools.rs`, `media/ab_av1.rs`, `media/preprocess.rs`, `media/ffprobe.rs`, `media/idet.rs`, `scheduler/engine.rs`):** Wird ein laufender Encode- oder Analyse-Prozess beim Herunterfahren bzw. Windows-Update-Neustart vom Betriebssystem beendet (z. B. Exit-Code `1073807364` / `0x40010004`), erkennt Bitcrimp dies jetzt als Unterbrechung (`Cancelled`) und setzt die betroffenen Jobs sauber zurück auf `Wartend` statt sie als fehlgeschlagen zu markieren.
- **Panic-Crash-Log ergänzt (`src-tauri/src/lib.rs`):** Unerwartete Rust-Panics werden zusätzlich mit UTC-Zeitstempel in `crash.log` neben `bitcrimp.db` protokolliert.

### Geändert
- **Fehlgeschlagene Jobs direkt in den Verlauf verschoben (`scheduler/engine.rs`, `db/mod.rs`, `views/QueueView.tsx`, `App.tsx`):** Jobs, die mit einem echten Fehler abbrechen, werden nun sofort aus der Warteschlange entfernt und nur noch im Bereich „Verlauf & Statistik“ geführt (inkl. Neustart-Möglichkeit). In der Warteschlange bleiben ausschließlich anstehende und aktuell laufende Jobs; bestehende Alt-Fehler aus der Warteschlange werden beim App-Start automatisch in den Verlauf überführt und dort bereinigt.

## [1.1.2] – 2026-12-11

### Behoben
- **Auto-Updater unter Windows stabilisiert (`src-tauri/Cargo.toml`, `src/App.tsx`, `src/views/DashboardView.tsx`):** Updater und HTTP-Client nutzen unter Windows jetzt natives Schannel-TLS (`native-tls`) statt `rustls`, wiederholen fehlgeschlagene Downloads automatisch einmalig und zeigen eventuelle Update-Fehler inkl. „Erneut versuchen“ direkt im Dashboard-Banner an.

## [1.1.1] – 2026-12-11

### Hinzugefügt
- **Update-Hinweis direkt im Dashboard (`App.tsx`, `views/DashboardView.tsx`):** Steht beim Start über die automatische GitHub-Prüfung ein Update bereit, erscheint direkt oben im Dashboard ein Hinweisbanner mit Buttons für „Jetzt aktualisieren“, „Was ist neu?“ und zum Ausblenden.
- **Zweisprachige GitHub-Dokumentation (`README.md`, `README.de.md`):** Die GitHub-Hauptseite (`README.md`) ist jetzt auf Englisch verfasst, ergänzt um die deutsche Version (`README.de.md`) mit direktem Sprach-Umschalter im Header.

### Geändert
- **Laufwerksneutrale Bezeichnungen (`views/DashboardView.tsx`, `lib/format.ts`, `media/mod.rs`, `views/PipelineView.tsx`, `views/SettingsView.tsx`):** Begriffe wie „5. NAS“, „NAS-I/O frei“, „NAS-Kopie“ oder „Warte auf NAS-Lesezugriff“ wurden durch neutrale Bezeichnungen („5. Speichern“, „Speicher-I/O frei“, „Speichern“, „Warte auf Lese-/Schreibzugriff...“) ersetzt, sodass auch Nutzer ohne NAS direkt klarkommen.
- **Verlauf aktualisiert bestehende Fehlereinträge (`db/mod.rs`):** Wird ein fehlgeschlagenes Video erneut angestoßen, aktualisiert Bitcrimp den bestehenden Fehlereintrag im Verlauf direkt mit dem neuen Ergebnis (Erfolg, Übersprungen oder aktualisierte Fehlermeldung) und bereinigt die Statistik-Zähler ohne Doppelzählung.
- **Freundlichere Analyse-Statusmeldung (`media/mod.rs`):** Während der Qualitäts-Voranalyse zeigt das Dashboard nun verständlichere Hinweise wie „Ermittle optimale Qualität (Test 2 · CQ 23 · VMAF 90,3 · ca. 62 % kleiner)“ statt roher „Stichprobe #…“-Meldungen.
- **Flüssigere Restdauer-Anzeige (`scheduler/engine.rs`, `lib/format.ts`):** Worker- und Gesamt-Restzeit werden im Scheduler per exponentiellem gleitendem Durchschnitt (EMA) geglättet, zählen im 1-Sekunden-Takt weich herunter und vermeiden Rundungsartefakte wie „60 s“.

## [1.1.0] – 2026-12-10

### Hinzugefügt
- **Optionaler Sprachfilter für Tonspuren & Untertitel (`models/mod.rs`, `media/ffprobe.rs`, `media/preprocess.rs`, `media/mod.rs`, `views/SettingsView.tsx`, `views/PipelineView.tsx`):** Über `keepAudioLanguages` und `keepSubtitleLanguages` (mit Schnell-Buttons in den Einstellungen) lassen sich unerwünschte Tonspuren und Untertitel vorab verlustfrei herausfiltern (inkl. `none` für alle Untertitel entfernen und Stumm-Schutz, falls keine Audiosprache passt).
- **Wählbares Ziel-Containerformat `.mkv` / `.mp4` (`models/mod.rs`, `media/ffprobe.rs`, `media/ab_av1.rs`, `media/staging.rs`, `media/safe_replace.rs`, `media/scanner.rs`, `views/SettingsView.tsx`, `views/PipelineView.tsx`):** Nutzer können jetzt zwischen `MKV (Matroska)` und `MP4` wählen. Bei `MP4` setzt Bitcrimp automatisch `movflags=+faststart`, bei HEVC `tag:v=hvc1`, wandelt Text-Untertitel in `mov_text` und lässt nicht-MP4-kompatible Bild-Untertitel (PGS/VobSub/DVB) sicher aus.
- **In-App-Changelog-Ansicht (`lib/changelog.ts`, `components/ChangelogModal.tsx`, `Sidebar.tsx`, `SettingsView.tsx`, `App.tsx`):** Neue „Was ist neu – Changelog“-Ansicht direkt über die Seitenleiste (neben der Version) oder unter „App-Info & GitHub-Updates“, inklusive Anzeige der Release-Notes zu verfügbaren GitHub-Updates.
- **Universelle GPU- & Codec-Unterstützung (`models/mod.rs`, `media/encoders.rs`, `media/ab_av1.rs`, `media/mod.rs`, `media/staging.rs`, `media/safe_replace.rs`, `scheduler/policy.rs`, `commands/mod.rs`, `views/SettingsView.tsx`, `views/PipelineView.tsx`):** Bitcrimp läuft jetzt auch ohne NVIDIA-AV1-Karte auf NVIDIA (`nvenc`), Intel (`qsv`), AMD (`amf`) sowie per CPU-Software (`libsvtav1`, `libx265`, `libx264`). Ziel-Codec (`AV1`, `HEVC`, `H.264`) und Backend (`Automatisch`, `NVIDIA`, `Intel`, `AMD`, `CPU`) sind frei wählbar — inklusive parallelem FFmpeg-Hardware-Check (`detect_encoders`), dynamischen CRF/CQ-Suchbereichen für VMAF/XPSNR und automatischer CPU-Worker-Begrenzung.
- **Überarbeitete GitHub-Hauptseite (`README.md`):** Modernes Layout mit zentriertem Header, Status-Badges, Hardware-/Codec-Matrix, Mermaid-Pipeline-Diagramm, kompakter Feature-Tabelle und klappbarem Entwickler-Bereich.
- **Fehlgeschlagene Videos aus dem Verlauf neu starten (`db/mod.rs`, `commands/mod.rs`, `lib.rs`, `lib/tauri.ts`, `App.tsx`, `views/HistoryView.tsx`):** Im Verlauf lassen sich fehlgeschlagene Videos jetzt direkt per Klick pro Zeile (`retry_history_entry`) oder gesammelt über „Fehler neu starten“ im Header (`retry_failed_history_entries`) wieder in die Warteschlange einreihen (inkl. Entfernen aus der Merkliste) und bei ruhendem Scheduler automatisch starten.

### Behoben
- **Eingebettete Vorschaubilder (`attached_pic`), Legacy-Container & `libopus` `Non-monotonic DTS` (`media/ffprobe.rs`, `media/staging.rs`, `media/preprocess.rs`, `media/ab_av1.rs`, `media/mod.rs`):** `ffprobe` erfasst nun den echten Videostream-Index (`video_stream_index`) sowie eingebettete Cover (`has_attached_pic`); betroffene Dateien und Legacy-Container (`.wmv`, `.asf`, `.avi`, `.flv`, `.mpg`, `.mpeg`, `.vob`) werden vor `ab-av1` verlustfrei mit `-fflags +genpts` nach MKV bereinigt (inkl. Untertitel-SRT-Fallback), und alle `libopus`-Encodes nutzen `af=aresample=async=1` gegen rückwärts springende Audio-Timestamps.

## [1.0.0] – 2026-12-10

Erstes öffentliches Release mit Windows-NSIS-Installer (`Bitcrimp_1.0.0_x64-setup.exe`), signierten GitHub-Auto-Updates (`latest.json`) und automatischer GitHub-Release-Pipeline.

### Hinzugefügt
- **Release- & Update-Infrastruktur (`src-tauri/tauri.conf.json`, `.github/workflows/release.yml`, `README.md`, `LICENSE`):** Signierter Windows-NSIS-Installer für Version `1.0.0`, hinterlegter Updater-Public-Key für GitHub Releases sowie deutsche Projektdokumentation und Apache-2.0-Lizenz & Haftungsausschluss.
- **Intelligente Stichproben-Beschleunigung (`models/mod.rs`, `media/ab_av1.rs`, `views/SettingsView.tsx`):** Neuer Standardmodus `SearchSpeed::Balanced` (in den Einstellungen wählbar zwischen `Ausgewogen`, `Schnell` und `Gründlich`) verkürzt besonders 4K-Analysen um ca. Faktor 8×–15× über kurze 10s-Stichproben (`--samples 3–5`), gezielten NVENC-CQ-Suchbereich (`18–44`, `--score-tolerance 0.3`) und VMAF-Frame-Subsampling (`n_subsample=4` bei 4K / `2` bei HD).
- **Schutz vor winzigen/defekten Dummy-Dateien (`media/scanner.rs`, `scheduler/engine.rs`, `views/QueueView.tsx`):** Videodateien unter 1 MiB (z. B. 575-Byte-Torrent-Werbedateien) werden beim Ordnerscan automatisch ignoriert (im Scan-Bericht als `Zu klein (< 1 MB)` gezählt) und für bereits eingereihte Jobs beim Start übersprungen statt einen Analyse-Fehler auszulösen.
- **Skalierbarkeit für große Bibliotheken (`db/schema.sql`, `db/mod.rs`, `commands/mod.rs`, `media/scanner.rs`, `scheduler/engine.rs`, `components/PaginationBar.tsx`, `views/QueueView.tsx`, `views/HistoryView.tsx`, `App.tsx`):**
  - Alle blockierenden SQLite- und Dateisystem-Commands auf `async` + `tokio::task::spawn_blocking` umgestellt (kein Blockieren des WebView2-UI-Threads).
  - SMB-Ordnerscan liest Größe/Zeitstempel direkt aus dem `WalkDir`-Verzeichniseintrag (ohne Extra-Netzwerk-Roundtrips), gleicht gegen `load_skip_list_index()` im RAM ab und schreibt per 500er-Batch (`enqueue_jobs_batch` / `add_skip_entries_batch`).
  - Warteschlange, Verlauf und Merkliste rendern per `<PaginationBar />` maximal 100 Zeilen gleichzeitig (mit `useDeferredValue` für verzögerungsfreie Suche).
  - Telemetrie nutzt indexgestütztes `count_pending_jobs()`, und `App.tsx` lädt Daten tab-abhängig sowie gedrosselt (1,5 s Trailing-Throttle).
- **5-Schritte-Live-Ansicht & Voranalyse-Fortschritt im Dashboard (`models/mod.rs`, `media/nas_lock.rs`, `media/safe_replace.rs`, `media/ab_av1.rs`, `media/mod.rs`, `scheduler/engine.rs`, `views/DashboardView.tsx`):** Jeder aktive Worker zeigt jetzt eine übersichtliche 5-Schritte-Prozessleiste (`1. Holen` → `2. Analyse` → `3. Kodieren` → `4. Prüfen` → `5. NAS`) mit echtem Phasen-Fortschritt: Live-Byte-Anzeige bei NAS-Kopien, Live-Streaming der `ab-av1 crf-search`-Stichproben (Stichproben-Nummer, CQ, VMAF/XPSNR, geschätzte Ersparnis) sowie Encode- und Verifizierungsstatus.
- **Automatisch schrumpfende Warteschlange & Verlaufs-Tooltips (`db/mod.rs`, `lib.rs`, `media/mod.rs`, `scheduler/engine.rs`, `views/QueueView.tsx`, `views/HistoryView.tsx`):** Fertig transkodierte und übersprungene Videos werden automatisch aus der Warteschlange entfernt (`prune_finished_queue_jobs` auch beim App-Start), damit jederzeit klar sichtbar bleibt, wie viele Videos noch offen sind. Alle Ergebnisse bleiben dauerhaft im Verlauf (Dashboard-Zähler zählen aus `job_history`), ergänzt um ausführliche Status-, Ersparnis- und CQ/VMAF-Tooltips.
- **Direkt zum Zielordner im Windows Explorer (`commands/mod.rs`, `lib/tauri.ts`, `views/HistoryView.tsx`, `views/QueueView.tsx`):** Klickbare Dateipfad-Links und Ordner-Symbole (`reveal_in_explorer`) bei fertigen Videos in Verlauf, Warteschlange und Merkliste öffnen direkt den Windows Explorer im Zielordner und markieren die fertige Datei.
- **Blitz-Ordnerscan & Just-in-Time-Analyse (`db/mod.rs`, `media/scanner.rs`, `media/mod.rs`, `scheduler/engine.rs`, `views/QueueView.tsx`, `views/PipelineView.tsx`):** Große Bibliotheken werden per SQLite-Batch-Transaktion (`enqueue_jobs_batch`) ohne Massen-`ffprobe` in Sekunden eingereiht. Erst wenn ein Worker-Slot frei ist, prüft der Scheduler ausschließlich das nächste Video per `ffprobe` (inkl. Codec-Skip-Check & exaktem 4K-VRAM-Schutz) und reicht das Ergebnis direkt an die Pipeline weiter.
- **Smart-Audio-Modus & Surround-Steuerung (`models/mod.rs`, `media/ffprobe.rs`, `media/ab_av1.rs`, `views/SettingsView.tsx`):** Neuer Standardmodus `auto` erkennt Audio-Codec, Kanäle und Bitrate automatisch (Opus/kleines AAC ≤ 128k Stereo 1:1 kopieren, Mono → Opus 64k, Stereo → Opus 112k, 5.1/7.1 wahlweise 1:1 für AVR/Heimkino oder Opus 256k/320k).
- **Automatischer HDR-Farbraum-Erhalt (`media/ffprobe.rs`, `media/ab_av1.rs`, `views/SettingsView.tsx`):** `ffprobe` liest nun auch `color_primaries`, `color_transfer` und `color_space` aus; bei HDR10/HLG/BT.2020 werden diese Werte automatisch sauber an 10-Bit NVENC übergeben (`preserveHdrMetadata`, standardmäßig aktiv).
- **Basis- vs. Fortgeschrittenen-Einstellungen & Zweisprachigkeit DE/EN (`lib/i18n.tsx`, `components/Sidebar.tsx`, `views/*.tsx`, `media/mod.rs`):** Einstellungen sind nun übersichtlich in alltägliche Basis-Optionen („Intelligente Automatik“) und ein zugeklapptes Experten-Panel („Für Fortgeschrittene“) unterteilt. Die gesamte Oberfläche, Tooltips, Zahlenformate und Überspring-Meldungen lassen sich per Klick auf Deutsch oder Englisch (`DE` / `EN`) umschalten.
- **Verständliche Überspring-Hinweise & Laien-Erklärungen (`media/mod.rs`, `lib/format.ts`, `views/HistoryView.tsx`, `views/QueueView.tsx`, `views/PipelineView.tsx`):** Statt des rohen englischen `ab-av1`-Textes (`Failed to find a suitable crf`) speichert und zeigt Bitcrimp nun klare deutsche Erklärungen („Kein Fehler – Video wurde zum Schutz übersprungen…“, inkl. geschätzter Ersparnis bzw. Größenzunahme wie `+4,8 % größer`), inklusive Merklisten-Hinweisbox und SD-`.avi`-Beispiel unter „Ablauf & Logik“.
- **Tool-Downloader (`media/tools.rs`, `commands/mod.rs`):** Ein-Klick-Download und -Entpacken der neuesten offiziellen Windows-Builds von `ab-av1` (`alexheretic/ab-av1`) und `ffmpeg`/`ffprobe` (`BtbN/FFmpeg-Builds`) in den lokalen App-Tool-Ordner (`download_tool`).
- **Live-Dashboard (`views/DashboardView.tsx`):** Sekündliche Telemetrie über `bitcrimp://telemetry`, Start/Pause/Nach-aktuellem-Job-stoppen/Sofort-Abbrechen (mit nativem `<dialog>`-Bestätigungsfenster), 4 Kennzahlen-Karten (`tabular-nums`), Hardware-Leiste (GPU-Encode %, VRAM, Temp, CPU, RAM, RAM-Disk, NAS-I/O) und aktive Worker-Slots (`RAM`/`SSD`-Badge, CQ, Qualitätsziel, Schritt, Fortschrittsbalken, FPS, Restzeit).
- **Warteschlange (`views/QueueView.tsx`, `media/scanner.rs`, `db/mod.rs`):** SMB-/UNC-Ordner via nativem Ordnerdialog, Pfad-Eingabe oder Drag & Drop hinzufügen, Live-Fortschrittsanzeige beim Ordnerscan (`bitcrimp://scan-progress` für Ordnersuche und `ffprobe`-Prüfung), Voranalyse- & Transcode-Statusbereich (Anzahl noch zu analysierender Videos + „Alle Fehler neu einreihen“), Scan-Bericht, Filterung, barrierefreie sortierbare Tabelle (`aria-sort`, `Intl.Collator`), Zeilen-Aktionen sowie Mehrfachauswahl (inkl. Shift-Klick) zum Entfernen oder erneuten Versuchen (`remove_queue_jobs`, `retry_queue_jobs`) und „Warteschlange leeren“ (`clear_queue`).
- **Verlauf & Merkliste (`views/HistoryView.tsx`, `components/LogModal.tsx`, `db/mod.rs`):** Durchsuch- und sortierbare Verlaufs-Tabelle mit Status-Badges, Fehler-Log-Modal (`<dialog>`), „Verlauf leeren“ (`clear_history`) sowie Einzel-/Gesamt-Reset der Merkliste.
- **Ablauf & Logik (`views/PipelineView.tsx`, `components/HelpTip.tsx`, `views/SettingsView.tsx`):** Neue Erklär-Ansicht zur vereinfachten Darstellung der Qualitäts-/Ersparnis-Logik (`ab-av1`-Stichproben, Interlacing, RAM-Disk, NVENC-Parameter, Safe-Replace) live gekoppelt an die aktuellen Einstellungen, sowie barrierefreie `?`-Tooltips an allen Einstellungen.
- **Einstellungen, Tool-Manager & GitHub-Updater (`views/SettingsView.tsx`, `App.tsx`):** Sicherheitsbestätigung vor Aktivierung von „Originale ersetzen“, Ordner-Auswahl für Pfade, Temp-Bereinigung, Tool-Status-Tabelle mit Ein-Klick-Download sowie automatischer Start-Update-Check und Ein-Klick-Update über `tauri-plugin-updater` + `relaunch()`.

### Behoben
- **Zuverlässige Live-Restzeit (`Rest:` / `ETA:`) in allen Phasen (`media/ab_av1.rs`, `media/mod.rs`):** `parse_encode_progress_line` parst nun auch `ab-av1`-`eta`-Textformate (`eta 2m 15s`, `eta 45s`, `eta 01:23`, `eta 2 minutes`); `run_encode_cancellable` puffert zuletzt gemeldete FPS/%/ETA-Werte gegen Zeilenflackern, und die Pipeline berechnet per FPS-/Laufzeit-Schätzung sowie Byte-Rate durchgängig Restzeiten für Holen, Analyse, Kodieren (inkl. `predicted_encode_seconds`-Startschätzung) und NAS-Kopie.
- **Echte `ffprobe`-Fehlermeldungen (`media/ffprobe.rs`):** `ffprobe` wird nun mit `-v error` statt `-v quiet` aufgerufen (inkl. Fallback auf Exit-Code, falls `stderr` leer bleibt), sodass Dateifehler wie `File ended prematurely` künftig vollständig angezeigt werden.
- **Warteschlange nach Voranalyse/Abschluss wirklich leeren (`db/mod.rs`, `media/mod.rs`, `scheduler/engine.rs`, `lib.rs`):** `remove_queue_job` schützt aktiv laufende Status (`analyzing`, `copyingBack` usw.) gegen versehentliches Löschen in der UI, weshalb abgeschlossene/übersprungene Jobs nach Worker-Ende nicht aus `queue_jobs` entfernt wurden und als „Voranalyse“ stehen blieben. Neue Worker-Funktion `complete_and_remove_queue_job` löscht sauber nach Buchung in Verlauf/Merkliste, und `prune_finished_queue_jobs` bereinigt vorhandene Alt-Geistereinträge beim App-Start.
- **`ab-av1` 10-Bit Pixelformat (`media/ab_av1.rs`):** `--pix-format yuv420p10le` statt `--enc pix_fmt=p010le` verwendet, da `ab-av1 0.12.0` `-pix_fmt` über `--enc` blockiert und `yuv420p10le` sauber in `av1_nvenc` einspeist.
- **Start-Crash ohne Tokio-Kontext (`commands/mod.rs`, `scheduler/engine.rs`):** `start_scheduler` läuft nun als `async`-Tauri-Command, und `SchedulerEngine::start` nutzt außerhalb einer direkten Tokio-Runtime automatisch `tauri::async_runtime::spawn`.

## [1.1.1] – 2026-12-11 – Phase 3 (Dynamischer Worker-Scheduler, NVML-Monitoring & Graceful Shutdown)

### Hinzugefügt
- **Live-Hardware-Monitor (`scheduler/hardware.rs`):** NVML-Telemetrie (GPU-Name, Encode-Auslastung %, VRAM belegt/gesamt, GPU-Temperatur °C), `sysinfo` (CPU %, RAM) sowie RAM-Disk-Belegung mit automatischem Fallback ohne NVIDIA-GPU.
- **VRAM-Schutz-Policy (`scheduler/policy.rs`):** Dynamische Worker-Begrenzung nach Auflösung (max. 2 parallele Worker bei 4K, bis zu 3–4 bei 1080p/kleiner) inklusive VRAM-Sicherheitsreserve.
- **Dynamischer Worker-Scheduler (`scheduler/engine.rs`):** Asynchroner Worker-Pool mit `Start`, `Pause`, `Nach aktuellem Job stoppen`, sekündlichen Telemetrie-Events (`bitcrimp://telemetry`) und Durchsatz-/Restzeit-Berechnung.
- **Abbrechbare Pipeline & Graceful Shutdown (`media/ab_av1.rs`, `media/mod.rs`, `lib.rs`):** Laufender Live-Fortschrittsparser (`fps`, `%`, `ETA`), sofortiges Beenden laufender `ab-av1`/`ffmpeg`-Prozesse bei Abbruch oder App-Exit, Zurücksetzen unterbrochener Jobs auf `pending` und Aufräumen von Temp-Ordnern.
- **Erweiterte Warteschlangen-Steuerung (`db/mod.rs`, `commands/mod.rs`):** Tauri-Commands für Scheduler-Steuerung, Hardware-Schnappschuss und Warteschlangen-Aktionen (`move_queue_job`, `set_queue_job_priority`, `skip_queue_job`, `retry_queue_job`).

## [1.1.1] – 2026-12-11 – Phase 2 (Rust-Medienkern)

### Hinzugefügt
- **Tool-Manager (`media/tools.rs`):** Auflösung und Versionsprüfung für `ffmpeg`, `ffprobe` und `ab-av1` (konfigurierter Pfad, App-Tool-Ordner oder `PATH`) mit `CREATE_NO_WINDOW` unter Windows.
- **SMB-/UNC-Scanner (`media/scanner.rs`):** Rekursives Durchsuchen von lokalen und Netzwerk-Ordnern (`\\SERVER\Freigabe\...`) inkl. automatischem Überspringen von `VIDEO_TS`/`BDMV`, Namenskollisions-Erkennung, Merklisten-Cache und `ffprobe`-Schnellscan.
- **Analyse & Interlace-Erkennung (`media/ffprobe.rs`, `media/idet.rs`):** Strukturierter JSON-Parser (Auflösung, Codec, FPS, HDR, Ton-/Untertitelspuren) und automatischer `idet`-Scan unter 4K (`bwdif` nur bei echtem Interlacing, 4K+ wird übersprungen).
- **`ab-av1`-Integration (`media/ab_av1.rs`):** `crf-search --stdout-format json` NDJSON-Parser (`sample-encode-done`, `crf-search-done`, `crf-search-error`) mit Abbruch bei zu geringer Ersparnis sowie `encode` (`av1_nvenc`, 10-Bit `p010le`, `uhq`/`hq`, `aq-strength`, `--verify`, `--fail-fast`).
- **NAS-Schutz & RAM-Disk-Manager (`media/nas_lock.rs`, `media/staging.rs`):** Sequenzieller NAS-I/O-Mutex, atomare Speicherplatzprüfung über `GetDiskFreeSpaceExW` mit automatischem SSD-Fallback, sofortiges Löschen der lokalen Quellkopie nach dem Encode und Start-Aufräumen verwaister Temp-Ordner.
- **Dry-Run & Safe-Replace (`media/safe_replace.rs`):** Laufzeit-Toleranzprüfung (max. 3 % / 5 s), Größenschutz, Kopie als `*_tmp_<id>.mkv` aufs NAS mit exaktem Byte-Vergleich vor dem Ersetzen.
- **Datenbank & Tauri-Commands (`db/mod.rs`, `commands/mod.rs`):** Persistenz für Warteschlange, Merkliste und Verlauf/Statistik sowie Commands `check_tools`, `scan_folder`, `probe_video_file`, `remove_queue_job`, `remove_skip_entry`, `clear_skip_list` und `cleanup_temp_files`.

## [0.1.0] – Phase 1 (Projekt-Grundgerüst)

### Hinzugefügt
- **Tauri v2 + Rust-Backend (`bitcrimp_lib`):** Grundstruktur mit `tokio`, `rusqlite` (bundled, WAL-Modus), `nvml-wrapper`, `sysinfo`, `tauri-plugin-dialog`, `tauri-plugin-updater` und `tauri-plugin-process`.
- **SQLite-Schema (`schema.sql`):** Tabellen für `schema_migrations`, `settings`, `queue_jobs`, `job_history`, `skip_list` und `app_stats` inkl. Standardwerten (Testmodus ab Werk aktiv, 4K max. 2 Worker, HD max. 4 Worker, VMAF 95.5, Profile UHQ).
- **Windows-NSIS-Installer & Updater:** Vorkonfiguriert in `src-tauri/tauri.conf.json` (`targets: ["nsis"]`, `createUpdaterArtifacts: true`, GitHub Releases Endpoint). Vor dem ersten signierten Release muss der öffentliche Signatur-Key (`tauri signer generate`) in `plugins.updater.pubkey` eingetragen werden.
- **GitHub-Actions-Release-Workflow (`.github/workflows/release.yml`):** Automatischer Build und Release-Upload von NSIS-Setup (`.exe`), Signaturdatei und `latest.json` bei jedem `v*`-Tag.
- **Frontend-Grundgerüst:** React 19 + TypeScript + Tailwind CSS v4 mit Windows-11-Workstation-Theme (Light/Dark automatisch über `color-scheme` & `light-dark()`, Stahlblau-Akzent, `tabular-nums`, schmale Seitenleiste mit Dashboard, Warteschlange, Verlauf & Merkliste sowie funktionsfähiger Einstellungs-Speicherung in SQLite).
