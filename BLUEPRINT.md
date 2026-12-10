# Projekt-Bauplan: Intelligenter AV1 Hardware-Transcoder für Windows (Rust + Tauri v2)

Entwickle eine produktionsreife, schlanke Windows-11-Desktop-Anwendung für intelligentes 24/7-Massen-Transcoding von Videos nach AV1 per NVIDIA-Hardware-Encoder (NVENC). Die App ersetzt einfache Skripte durch eine automatische Voranalyse pro Video, eine saubere Warteschlangen-Verwaltung für SMB-Netzwerkordner und maximale Datensicherheit.
Projektname: Bitcrimp
---

## 1. Verbindlicher Tech-Stack (nur aktuelle Versionen verwenden)
- **Backend / Kernlogik:** Rust (aktuelles Stable, 1.100+) mit `tokio` (async), `rusqlite` (SQLite-Datenbank für Warteschlange, Verlauf, Merkliste und Statistiken) und `nvml-wrapper` + `sysinfo` (für Live-Auslastung von GPU, VRAM, Temperatur, CPU und RAM).
- **Desktop-Framework & Installer:** Tauri v2 (aktuell v2.13+) mit `tauri-plugin-updater` (signierte Auto-Updates direkt über GitHub Releases), `tauri-plugin-dialog` und Windows NSIS-Installer (`.exe`).
- **Frontend:** TypeScript + React (oder Svelte 5) + Tailwind CSS – strikt als kompakte native Windows-Utility gestaltet (siehe Design-Regeln).
- **Medien-Engine (externe Binaries, per Tool-Manager prüfbar/aktualisierbar):**
  - `ab-av1` (v0.12.0+) für automatische Stichproben-Analyse (`crf-search` / `auto-encode`, `--stdout-format json`, VMAF v1.0.16 1080p/4K oder XPSNR, `--verify`, `--fail-fast`).
  - `ffmpeg` (v9.1+) & `ffprobe` (Hardware-Decoding `nvdec` + Encoding `av1_nvenc` 10-Bit).
- **CI/CD:** Fertiger GitHub-Actions-Workflow (`.github/workflows/release.yml`), der bei einem Git-Tag automatisch das Windows-NSIS-Setup (`.exe`), die Signaturdatei und `latest.json` für den In-App-Updater auf GitHub Releases veröffentlicht.

---

## 2. Intelligente Voranalyse & Encoding-Pipeline (pro Video)
Statt starrer CQ-Werte analysiert das Rust-Backend jedes Video individuell:
1. **Schnell-Scan (`ffprobe`):**
   - Liest Auflösung, Codec, Bitrate, Laufzeit, Bildrate und Tonspuren aus.
   - Überspringt automatisch Dateien, die bereits `av1` oder `hevc` sind (konfigurierbar), sowie Ordner mit `VIDEO_TS` oder `BDMV`.
   - Prüft auf Namenskollisionen (wenn z. B. `film.mkv` neben `film.mp4` bereits existiert).
2. **Automatische Halbbild-Erkennung (Interlacing):**
   - Bei Videos unter 4K prüft ein kurzer FFmpeg-`idet`-Scan (wenige Sekunden), ob echtes Interlacing vorliegt. Nur dann wird `bwdif` aktiviert – progressive Videos bleiben unberührt (schneller und schärfer). Bei 4K+ wird Deinterlacing komplett übersprungen.
3. **Individuelle CQ-Ermittlung (`ab-av1 crf-search`):**
   - Nimmt kurze Stichproben über das Video verteilt und sucht per `av1_nvenc` (10-Bit `p010le`) den sparsamsten CQ-Wert, der das gewählte Qualitätsziel hält (Standard: VMAF >= 95.5 bis 96.0 mit den `vmaf_v1.0.16`-Modellen oder wahlweise XPSNR).
   - **Abbruch bei geringer Ersparnis:** Schätzt `ab-av1`, dass weniger als die eingestellte Mindestersparnis (Standard: mind. 10–15 %) erreicht wird, wird das Video sofort nach der ~30-sekündigen Voranalyse übersprungen und in der SQLite-Merkliste gespeichert – es wird keine Stunde umsonst kodiert.
