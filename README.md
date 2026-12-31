<div align="center">

<img src="assets/icons/128x128.png" alt="Bitcrimp Logo" width="96" height="96" />

# Bitcrimp

🇬🇧 **English** · 🇩🇪 [Deutsch](README.de.md)

**Smart video transcoder for Windows — maximum space savings with verified visual quality.**

[![Latest Release](https://img.shields.io/github/v/release/Sonnyvitus/Bitcrimp?style=for-the-badge&color=2563eb&label=Release)](https://github.com/Sonnyvitus/Bitcrimp/releases/latest)
[![License](https://img.shields.io/badge/License-Apache--2.0-16a34a?style=for-the-badge)](LICENSE)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0ea5e9?style=for-the-badge&logo=windows)](https://github.com/Sonnyvitus/Bitcrimp/releases/latest)
[![Stack](https://img.shields.io/badge/100%25%20Rust-Iced%200.14%20(wgpu)-f59e0b?style=for-the-badge&logo=rust)](https://iced.rs/)

[![Codecs](https://img.shields.io/badge/Codecs-AV1%20%C2%B7%20HEVC%20%C2%B7%20H.264-6366f1?style=flat-square)](#hardware--codec-matrix)
[![Backends](https://img.shields.io/badge/Hardware-NVIDIA%20NVENC%20%C2%B7%20Intel%20QSV%20%C2%B7%20AMD%20AMF%20%C2%B7%20CPU-10b981?style=flat-square)](#hardware--codec-matrix)
[![Quality](https://img.shields.io/badge/Quality-VMAF%20%2F%20XPSNR%20Target%20Search-ec4899?style=flat-square)](#why-bitcrimp)

[Installation](#-installation--quick-start) · [Hardware & Codecs](#hardware--codec-matrix) · [Workflow](#%EF%B8%8F-how-bitcrimp-works) · [Features](#-features) · [Development](#%EF%B8%8F-development--build)

</div>

---

## 🎯 Why Bitcrimp?

Traditional transcoders often rely on a fixed CQ/CRF value — some videos end up unnecessarily large, while others visibly lose detail. **Bitcrimp** flips that approach:

- **Quality first:** [`ab-av1`](https://github.com/alexheretic/ab-av1) runs a fast sample search (`crf-search`) per video to automatically find the most efficient CQ/CRF value that still meets your **VMAF** or **XPSNR** target.
- **Original protection:** If re-encoding is not worthwhile (e.g., less than 12% space savings or a larger output), Bitcrimp aborts immediately after pre-analysis and records the file on its skip list.
- **Universal hardware:** Whether **NVIDIA**, **Intel**, **AMD**, or **CPU** — in *Automatic* mode, Bitcrimp probes your system with a quick hardware check and selects the fastest working encoder.

> [!TIP]
> **Start safely in Dry-Run mode:** **Dry-Run Mode** is enabled by default. All original files remain untouched; newly encoded files are saved alongside as `.<codec>.<format>` (e.g., `.av1.mkv` or `.hevc.mp4`) or into a separate test output folder.

<img width="2357" height="1515" alt="Screenshot Bitcrimp 2026-12-12 145119" src="https://github.com/user-attachments/assets/6b35121f-1b18-4b9b-a016-cc22769ffb5a" />

---

## <a id="hardware--codec-matrix"></a>🖥️ Hardware & Codec Matrix

Pick your preferred target codec (`AV1`, `HEVC`, `H.264`) and let Bitcrimp auto-select the best backend (**NVENC → Intel QSV → AMD AMF → CPU**):

| Hardware / Backend | AV1 | HEVC (H.265) | H.264 (AVC) | Presets & Extras |
|---|---|---|---|---|
| **NVIDIA (NVENC)** | `av1_nvenc` *(RTX 40/50)* | `hevc_nvenc` *(GTX 10+ / RTX)* | `h264_nvenc` | AV1: `p4`/`p6`, `tune=uhq`/`hq`; HEVC/H.264: `p7`/`p6`, `multipass=fullres`; all: `spatial-aq`, `rc-lookahead=32` |
| **Intel (Quick Sync / Arc)** | `av1_qsv` *(Arc / Core Ultra)* | `hevc_qsv` | `h264_qsv` | `slow`/`medium`, `extbrc=1`, `look_ahead_depth=32` |
| **AMD (AMF / Radeon)** | `av1_amf` *(RX 7000+)* | `hevc_amf` | `h264_amf` | `quality`/`balanced`, 10-bit for AV1 & HEVC |
| **CPU (Software)** | `libsvtav1` | `libx265` | `libx264` | Works on any PC (`4`/`6` or `slow`/`medium`, capped worker concurrency) |

- **10-bit & HDR preservation:** `AV1` and `HEVC` encode in `yuv420p10le` automatically, preserving detected HDR10, HLG, and BT.2020 color metadata.
- **MKV or MP4:** Choose between `MKV` (default, keeps all audio & subtitle formats) and `MP4` (maximum device compatibility with `movflags=+faststart`, `hvc1` tag for HEVC, and safe subtitle conversion).
- **No NVIDIA AV1 GPU required:** If you have an older GTX/RTX card without AV1 NVENC, simply choose hardware-accelerated **HEVC** or software **AV1 (`libsvtav1`)**.

---

## ⚙️ How Bitcrimp Works

```mermaid
flowchart LR
    A["1. Fast Scan<br/>(Local / NAS)"] --> B["2. Just-in-Time ffprobe<br/>& SSD / RAM-Cache Staging"]
    B --> C["3. Container Cleanup<br/>(Cover & Legacy Remux)"]
    C --> D["4. idet + ab-av1<br/>Sample Search"]
    D -->|Insufficient savings| S["Skip List<br/>(Original Protected)"]
    D -->|Optimal CQ/CRF| E["5. GPU/CPU Encode<br/>+ Smart Audio + HDR"]
    E --> F["6. Verification<br/>(Duration, End of Video, Size)"]
    F --> G["Dry-Run Output or<br/>Safe-Replace on NAS"]
```

---

## ✨ Features

| Area | Highlights |
|---|---|
| **Smart Automation** | Accelerated sample search (`Balanced`, `Fast`, `Thorough`) in quarter CQ steps, **protection for single weak scenes**, automatic deinterlacing (`idet` → `bwdif` below 4K), Smart Audio (`Auto` → Opus/Passthrough), **optional audio & subtitle language filters**, and `aresample=async=1` against broken audio timestamps. |
| **Container & Error Guard** | Strips embedded cover images (`attached_pic`) and losslessly remuxes legacy containers (`.wmv`, `.asf`, `.avi`, `.flv`, `.mpg`, `.mpeg`, `.vob`) to MKV before `ab-av1`. |
| **Live Dashboard** | GPU-accelerated live charts (2-min FPS / GPU / CPU / VRAM timeline & per-video savings chart with hover tooltips), 5-step worker progress bar, per-second hardware gauges, and dynamic worker limits. |
| **SSD-Friendly RAM Workflow** | Sample-first quality search directly in system RAM (0 SSD writes for discarded tests & skipped videos), dynamic RAM source buffering (keeping ≥ 8 GiB free), automatic SSD fallback with single-pass remux, VRAM & RAM worker guards, serialized NAS I/O lock, and exact byte-size verification before replacing originals. |
| **Queue & History** | Instant drag-and-drop folder scanning, **permanent smart folder watching** (5/15/30/60 min schedule, startup check, optional auto-start, automatic skipping of already processed & freshly written files), searchable/sortable history with log viewer, Windows Explorer reveal, and **one-click retry for failed videos** directly from History. |
| **Tool Manager & Updates** | One-click download of `ab-av1` and `ffmpeg`/`ffprobe`, bilingual UI (**EN / DE**, system light/dark theme), in-app changelog modal, and native GitHub auto-updater with SHA-256 verification. |

---

## 🚀 Installation & Quick Start

### System Requirements

- **OS:** Windows 10 or Windows 11 (64-bit)
- **Hardware:** NVIDIA, Intel, or AMD GPU (or any CPU for software encoding)
- **Media Tools:** `ab-av1`, `ffmpeg`, and `ffprobe` (can be downloaded inside Settings with one click)

### Setup in 3 Steps

1. Download and run `Bitcrimp_*_x64-setup.exe` from [**Releases**](https://github.com/Sonnyvitus/Bitcrimp/releases/latest) (per-user installer, no admin password required).
2. Open **Settings → External Media Tools** to download `ab-av1` and `FFmpeg` if needed, then click **Re-check Hardware** to see all detected encoders.
3. Verify target codec (default: `AV1`), output format (`MKV`/`MP4`), and backend (`Automatic`), add a media folder to the queue, and start in **Dry-Run Mode** first.

> [!NOTE]
> **Auto-Updater:** New releases are published via GitHub Releases with `latest.json` manifests and SHA-256 verification. Bitcrimp checks for updates on startup and can install them directly from the app.

---

## 🛠️ Development & Build

<details>
<summary>Show commands for local development, tests, and NSIS installer build</summary>

Requirements: **Rust toolchain** (`stable`, MSVC target on Windows) — no Node.js or WebView2 required. Optional for installer builds: **NSIS** (`makensis`).

```powershell
# Run all unit tests
cargo test

# Start debug build
cargo run

# Build optimized native Windows release binary
cargo build --release

# Build NSIS installer (requires makensis)
makensis /DVERSION=1.2.1 installer/bitcrimp.nsi
```

</details>

---

## ⚖️ Disclaimer & Third-Party Notice

- **Use at your own risk:** Bitcrimp is provided free of charge *"AS IS"* without any warranty or liability for data loss, corrupted files, or other damages (see [LICENSE](LICENSE), Sections 7 and 8).
- **Recommendation before use:** Keep the default Dry-Run mode enabled when testing and maintain backups of important video files before enabling "Replace originals".
- **External tools:** `ab-av1`, `FFmpeg`, and `ffprobe` are not bundled in this repository or installer. They are only downloaded from their official sources at the user's request and remain subject to their respective licenses.
- **Trademarks:** Product names and trademarks mentioned (e.g., *Windows*, *NVIDIA*, *NVENC*, *Intel*, *Quick Sync*, *AMD*, *Radeon*) belong to their respective owners; no affiliation or endorsement is implied.

## 📄 License

Licensed under the [Apache-2.0 License](LICENSE).
