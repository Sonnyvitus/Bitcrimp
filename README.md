# Bitcrimp

Intelligenter AV1-Hardware-Transcoder für Windows auf Basis von Tauri 2, NVIDIA NVENC (`av1_nvenc`) und [`ab-av1`](https://github.com/alexheretic/ab-av1).

Bitcrimp analysiert Videodateien gezielt per Stichproben (`ab-av1 crf-search`), wählt automatisch den passenden CQ-Wert für das konfigurierte Qualitätsziel (VMAF/XPSNR) und überspringt Videos, bei denen keine sinnvolle Ersparnis möglich ist.

## Features

- **Hardware-Transcoding mit AV1 NVENC:** 10-Bit-AV1-Kodierung auf NVIDIA-GPUs inklusive automatischer Übernahme von HDR10-/HLG-/BT.2020-Farbraummetadaten.
- **Intelligente Stichproben-Analyse:** Wählbare Suchmodi (`Ausgewogen`, `Schnell`, `Gründlich`) und automatischer Schutz gegen zu kleine oder unrentable Encodes (mit dauerhafter Merkliste).
- **Live-Dashboard & Scheduler:** 5-Schritte-Worker-Ansicht (`1. Holen` → `2. Analyse` → `3. Kodieren` → `4. Prüfen` → `5. NAS`), sekündliche GPU-/VRAM-/CPU-/RAM-Telemetrie und dynamische Worker-Steuerung.
- **RAM-Disk- & NAS-Workflow:** Optionale Auslagerung auf RAM-Disk oder SSD-Fallback, serialisierte NAS-I/O-Sperre und sicheres Ersetzen von Originaldateien.
- **Integrierter Tool-Manager:** Ein-Klick-Download und Entpacken aktueller Windows-Builds von `ab-av1` und `ffmpeg`/`ffprobe` direkt aus der App.
- **Zweisprachige Windows-11-Oberfläche:** Deutsch und Englisch (`DE` / `EN`) umschaltbar, inklusive automatischem Update-Check über GitHub Releases.

## Systemvoraussetzungen

- **Betriebssystem:** Windows 10 oder Windows 11 (64-Bit)
- **GPU:** NVIDIA-Grafikkarte mit AV1-NVENC-Encoder (RTX 40- oder RTX 50-Serie) und aktuellem Treiber
- **Externe Tools:** `ab-av1`, `ffmpeg` und `ffprobe` (können direkt in den Bitcrimp-Einstellungen per Klick heruntergeladen werden)

## Installation

1. Unter [Releases](https://github.com/Sonnyvitus/Bitcrimp/releases/latest) den Windows-Installer (`Bitcrimp_*_x64-setup.exe`) herunterladen.
2. Den Installer ausführen (Installation erfolgt für den aktuellen Benutzer, kein Administrator-Passwort nötig).
3. Beim ersten Start in den **Einstellungen** unter **Tools** bei Bedarf `ab-av1` und `ffmpeg` herunterladen.

### Auto-Updater

Neue Releases werden über GitHub Releases inklusive signierter `latest.json` bereitgestellt. Bitcrimp prüft beim Start auf verfügbare Updates und kann neue Versionen direkt aus der App installieren.

## Entwicklung & Build

Voraussetzungen: Node.js (ab v20.19 / v22.12), Rust-Toolchain (`stable`) und die Tauri-Windows-Voraussetzungen (WebView2, MSVC Build Tools).

```powershell
# Abhängigkeiten installieren
npm install

# Entwicklungsmodus starten
npm run tauri dev

# Frontend bauen
npm run build

# Rust-Tests ausführen
cargo test --manifest-path src-tauri/Cargo.toml

# Windows-NSIS-Installer bauen
npx tauri build --bundles nsis
```

## Haftungsausschluss & Hinweise zu Drittanbietern

- **Nutzung auf eigene Gefahr:** Bitcrimp wird kostenlos „wie besehen“ (*AS IS*) ohne jegliche Gewährleistung oder Haftung für Datenverlust, beschädigte Dateien oder sonstige Schäden bereitgestellt (Details siehe [LICENSE](LICENSE), Abschnitte 7 und 8).
- **Empfehlung vor dem Einsatz:** Nutzen Sie vor dem Aktivieren der Option „Originale ersetzen“ zunächst den standardmäßig aktiven Testmodus (Dry-Run) und legen Sie Backups wichtiger Videodateien an.
- **Externe Tools:** `ab-av1`, `FFmpeg` und `ffprobe` sind nicht im Bitcrimp-Repository oder Installer enthalten. Sie werden erst auf Wunsch des Nutzers direkt von den offiziellen Quellen heruntergeladen und unterliegen den jeweiligen Lizenzen ihrer Autoren.
- **Markenhinweis:** Genannte Produktnamen und Marken (z. B. *Windows*, *NVIDIA*, *NVENC*) sind Eigentum der jeweiligen Rechteinhaber; es besteht keine Verbindung oder offizielle Partnerschaft.

## Lizenz

Dieses Projekt steht unter der [Apache-2.0-Lizenz](LICENSE).