4. **Standard-Qualitätsprofil (im UI anpassbar):**
   - Video: `av1_nvenc`, 10-Bit (`p010le`), Profil wählbar zwischen **24/7 Maximale Qualität** (`preset=p7` / `slowest`, `tune=uhq`) und **Schnell** (`preset=p6` / `slower`, `tune=hq`), `multipass=fullres`, `rc-lookahead=32`, `spatial-aq=1`, `aq-strength=8` (zum Erhalt feiner Haut- und Bildstrukturen).
   - Audio: Standardmäßig Opus 96 kbps Stereo (oder Passthrough wählbar), Kapitel, Metadaten und Untertitel erhalten, kein Auto-Crop.

---

## 3. Hardware-, RAM-Disk- & NAS-Schutz (entscheidend für 24/7-Betrieb)
- **SMB- & UNC-Unterstützung:** Vollständige Unterstützung für Netzwerkpfade wie `\\SERVER\Freigabe\Ordner` (rekursives Hinzufügen ganzer Ordner über Dialog, Pfad-Eingabe oder Drag & Drop). Mehrere Ordner können als separate Jobs oder in eine gemeinsame Warteschlange eingereiht werden.
- **Sequenzieller NAS-I/O-Lock (Mutex):** Es darf immer nur EIN Worker gleichzeitig eine Quelldatei vom NAS lesen oder eine fertige Datei aufs NAS zurückschreiben. Das verhindert mechanisches Kopfspringen auf NAS-Festplatten.
- **Intelligentes Vorladen (RAM-Disk + SSD-Fallback):**
  - Konfigurierbarer RAM-Disk-Pfad (z. B. `R:\Temp_Encode`) und SSD-Fallback-Pfad (z. B. `C:\Temp_Encode`).
  - Vor dem Vorladen prüft Rust atomar den freien Platz auf der RAM-Disk (Quelldatei + geschätzte Zieldatei aus der Voranalyse + 1 GB Sicherheitsreserve). Reicht der Platz nicht, weicht nur dieser eine Worker automatisch auf die SSD aus.
  - Die lokale Quellkopie wird sofort nach Abschluss des Encodes gelöscht; bei App-Abbruch/Absturz räumt der Start-Check verwaiste Temp-Dateien auf.
- **Dynamische Worker-Steuerung (VRAM-Schutz):**
  - Die App erkennt die Auflösung des nächsten Jobs und die freie VRAM-Menge (über NVML).
  - Konfigurierbare Limits nach Auflösung, z. B.: max. **2 Worker gleichzeitig bei 4K** (damit 16 GB VRAM im `uhq`-Modus nie überlaufen), automatisch bis zu **3–4 Worker bei 1080p/720p/SD**.
- **Kompromisslose Datensicherheit:**
  - **Testmodus (Dry-Run / Sicherer Modus) ab Werk aktiv:** Solange der Nutzer „Originale ersetzen“ nicht explizit aktiviert, legt die App fertige Dateien neben dem Original (oder in einem Zielordner) ab bzw. führt nur Voranalysen durch.
  - **Sicheres Ersetzen:** Verifizierung der neuen Datei (`ab-av1 --verify` bzw. `ffprobe`-Laufzeit- und Stream-Prüfung, Toleranz max. 3 % / 5 s) -> Größenschutz-Prüfung -> Kopie als `*_tmp_<id>.mkv` aufs NAS -> exakter Byte-Größenvergleich -> erst dann Original löschen und Temp-Datei final umbenennen. Bei jedem Fehler bleibt das Original garantiert unversehrt.

---

## 4. Benutzeroberfläche & Funktionen (KEIN AI-Slop-Design!)
### Strenge Design-Regeln:
- **Optik einer modernen, seriösen Windows-11-Workstation-App** (orientiert an Windows 11 Fluent Design / modernen Profi-Tools wie Linear oder VS Code, NICHT an Marketing-Webseiten).
- **Verboten (Anti-AI-Slop):** Keine lila/pinken Farbverläufe, keine Neon-Glow-Effekte, kein Glassmorphism/Blur-Overload, keine dekorativen Emojis in Überschriften oder Buttons, keine riesigen leeren Kacheln mit unnötigem Whitespace, keine verspielten Animationen.
- **Pflicht:** Klare System-Schriftart (`Segoe UI Variable` / System-UI), `tabular-nums` (feste Ziffernbreite) für alle Zahlen, FPS, Zeiten und Dateigrößen, damit nichts flackert. Ruhige neutrale Grautöne im Dark- und Light-Mode (folgt Windows-Theme) mit genau **einer** dezenten Akzentfarbe (z. B. sachliches Stahlblau) und klaren Statusfarben (Grün = Ersetzt, Gelb = Übersprungen/Behalten, Rot = Fehler).

