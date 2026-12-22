<div align="center">

<img src="assets/icons/128x128.png" alt="Bitcrimp Logo" width="96" height="96" />

# Bitcrimp

🇬🇧 [English](README.md) · 🇩🇪 **Deutsch**

**Intelligenter Video-Transcoder für Windows — maximale Platzersparnis bei geprüfter Bildqualität.**

[![Latest Release](https://img.shields.io/github/v/release/Sonnyvitus/Bitcrimp?style=for-the-badge&color=2563eb&label=Release)](https://github.com/Sonnyvitus/Bitcrimp/releases/latest)
[![License](https://img.shields.io/badge/License-Apache--2.0-16a34a?style=for-the-badge)](LICENSE)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0ea5e9?style=for-the-badge&logo=windows)](https://github.com/Sonnyvitus/Bitcrimp/releases/latest)
[![Stack](https://img.shields.io/badge/100%25%20Rust-Iced%200.14%20(wgpu)-f59e0b?style=for-the-badge&logo=rust)](https://iced.rs/)

[![Codecs](https://img.shields.io/badge/Codecs-AV1%20%C2%B7%20HEVC%20%C2%B7%20H.264-6366f1?style=flat-square)](#hardware--codec-matrix)
[![Backends](https://img.shields.io/badge/Hardware-NVIDIA%20NVENC%20%C2%B7%20Intel%20QSV%20%C2%B7%20AMD%20AMF%20%C2%B7%20CPU-10b981?style=flat-square)](#hardware--codec-matrix)
[![Quality](https://img.shields.io/badge/Qualit%C3%A4t-VMAF%20%2F%20XPSNR%20Zielsuche-ec4899?style=flat-square)](#warum-bitcrimp)

[Installation](#-installation--schnellstart) · [Hardware & Codecs](#hardware--codec-matrix) · [Ablauf](#%EF%B8%8F-so-arbeitet-bitcrimp) · [Features](#-features) · [Entwicklung](#%EF%B8%8F-entwicklung--build)

</div>

<img width="1360" alt="Bitcrimp Übersicht" src="assets/screenshots/overview.png" />

---

## 🎯 Warum Bitcrimp?

Klassische Transcoder nutzen oft einen festen CQ-/CRF-Wert — manche Filme werden dadurch unnötig groß, andere verlieren sichtbar Details. **Bitcrimp** dreht den Spieß um:

- **Qualität zuerst:** [`ab-av1`](https://github.com/alexheretic/ab-av1) prüft per kurzer Stichproben-Suche (`crf-search`) automatisch den sparsamsten CQ-/CRF-Wert, der dein gewünschtes **VMAF**- oder **XPSNR**-Qualitätsziel noch hält.
- **Originale schützen:** Lohnt sich ein Encode nicht (z. B. weniger als 12 % Ersparnis oder größere Datei), bricht Bitcrimp nach der Voranalyse sofort ab und merkt sich die Datei auf der Merkliste.
- **Universelle Hardware:** Ob **NVIDIA**, **Intel**, **AMD** oder reine **CPU** — im Modus *Automatisch* erkennt Bitcrimp per kurzem Hardware-Check selbst, welcher Encoder auf deinem PC funktioniert, und wählt den schnellsten passenden Pfad.

> [!TIP]
> **Sicher starten im Testmodus:** Ab Werk ist der **Testmodus (Dry-Run)** aktiv. Dabei bleiben alle Originaldateien unangetastet; neue Dateien landen zunächst als `.<codec>.<format>` (z. B. `.av1.mkv` oder `.hevc.mp4`) daneben oder in einem separaten Testordner.

---

## <a id="hardware--codec-matrix"></a>🖥️ Hardware- & Codec-Matrix

Wähle deinen gewünschten Ziel-Codec (`AV1`, `HEVC`, `H.264`) und überlasse die Hardware-Auswahl auf Wunsch der Automatik (**NVENC → Intel QSV → AMD AMF → CPU**):

| Hardware / Backend | AV1 | HEVC (H.265) | H.264 (AVC) | Typische Presets & Extras |
|---|---|---|---|---|
| **NVIDIA (NVENC)** | `av1_nvenc` *(RTX 40/50)* | `hevc_nvenc` *(GTX 10+ / RTX)* | `h264_nvenc` | `p7`/`p6`, `tune=uhq`/`hq`, `multipass=fullres`, `spatial-aq`, `rc-lookahead=32` |
| **Intel (Quick Sync / Arc)** | `av1_qsv` *(Arc / Core Ultra)* | `hevc_qsv` | `h264_qsv` | `slow`/`medium`, `extbrc=1`, `look_ahead_depth=32` |
| **AMD (AMF / Radeon)** | `av1_amf` *(RX 7000+)* | `hevc_amf` | `h264_amf` | `quality`/`balanced`, 10-Bit für AV1 & HEVC |
| **CPU (Software)** | `libsvtav1` | `libx265` | `libx264` | Läuft auf jedem PC (`4`/`6` bzw. `slow`/`medium`, gedrosselter Worker-Schutz) |

- **10-Bit & HDR-Erhalt:** Bei `AV1` und `HEVC` wird automatisch mit `yuv420p10le` kodiert; erkannte HDR10-, HLG- und BT.2020-Metadaten bleiben auf Wunsch erhalten.
- **MKV oder MP4:** Wähle zwischen `MKV` (Standard, für alle Ton- & Untertitelspuren) und `MP4` (maximale Geräte-Kompatibilität inkl. `faststart`, `hvc1`-Tag bei HEVC und sicherer Untertitel-Konvertierung).
- **Kein NVIDIA AV1 nötig:** Wer z. B. eine ältere GTX/RTX-Karte ohne AV1-NVENC besitzt, wählt einfach **HEVC** mit Hardware-Beschleunigung oder **AV1 per CPU (`libsvtav1`)**.

---

## ⚙️ So arbeitet Bitcrimp

```mermaid
flowchart LR
    A["1. Schnell-Scan<br/>(Ordner / NAS)"] --> B["2. Just-in-Time ffprobe<br/>& SSD-/RAM-Cache-Staging"]
    B --> C["3. Container-Fix<br/>(Cover & Legacy-Remux)"]
    C --> D["4. idet + ab-av1<br/>Stichproben-Suche"]
    D -->|Ersparnis zu gering| S["Merkliste<br/>(Original geschützt)"]
    D -->|Optimaler CQ/CRF| E["5. GPU/CPU-Encode<br/>+ Smart Audio + HDR"]
    E --> F["6. Verifizierung<br/>(Laufzeit, Videoende, Größe)"]
    F --> G["Dry-Run oder<br/>Safe-Replace aufs NAS"]
```

---

## ✨ Features

| Bereich | Highlights |
|---|---|
| **Intelligente Automatik** | Stichproben-Analyse (`Ausgewogen`, `Schnell`, `Gründlich`) in Viertelstufen, **Schutz für einzelne schwache Szenen**, automatisches Deinterlacing (`idet` → `bwdif` unter 4K), Smart Audio (`Auto` → Opus/Passthrough), **optionaler Sprachfilter** für Tonspuren & Untertitel und `aresample=async=1` gegen fehlerhafte Audio-Timestamps. |
| **Container- & Fehler-Schutz** | Entfernt eingebettete Vorschaubilder (`attached_pic`) und packt Legacy-Container (`.wmv`, `.asf`, `.avi`, `.flv`, `.mpg`, `.mpeg`, `.vob`) vor `ab-av1` verlustfrei nach MKV um. |
| **Live-Dashboard** | GPU-beschleunigte Live-Graphen (2-Minuten-Verlauf für FPS / GPU / CPU / VRAM & Ersparnis je Tag, Woche, Monat oder Video), 5-Schritte-Worker-Leiste, Hardware-Gauges und dynamisches Worker-Limit. |
| **SSD-schonender RAM-Workflow** | „Sample-First“-Qualitätsmessung direkt im System-RAM (0 SSD-Writes für verworfene Tests & übersprungene Videos), dynamischer RAM-Quellpuffer (hält ≥ 8 GiB frei), automatischer SSD-Fallback mit Single-Pass-Remux, VRAM- & RAM-Schutz für Worker, serialisierte NAS-I/O-Sperre und Byte-genaue Prüfung vor dem Ersetzen. |
| **Warteschlange & Verlauf** | Drag-&-Drop-Ordnerscan ohne Wartezeit, **dauerhafte intelligente Ordner-Überwachung** (Intervall 5/15/30/60 Min., Start-Check, optionaler Auto-Start, automatisches Überspringen bereits verarbeiteter & frisch geschriebener Videos), durchsuch-/sortierbarer Verlauf mit Log-Anzeige, Explorer-Sprung und **Neustart fehlgeschlagener Videos** direkt aus dem Verlauf. |
| **Tool-Manager & Updates** | Ein-Klick-Download von `ab-av1` und `ffmpeg`/`ffprobe`, umschaltbare Oberfläche (**DE / EN**, System-Hell/Dunkel), In-App-Changelog und nativer GitHub-Auto-Updater mit SHA-256-Prüfung. |

---

## 🚀 Installation & Schnellstart

### Systemvoraussetzungen

- **Betriebssystem:** Windows 10 oder Windows 11 (64-Bit)
- **Hardware:** NVIDIA-, Intel- oder AMD-GPU (oder beliebige CPU für Software-Encoding)
- **Medien-Tools:** `ab-av1`, `ffmpeg` und `ffprobe` (direkt in den Einstellungen per Klick ladbar)

### Einrichtung in 3 Schritten

1. Unter [**Releases**](https://github.com/Sonnyvitus/Bitcrimp/releases/latest) den Installer `Bitcrimp_*_x64-setup.exe` herunterladen und ausführen (Benutzerinstallation ohne Admin-Passwort).
2. In den **Einstellungen** unter **Externe Medien-Tools** bei Bedarf `ab-av1` und `FFmpeg` herunterladen und per **Hardware neu prüfen** die erkannten Encoder ansehen.
3. Ziel-Codec (Standard: `AV1`), Zielformat (`MKV`/`MP4`) sowie Backend (`Automatisch`) prüfen, Medienordner zur Warteschlange hinzufügen und zunächst im **Testmodus** starten.

> [!NOTE]
> **Auto-Updater:** Neue Versionen erscheinen über GitHub Releases inklusive `latest.json` und SHA-256-Prüfsumme. Bitcrimp prüft beim Start auf Updates und installiert sie auf Wunsch direkt aus der App.

---

## 🛠️ Entwicklung & Build

<details>
<summary>Befehle für lokale Entwicklung, Tests und NSIS-Installer anzeigen</summary>

Voraussetzungen: **Rust-Toolchain** (`stable`, MSVC-Target unter Windows) — kein Node.js und kein WebView2 nötig. Optional für den Installer: **NSIS** (`makensis`).

```powershell
# Rust-Unit-Tests ausführen
cargo test

# Debug-Version starten
cargo run

# Optimiertes natives Release-Binary bauen
cargo build --release

# Windows-NSIS-Installer bauen (erfordert makensis)
makensis /DVERSION=1.2.1 installer/bitcrimp.nsi
```

</details>

---

## ⚖️ Haftungsausschluss & Hinweise zu Drittanbietern

- **Nutzung auf eigene Gefahr:** Bitcrimp wird kostenlos „wie besehen“ (*AS IS*) ohne jegliche Gewährleistung oder Haftung für Datenverlust, beschädigte Dateien oder sonstige Schäden bereitgestellt (Details siehe [LICENSE](LICENSE), Abschnitte 7 und 8).
- **Empfehlung vor dem Einsatz:** Nutzen Sie vor dem Aktivieren der Option „Originale ersetzen“ zunächst den standardmäßig aktiven Testmodus (Dry-Run) und legen Sie Backups wichtiger Videodateien an.
- **Externe Tools:** `ab-av1`, `FFmpeg` und `ffprobe` sind nicht im Bitcrimp-Repository oder Installer enthalten. Sie werden erst auf Wunsch des Nutzers direkt von den offiziellen Quellen heruntergeladen und unterliegen den jeweiligen Lizenzen ihrer Autoren.
- **Markenhinweis:** Genannte Produktnamen und Marken (z. B. *Windows*, *NVIDIA*, *NVENC*, *Intel*, *Quick Sync*, *AMD*, *Radeon*) sind Eigentum der jeweiligen Rechteinhaber; es besteht keine Verbindung oder offizielle Partnerschaft.

## 📄 Lizenz

Dieses Projekt steht unter der [Apache-2.0-Lizenz](LICENSE).