### Ansichten (schlanke linke Seitenleiste, deutschsprachige UI):
1. **Dashboard:**
   - Kompakte Kopfzeile mit **Start / Pause / Nach aktuellem Job stoppen** und klarer Anzeige, ob der **Testmodus** oder **Ersetzen-Modus** aktiv ist.
   - 4 übersichtliche Kennzahlen-Karten: **Gesamtfortschritt & Restzeit**, **Laufzeit des Auftrags**, **Eingesparter Speicherplatz (GB & %)**, **Aktueller Durchsatz (Gesamt-FPS & Dateien/Std.)**.
   - Kompakte **Hardware-Leiste** (Live-Werte aus Rust): GPU-Encode %, VRAM (z. B. `10,8 / 16,0 GB`), GPU-Temp °C, CPU %, RAM & RAM-Disk Belegung.
   - **Aktive Worker-Liste:** Pro Slot Anzeige von Dateiname, Speicherort-Badge (`RAM` oder `SSD`), Auflösung, ermitteltem CQ-Wert, VMAF/XPSNR-Ziel, aktuellem Schritt (`Voranalyse`, `Vorladen`, `Kodiere`, `Prüfe`, `NAS-Kopie`), Fortschrittsbalken, FPS und Job-Restzeit.
2. **Warteschlange:**
   - Ordner via SMB/UNC hinzufügen, einzelne Dateien/Ordner priorisieren, nach oben/unten verschieben, überspringen oder entfernen.
   - Sortieroptionen (z. B. größte Dateien zuerst, nach Auflösung, alphabetisch) und Such-/Filterfeld.
3. **Verlauf & Statistik:**
   - Durchsuchbare Tabelle aus SQLite: Zeitstempel, Datei, Alt-MB -> Neu-MB, Ersparnis %, ermittelter CQ, VMAF-Wert, Dauer pro Job, Status, Klick auf Fehler-Log.
   - Verwaltung der Merkliste („Übersprungen / Behalten“ – einzelne Einträge oder alle für einen neuen Durchlauf zurücksetzen).
4. **Einstellungen & Updates:**
   - Pfade (RAM-Disk, SSD-Temp, externe Tools `ffmpeg`/`ab-av1` mit automatischer Versionsprüfung und Ein-Klick-Download der neuesten offiziellen Windows-Builds).
   - Qualitäts- & Voranalyse-Einstellungen (VMAF/XPSNR-Schwelle, Mindestersparnis %, Preset `uhq`/`hq`, `aq-strength`, dynamische Worker-Limits pro Auflösung).
   - **GitHub-Update-Sektion:** Aktuelle App-Version anzeigen, „Nach Updates suchen“-Button, automatische Prüfung beim Start, Changelog-Anzeige und Ein-Klick-Update über Tauri Updater.

---

## 5. Umsetzung in klaren Schritten (nicht alles auf einmal generieren)
Gehe strukturiert in Phasen vor und prüfe jede Phase per `cargo check` / Build, bevor du weitermachst:
- **Phase 1:** Projekt-Grundgerüst (Tauri v2 + Rust + Frontend + SQLite-Schema + NSIS-Installer-Konfiguration + GitHub-Actions-Release-Workflow).
- **Phase 2:** Rust-Kern: SMB-Scanner, `ffprobe`-Analyse, `idet`-Interlace-Check, `ab-av1`-Anbindung mit JSON-Parser, sequenzieller NAS-I/O-Lock, RAM-Disk/SSD-Manager und Dry-Run/Safe-Replace-Logik.
- **Phase 3:** Dynamischer Worker-Scheduler mit NVML-Hardware-Monitoring und sauberem Graceful Shutdown (Temp-Aufräumen bei Abbruch).
- **Phase 4:** Die vier kompakten UI-Ansichten (Dashboard, Warteschlange, Verlauf, Einstellungen inkl. GitHub-Updater) strikt nach den Anti-AI-Slop-Regeln.

Erstelle vor dem ersten Code eine kurze Ordnerstruktur-Übersicht und beginne dann sauber mit Phase 1.