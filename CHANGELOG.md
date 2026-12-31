# Changelog

All notable changes to **Bitcrimp** at a glance.

## [Unreleased]

## [1.7.5] – 2026-12-31

> "Reveal in Explorer" now takes you to the video, even when its path is very long.

### 🐛 Fixed
- **Reveal in Explorer:** For videos with a very long path (260 characters or more), only the Explorer start page opened. Now the right folder opens and the video is selected.
- **Folders with a comma in the name:** These now open reliably as well.

## [1.7.4] – 2026-12-31

> AV1 encoding on NVIDIA cards is about 2.5 times as fast, with practically the same quality and file size.

### 🔧 Improved
- **Much faster AV1 (NVIDIA, UHQ profile):** In a test with 4 real videos on an RTX 5080, 4K went from 63 to 156 frames per second and 1080p from 252 to 627. At the same quality target, files were between 3% smaller and 3% larger.
- **Faster HQ profile (NVIDIA, AV1):** It now also encodes in a single pass, so it stays the faster choice.

## [1.7.3] – 2026-12-22

> Incomplete videos are recognized within seconds, and files that are already gone no longer show up as errors.

### 🔧 Improved
- **Incomplete downloads:** Before encoding, Bitcrimp now checks a few spots in the file. If large pieces are missing, it stops right away and says so, instead of failing after many minutes.
- **Clear message for damaged video:** If the picture data cannot be read, the history now says so in plain words. The technical details are below.

### 🐛 Fixed
- **Files that are gone:** Videos that were deleted or renamed after being queued now leave the queue quietly. They used to be listed as failed.
- **Pointless second attempt:** If the picture is damaged as well as the sound, Bitcrimp no longer encodes the video a second time.

## [1.7.2] – 2026-12-22

> Videos finish noticeably faster and far less is written to the SSD, with the same quality.

### 🔧 Improved
- **Faster quality search:** The graphics card already encodes the next sample while the current one is measured, decodes the frames for the measurement (NVIDIA), and the search needs fewer attempts. In a test with 5 real videos it took 40% less time and picked exactly the same settings.
- **Faster film grain:** Up to four spots are measured at the same time. In the test this took less than half the time, with the same grain.
- **Less written to the SSD:** The large clips for measuring film grain now stay in memory. They only go to the drive if memory is low.
- **Earlier stop:** If a video is already too large before it reaches the quality target, the search ends right away. More quality would only make it larger.

## [1.7.1] – 2026-12-22

> The familiar look is back. The smaller files, the protection for weak scenes and all fixes from 1.7.0 stay.

### 🔧 Improved
- **Previous design restored:** The black and green redesign from 1.7.0 is gone. All pages look and work as they did in 1.6.3.
- **Kept from 1.7.0:** Finer quality steps, protection for weak scenes, and the fixes for dropped files, retries, unsaved settings and disc folders.
- **Invalid numbers:** If a settings field does not contain a valid number, saving now stops with a message.

## [1.7.0] – 2026-12-22

> A completely new look, slightly smaller files at the same quality target, and protection for single weak scenes.

### ✨ Added
- **New design:** Black with bright green, plus a matching light mode. Every page was rebuilt: slim navigation, larger numbers, calmer tables.
- **New overview:** Shows what is running, what comes next, what was finished last, and how much space you save per day, week or month.
- **Finer quality steps:** With the "Balanced" and "Thorough" sample search, Bitcrimp now also tries quarter steps (for example CQ 31.5). In a test with 12 real videos, files were 3 to 4% smaller on average and still met the quality target.
- **Protect weak scenes:** The quality target is an average, so a single scene can look much worse. If one drops far below the target, Bitcrimp encodes the video at a slightly higher quality. On by default, can be turned off in the settings.

### 🔧 Improved
- **Settings:** One line per option with a short explanation. A bar at the bottom shows unsaved changes, with "Save" and "Discard".
- **Workflow page:** Explains in six short steps what happens to a video, using your current settings.
- **Narrow windows:** Cards and tables adapt to the window width.
- **Simpler wording:** Dialogs, buttons and hints are shorter and avoid technical terms.
- **Stereo note:** The small audio mode now says that 5.1 and 7.1 are turned into stereo.

### 🐛 Fixed
- **Dropping a single file:** Dragging one video into the window queued its whole folder. Now only that video is added.
- **Replace mode looked harmless:** It was shown in green although it deletes originals. It is now marked in orange.
- **Retrying a failed video:** Started the whole queue as well. If other videos are waiting, it is now only added to the queue.
- **Unsaved settings:** Switching the language discarded them. They are now kept.
- **DVD and Blu-ray folders:** Files deep inside such a folder were not recognized as part of a disc. They are now always left alone.
- **Invalid numbers:** A wrong entry in the settings was silently ignored. It is now pointed out.
- **Scroll position:** A new page now always starts at the top.
- **Wrong sample count:** The settings promised 6 to 8 samples, but it is 3 to 8.

## [1.6.3] – 2026-12-22

> A safety release: replacing originals is now much stricter, and quality is measured more accurately.

### ✨ Added
- **Interrupted replace recovers itself:** If the PC or the network fails in the middle of replacing, Bitcrimp finds the original and gives it back its name.
- **End-of-video check:** Before the original goes, Bitcrimp makes sure the new file really reaches the end of the source and has all audio tracks.
- **Dolby Vision is skipped:** Encoding would drop the Dolby Vision data and could cause wrong colors. These videos stay untouched and go to the skip list.

### 🔧 Improved
- **Safer order:** The original is deleted only after the new file is in place under its final name and has the right size.
- **Honest labels:** "Byte check" is now called "size check", because sizes are compared, not contents. The quality model is shown correctly as VMAF v0.6.1.

### 🐛 Fixed
- **Files with the same name:** Converting `Movie.mp4` could overwrite a different `Movie.mkv` that was added after the scan. Bitcrimp now stops and keeps both. Dry-Run no longer overwrites existing files either.
- **Source changed while encoding:** If another program swaps the file in the meantime, the new version is kept and the outdated encode is discarded.
- **Read errors on network drives:** An aborted read could go unnoticed and produce a slightly shorter video. It is now detected.
- **Clean up temp folders:** No longer deletes the folders of running jobs.
- **Subtitle fonts:** Fonts embedded in MKV files are kept. Film grain is skipped for these files.
- **Quality measured too high:** Affected the "Balanced" and "Fast" (4K) search speeds and portrait videos. Files may turn out slightly larger, but now meet the quality target.
- **Missing frames:** A single missing frame no longer ruins the quality score.

## [1.6.2] – 2026-12-20

> Broken video files are now reported as what they are, and Bitcrimp can optionally clean them up.

### ✨ Added
- **Optional: delete corrupt videos** (Settings → Operation Mode & Data Safety, **off by default**, asks for confirmation). Files that cannot be played are deleted permanently, but only after a fresh double check:

  | Check | Protects against |
  |---|---|
  | ffprobe **and** ffmpeg must both fail with a clear corruption sign | false alarms |
  | Drive reachable, no access error | a flaky NAS being mistaken for a broken file |
  | File older than 24 hours, unchanged during the check | downloads or copies still in progress |
  | Not in Dry-Run mode | Dry-Run stays a promise: nothing is deleted |

  Every deletion is logged in the history as **"Corrupt – deleted"** with path and reason. Network shares have no recycle bin, so deleted files are really gone.

### 🐛 Fixed
- **"Internal error" for broken files:** Files that ffprobe cannot read because the file itself is damaged (missing MP4 index "moov atom not found", broken Matroska header, file cut off) are now reported as **"Corrupt video file"**. Drive and access problems ("No such file", "Permission denied", "Input/output error") still count as errors of their own, so a flaky NAS is never mistaken for a broken file.
- **Hint for empty files:** If the start of such a file contains only zero bytes, the message adds that it is most likely an aborted download or an incomplete copy. Re-downloading or copying the file again is the only fix.

## [1.6.1] – 2026-12-20

> Fewer failures with old and damaged videos: Bitcrimp now copes with broken timestamps, broken audio and wrong duration values, regardless of codec or container.

### 🐛 Fixed
- **“Non-monotonic DTS” abort:** If a file had individual frames with duplicate or backward-running timestamps, encoding aborted just before the end. These frames (usually 1–3) are now dropped, all others are kept. Affected old AVI, MPG and MP4 files.
- **Audio repair did not kick in:** Some audio errors went undetected because ffmpeg reported them with a different error code. Now every error message from an audio decoder counts, regardless of codec.
- **Audio repair failed itself:** Broken audio that fakes a different audio format mid-movie also made the repair abort. Such spots are now skipped. If the repair still fails, Bitcrimp reports the real reason instead of retrying the broken audio a second time.
- **Wrong duration mismatch:** If a file reported a nonsensical duration (e.g. 122 hours for 21 minutes of video), the check failed. In such cases the video length now counts.
- **Overlong audio:** If a broken audio track ran hours past the video, it is now trimmed to the video length. The video stays complete.

| Errors before | Cause | Now |
|---|---|---|
| 13 | broken timestamps | runs through |
| 2 | audio error not detected / repair aborted | gets repaired |
| 2 | wrong or overlong duration | runs through |

Tip: With **History & Stats** → **Retry Failed** you can retry the videos that failed so far.

## [1.6.0] – 2026-12-20

> History & Stats redesigned: clickable counters, the full history to page through and two separate space counters. Film grain measurement is more accurate and skips poor SD sources.

### ✨ Added
- **Clickable counters:** “Replaced”, “Dry-Run”, “Skipped” and “Failed” are now buttons. One click shows only those videos, a second click shows all again.
- **Full history:** Previously only the last 300 entries were visible. Now the complete history can be paged through.
- **Since app start or total:** A toggle shows either only the videos since Bitcrimp started or the entire history.
- **Two space counters, clearable separately:**

  | Counter | counts | clear |
  |---|---|---|
  | Saved since app start | restarts at every launch | one click, no confirmation |
  | Saved since installation | permanent, even after “Clear History” | with confirmation; afterwards it is called “since *date*” |

### 🔧 Improved
- **More accurate film grain measurement:** Instead of 2 spots, Bitcrimp measures at 2–8 spots of 2 s each depending on length, evenly distributed and excluding intro and credits. Scenes count by their length. Grain is only recorded if at least half of the measured time shows grain; dark scenes without measurable grain no longer pull the strength down. At least half of the measuring spots must be usable, and one broken spot no longer aborts the measurement. The measurement takes a little longer as a result.
- **No film grain for poor sources:** For very low resolution (below 640×360) and heavily compressed videos, the measurement would mistake block artifacts and compression noise for grain. Bitcrimp therefore checks the bitrate per pixel, converted to the codec's efficiency:

  | Source | Grain only from (H.264 scale) | Example without grain |
  |---|---|---|
  | SD (below 1280×720) | 0.15 bits per pixel | Xvid rip 640×480 at 1 Mbit/s |
  | HD and 4K | 0.05 bits per pixel | 1080p H.264 at 1.5 Mbit/s |

  SD with unknown bitrate gets no grain to be safe. The log then says “Source quality too low”.
- **Clear Skip List:** The button is now named this (previously “Reset All”), the per-entry button is named “Remove”. The confirmation prompts state the number of entries.

### 🐛 Fixed
- **Wrong numbers in history:** The counters at the top only counted the last 300 loaded entries, not the whole history.
- **Misleading empty message:** If a filter or search found nothing, it said “No history entries yet”. Now: “No entries for this selection”.
- **Consistent names:** The dashboard names the total counter like the history (“Saved since installation”), and “Session” became “Done since start”.

## [1.5.12] – 2026-12-19

> New switch “Restore film grain”: skin and fine textures look almost like the original.

### ✨ Added
- **Restore film grain:** NVENC smooths away fine grain and skin texture. With the new switch in the settings, Bitcrimp measures after the encode, on two short excerpts, how much grain is missing compared to the original and writes it into the file as an AV1 grain description. The player applies the grain again during playback; the image data stays unchanged.

  | | |
  |---|---|
  | Size | approx. +1–2 % (luma grain only) |
  | Time | approx. 20 s per 1080p video, a few seconds for SD |
  | Default | off |
  | Excluded | HDR and interlaced videos |

  For this, Bitcrimp downloads the grav1synth tool (~95 MB) once when you enable it. If anything goes wrong with the grain, the encode simply stays without grain.

## [1.5.11] – 2026-12-19

> Encodes now show colors like the original: skin no longer looks paler.

### 🐛 Fixed
- **Paler colors in the encode:** Many videos carry no color information. The player had to guess how to convert the colors and did so differently for AV1 than for the original (H.264). Skin looked paler as a result, even though the image data was identical. Every encode now gets complete color information: the source's, with missing values filled in by resolution.

  | Source without info | Color info in encode |
  |---|---|
  | HD (720p and up) | BT.709 |
  | SD, PAL (576 lines) | BT.601 (PAL) |
  | other SD | BT.601 (NTSC) |

  The info is only written as metadata, the image data stays unchanged. No extra space, no quality change.

## [1.5.10] – 2026-12-19

> Long file names and paths stay inside their column, even when the window is small.

### 🐛 Fixed
- **Overlapping file names in a small window:** Long paths without spaces overflowed their column into the neighboring columns in History and Queue. File names now wrap mid-word if necessary. The second line only shows the folder, single-line and cut off at the column edge (the full path is in the tooltip). On the dashboard, long file names no longer squeeze the values on the right.

## [1.5.9] – 2026-12-19

> New default for the quality target: VMAF 95 instead of 95.5.

### 🔧 Improved
- **VMAF target 95 as default:** Like ab-av1. Files become about 9 % smaller than with 95.5, with practically no visible difference from the original. Existing settings stay unchanged. The hint in the settings now names 95 and 94 as sensible values.

## [1.5.8] – 2026-12-19

> Audio never gets larger than in the original, and the “would be larger” prediction calculates audio exactly like the real encode.

### 🔧 Improved
- **Smarter automatic audio:** Opus never gets more bitrate than the original. Previously stereo was always encoded at 112 kbit/s, even if the original only had 64 kbit/s, which made the file larger.

  | Original audio | before | now |
  |---|---|---|
  | WMA 64k stereo | Opus 112k | Opus 64k |
  | WMA 32k mono | Opus 64k | Opus 32k |
  | MP3 up to 128k stereo | Opus 112k | copied 1:1, lossless |
  | AC3/DTS stereo, AAC above 128k | Opus 112k | Opus 112k |

- **Buffer for borderline cases:** The prediction from a few samples can be off by up to 17 %. So a video is only skipped up front if the prediction is more than 10 percentage points below the minimum savings. Borderline cases are encoded, then the exact check with the real minimum decides.

### 🐛 Fixed
- **Audio estimate of the prediction:** The “would be larger” prediction calculated audio with its own rule, e.g. mono always at 112 kbit/s. For small old videos this made it 10–14 % too high. Now prediction and encode use the same rule.

## [1.5.7] – 2026-12-19

> Old SD videos are judged fairly again and no longer lose frames when encoding.

### 🐛 Fixed
- **Lost frames in old WMV/ASF files:** If a file reports a wrong frame rate (e.g. 29 instead of 29.97), ffmpeg dropped frames in the finished video to match the reported rate. Measured on one max-hardcore file: 550 of 17,303 frames (3 %). Now every frame is taken over 1:1, as ab-av1 has always done.
- **Nonsensical VMAF values around 15:** The same cause shifted the encode and the original against each other in the pre-analysis. Such videos counted as “VMAF unreachable” although the quality was fine.

### 🔧 Improved
- **SD videos are measured at true size:** For VMAF, scaling up is now limited to at most 1.5× (720p → 1080p, 1440p → 4K). For smaller videos, upscaling mostly enlarged blocks and noise of the old source. VMAF 95.5 was then only reachable with files larger than the original.

  | 320×240 WMV, target VMAF 95.5 | Result |
  |---|---|
  | upscaled to 1080p (before) | unreachable or up to 3× as large |
  | true size (now) | 6–41 % smaller |

## [1.5.6] – 2026-12-19

> Missing write permissions in the folder are now detected before encoding, instead of only after minutes of encoding.

### 🔧 Improved
- **Write permission check before encoding:** If Bitcrimp could not write in the source file's folder (e.g. NAS folder with permissions 755), replacing previously only failed after the whole encode with “Access denied”. With audio errors it even looked like a failed repair attempt. Now Bitcrimp first checks briefly with a test file and clearly reports which folder is affected.

## [1.5.5] – 2026-12-19

> Updates install reliably again, even when encodes are running while you click “Install”.

### 🐛 Fixed
- **Update often not installed:** The installer closed Bitcrimp with `taskkill /T`, i.e. including all child processes. During auto-update the installer itself is a child process of Bitcrimp. If Bitcrimp took a little longer to exit (e.g. because of running encodes), the installer thereby terminated itself: Bitcrimp was closed, but the update was not installed. Now the installer waits up to 60 seconds for Bitcrimp to exit and only terminates Bitcrimp itself.

### 🔧 Improved
- **Temp folder cleaned up:** Old update installers (about 7 MB each) are deleted at the next update instead of piling up in the temp folder.

## [1.5.4] – 2026-12-19

> ffmpeg and ab-av1 update themselves at startup, the update check reliably detects new ffmpeg builds, and VMAF now rates small videos realistically.

### ✨ Added
- **Automatic tool update at startup:** If “Check for updates automatically” is on, Bitcrimp downloads newer ffmpeg and ab-av1 versions itself at program start. This only happens while no job is running. A notice at the top of the window shows what was updated.

### 🔧 Improved
- **Update check for ffmpeg:** Previously only the main version was compared (9.1 vs. 9.1), so new builds with bug fixes went unnoticed. Now Bitcrimp compares the build date and asks GitHub whether there are new changes on the ffmpeg branch since the installed build. Without real changes nothing is re-downloaded. The installed version shows the build date, e.g. “9.1 (Build 18.12.2026)”.

### 🐛 Fixed
- **VMAF too lenient for small videos:** The RAM pre-analysis measured SD videos without upscaling. VMAF then sits at about 99 almost regardless of CQ, and Bitcrimp almost always chose the strongest compression. Now videos below 1728×972 are upscaled to 1080p for the measurement, the way you see them on a large screen. 1080p and 4K are unchanged.

  | CQ (640×480 clip) | before | now |
  |---|---|---|
  | 36 | 99.2 | 96.9 |
  | 44 | 99.1 | 95.1 |
  | 48 | 99.0 | 93.9 |

- **VMAF measured differently on the SSD path:** ab-av1 0.12 used the new model v1.0.16. Now both paths use v0.6.1 with the same upscaling, verified on a real clip with identical values.

## [1.5.3] – 2026-12-19

> MPEG videos are analyzed entirely in RAM again, the queue shows running transcodes correctly, and the dashboard and queue update more smoothly.

### 🐛 Fixed
- **MPEG files (`.mpg`) ended up on the SSD:** The sample cutter for the RAM pre-analysis aborted on MPEG videos with “unknown timestamp”, and Bitcrimp silently fell back to the SSD. Missing timestamps are now generated already when reading the file. Counter-test: 36 random videos (mkv, wmv, mp4, avi, m4v, mpg) all run through RAM.
- **“Transcoding” always showed 0:** The queue read the status from the database, where only “Analyzed” is stored during processing. Counters and status badges now use the live status of the running jobs.

### 🔧 Improved
- **Smoother live display:** For running jobs, progress, remaining time and status update 4× per second instead of 1×. GPU and CPU values are still measured only 1× per second, and when idle it stays at 1×, so CPU load barely rises.
- **Log file `bitcrimp.log`:** Warnings like “falling back to SSD” now end up in `bitcrimp.log` next to `bitcrimp.db` (above 5 MB it is moved to `.old` at startup). Before, they were invisible.

## [1.5.2] – 2026-12-19

> Much more space saved: a measurement error in the VMAF quality check made countless videos wrongly fail as “quality target unreachable”. Bitcrimp also repairs broken audio in old AVI files itself now.

### 🐛 Fixed
- **False “VMAF target unreachable”:** For some samples, the quality measurement compared offset frames (encode frame 5 with original frame 6) because the cut samples had unclean timestamps. Individual frames then got values of 0–50 instead of ~99. As a result, videos counted as “unreachable” even at best quality (CQ 14–18) and were skipped, or they were encoded with an unnecessarily low CQ (too large). Encode and original are now paired frame-exactly by order.

  | Example (1080p) | before | now |
  |---|---|---|
  | VMAF at CQ 18 | 88.9 → skipped | 99.8 |
  | Target 95.5 reached at | – | approx. CQ 38 |

- **Broken audio in old AVI files:** Damaged mp3/ac3 packets (`Header missing`, `Invalid data found`) made the encode abort immediately. Bitcrimp now detects this error and automatically starts a second attempt: the audio is read error-tolerantly, stored losslessly in between and then encoded normally.
- **Deleted or renamed files:** If a file is deleted or renamed after being queued, the entry now silently disappears from the queue instead of ending up as “Failed” in the history.

## [1.5.1] – 2026-12-15

> False alarm “Defective video file” for renamed MP4 files fixed: Bitcrimp now detects the real container instead of relying only on the file extension.

### 🐛 Fixed
- **MP4 files with `.mkv` extension:** Videos that are internally an MP4 container but named `.mkv` were wrongly read as Matroska during the RAM encode and reported as “Defective video file”. Bitcrimp now reads the real format via `ffprobe` and losslessly remuxes such files to Matroska when reading them.
- **Additional safety check:** The Matroska format is now only forced if the file actually starts with a Matroska header.

## [1.5.0] – 2026-12-15

> Permanent, smart folder watching right in the queue – automatically finds new, unprocessed videos and is gentle on NAS drives and running downloads.

### ✨ Added
- **Watched folders in the queue:** Add local folders and NAS/SMB shares permanently via a compact, collapsible card, enable/pause them individually, open them in Explorer or check them manually at any time.
- **Flexible schedule:** Automatic check at a selectable interval (**5 / 15 / 30 / 60 min**) and optionally right at program start.
- **Smart detection:** Already processed videos (including dry-run originals and generated output files), skip list entries and queue entries are skipped automatically. If the file size changes, the file is detected as new again.
- **Download and copy protection:** Freshly modified files (< 30 seconds of idle time) are automatically held back until they are completely written.
- **Optional auto-start:** New finds safely land in the queue by default – with the **“Auto-start”** switch, processing starts right away if you want.

## [1.4.0] – 2026-12-13

> SSD-friendly RAM workflow without a manual RAM disk: quality measurements and source buffers run directly in free system RAM.

### ✨ Added
- **Sample-first quality measurement in RAM:** Up front, only 3–5 short excerpts (8–10 s) are analyzed directly in memory (`idet` + VMAF/XPSNR via pipes) – **0 bytes of SSD write load** for discarded tests and skipped videos.
- **Dynamic RAM source buffer:** With enough free memory (≥ 8 GiB reserve), the source file is buffered and encoded directly in RAM; only the finished output file lands on the SSD.
- **Single-pass remux in the SSD fallback:** Container cleanup and language filter now write in one pass instead of two in the SSD fallback.

### 🔧 Improved
- **Simpler settings & dashboard:** Manual RAM disk settings were removed since system RAM is now used fully automatically (existing databases remain fully compatible).
- **Lower database and cache write load:** SQLite uses a memory temp store, 64 MiB page cache and a RAM cache for settings; `ab-av1` no longer writes unnecessary cache files.

## [1.3.0] – 2026-12-12

> Automatic system RAM protection for parallel workers and simpler default setup without a mandatory RAM disk.

### ✨ Added
- **System RAM protection in the scheduler:** Besides free GPU VRAM, free memory (including a 2 GiB reserve) is now also checked before additional parallel workers start.

### 🔧 Improved
- **SSD work folder as default:** Running jobs use `C:\Temp_Encode` right out of the box, including the Windows RAM cache.
- **Optional RAM disk tidied up:** The RAM disk settings now sit in the collapsed expert section and only appear on the dashboard when active.

## [1.2.4] – 2026-12-12

### Fixed
- **Contradictory savings messages for skipped videos (`src/media/ab_av1.rs`, `src/media/mod.rs`, `src/ui/i18n.rs`):** After a `crf-search` sample abort, Bitcrimp now evaluates all tested samples instead of blindly the last intermediate attempt. If an attempt reached the quality target, only its savings (actually below the minimum) are reported; if the quality target was not reached at any tested CQ, a clear message with the maximum CQ/score reached appears instead of a misleading savings figure.

### Changed
- **Clear color coding in History & Skip List (`src/ui/theme.rs`, `src/ui/history.rs`):** Different status and skip reasons get their own calm semantic colors (green: Replaced, blue: Dry-Run/name collision, red: Failed/check failed, amber: savings below minimum, rust orange: would be larger than original, violet: quality target unreachable, gray: already target codec/too small/manual) across status badge, short reason, savings value and log button.

## [1.2.3] – 2026-12-12

### Fixed
- **FFmpeg/FFprobe download & GitHub API robustness (`src/media/tools.rs`):** The tool downloader now uses the current GitHub endpoint `FFmpeg-Builds/FFmpeg-Builds`, streams large archives directly to disk in a memory-friendly way (instead of buffering ~205 MB in RAM) and automatically retries requests with IPv4 fallback to avoid connection drops (`error sending request`) when downloading via GitHub/Azure.

### Added
- **Real online version comparison for `ab-av1`, `ffmpeg` & `ffprobe` (`src/media/tools.rs`, `src/service.rs`, `src/ui/settings.rs`, `src/ui/mod.rs`):** “Check for updates” (and at startup with auto-update check enabled) now compares the locally found versions against the current GitHub releases. The table in the settings now shows separate columns **Status** (`Up to date`, `Update available`, `Installed (unchecked)`, `Installed (offline)`, `Missing`), **Installed**, **Latest** and **Active path** instead of just a blanket “Ready”.

### Changed
- **Clear note on HDR10/HLG vs. Dolby Vision (`src/ui/settings.rs`):** The tooltip of the HDR option now states clearly that static HDR10/HLG/BT.2020 metadata is preserved in 10-bit encodes, but dynamic Dolby Vision (RPU) is not carried over when re-encoding via FFmpeg/ab-av1 (DV files are left untouched by the default skip for HEVC/AV1 anyway).

## [1.2.2] – 2026-12-12

### Added
- **Queue: move selected videos to the very front/back (`src/ui/queue.rs`, `src/db/mod.rs`, `src/service.rs`, `src/ui/icons.rs`):** In the queue toolbar, the buttons “Move to Front (N)” and “Move to Back (N)” appear for selected waiting/paused videos, to put one or several entries, including priority adjustment, directly at the start or end of the job order.
- **Reset history and long-term statistics separately (`src/db/schema.sql`, `src/db/mod.rs`, `src/ui/history.rs`, `src/ui/dashboard.rs`, `src/ui/charts.rs`):** “Clear History” now deletes only the history list, while the total space saved since installation and the result distribution in `app_stats` are kept. With the new “Reset Statistics” button, the long-term counters can be reset to 0 independently of the history.

### Changed
- **More understandable short info for active dashboard workers (`src/ui/dashboard.rs`):** Instead of cryptic raw values, active workers now show concise, self-explanatory info (`Video: 1080p`, `Step: CQ 37`, `Target: VMAF 95.5`, `Job: 42 %`) including helpful tooltips for RAM/SSD staging and quality level.

### Fixed
- **Failed history entries reliably updated for path variants (`src/db/mod.rs`, `src/service.rs`):** When a retry succeeds, the matching of failed history entries now normalizes file paths (upper/lower case, `/` vs. `\`, `\\?\` prefix) and automatically cleans up any remaining old error entries of already successfully processed videos at app start.

## [1.2.1] – 2026-12-12

### Changed
- **Real release notes on GitHub & in the auto-updater (`.github/workflows/release.yml`, `AGENTS.md`):** On every release tag, the release workflow automatically extracts the matching section from `CHANGELOG.md` into `release-notes.md` and uses it both as the full release text on GitHub (`body_path`) and for `notes` in `latest.json` (no more placeholder).

## [1.2.0] – 2026-12-12

### Added
- **100 % native Rust GUI (`iced 0.14` with `wgpu` + `tiny-skia` fallback):** Tauri 2, TypeScript, React, Vite and WebView2 were removed entirely. The whole project now runs as a lean native Rust binary directly on the OS graphics driver (`DirectX 12`/`Vulkan`) with 0 % idle redraws.
- **GPU-accelerated live graphs in Dashboard & Workflow (`src/ui/charts.rs`, `src/ui/dashboard.rs`, `src/ui/pipeline.rs`):**
  - 2-minute live history graph (`TelemetryChart`) with a toggle (`FPS` vs. `GPU & CPU %` including a VRAM line), eased gradient fills and interactive hover tooltips.
  - Savings & result chart (`SavingsChart`) for the last 24 completed encodes (with Ø reference line and hover details on file name, GB saved & CQ) plus a distribution view.
  - Compact utilization gauges (`mini_gauge`) under every hardware sensor and a vector flow diagram (`pipeline_flow_chart`) under “Workflow & Logic”.
- **Native Rust auto-updater & lean NSIS workflow (`src/updater.rs`, `installer/bitcrimp.nsi`, `.github/workflows/release.yml`):** GitHub update check (`latest.json` + releases API fallback), SHA-256 verification, streaming download with retry, plus native folder dialogs via `rfd` and automatic Windows light/dark theme detection via `dark-light`.

### Changed
- **Project structure moved to the repository root (`Cargo.toml`, `build.rs`, `src/`):** No `src-tauri/` subfolder and no `node_modules/` needed anymore; the UI connects directly to `AppCore` (`src/service.rs`) without IPC/JSON serialization.
- **All 5 views, modals & workflows fully ported to Rust (`src/ui/*.rs`):** Including the Windows 11 workstation palette, crisp SVG icons, sorting, pagination, Shift+click multi-select, drag-and-drop folder scan, `LogModal` (with clipboard copy), `ChangelogModal`, `ConfirmDialog` and DE/EN switching.

## [1.1.4] – 2026-12-12

### Added
- **Network drive & drive failure protection (`media/tools.rs`, `models/mod.rs`, `scheduler/engine.rs`, `views/DashboardView.tsx`):** If a drive or UNC share (e.g. `Z:\` or `\\NAS\Share`) suddenly becomes unreachable, the scheduler pauses automatically with a notice banner on the dashboard (including a “Resume” button) instead of working through the queue with hundreds of errors.

### Fixed
- **Full process tree termination when clicking “Cancel” (`media/tools.rs`, `media/ab_av1.rs`, `media/preprocess.rs`, `media/idet.rs`, `media/mod.rs`):** On Windows, Bitcrimp now ends running jobs via `taskkill /F /T /PID`, including all `ffmpeg.exe` child processes started by `ab-av1.exe`, and the interlace check (`idet`) can also be cancelled directly – no orphaned FFmpeg workers remain active.
- **Size protection after encoding counted as “Skipped” instead of “Failed” (`error.rs`, `media/safe_replace.rs`, `media/mod.rs`):** If the finished encoded video falls below the configured minimum savings or becomes larger than the original (`AppError::InsufficientSavings`), Bitcrimp now cleanly books the job as “Skipped” including the skip list, instead of as a red error.

### Changed
- **Short reason in history at a glance (`lib/format.ts`, `views/HistoryView.tsx`):** Under the status badge for “Skipped” and known “Failed” cases, the history now directly shows a concise single-line cause (e.g. `Would be larger`, `Below minimum (< 12 %)`, `Already AV1`, `File/drive not found`).

## [1.1.3] – 2026-12-12

### Fixed
- **Windows restart/shutdown abort no longer counted as a job error (`media/tools.rs`, `media/ab_av1.rs`, `media/preprocess.rs`, `media/ffprobe.rs`, `media/idet.rs`, `scheduler/engine.rs`):** If a running encode or analysis process is terminated by the operating system during shutdown or a Windows update restart (e.g. exit code `1073807364` / `0x40010004`), Bitcrimp now recognizes this as an interruption (`Cancelled`) and cleanly resets the affected jobs to `Waiting` instead of marking them as failed.
- **Panic crash log added (`src-tauri/src/lib.rs`):** Unexpected Rust panics are additionally logged with a UTC timestamp in `crash.log` next to `bitcrimp.db`.

### Changed
- **Failed jobs moved straight to the history (`scheduler/engine.rs`, `db/mod.rs`, `views/QueueView.tsx`, `App.tsx`):** Jobs that abort with a real error are now removed from the queue immediately and are only kept in the “History & Stats” section (including a retry option). The queue only keeps pending and currently running jobs; existing old errors in the queue are automatically moved to the history and cleaned up at app start.

## [1.1.2] – 2026-12-11

### Fixed
- **Auto-updater stabilized on Windows (`src-tauri/Cargo.toml`, `src/App.tsx`, `src/views/DashboardView.tsx`):** On Windows, the updater and HTTP client now use native Schannel TLS (`native-tls`) instead of `rustls`, automatically retry failed downloads once and show any update errors including “Try again” directly in the dashboard banner.

## [1.1.1] – 2026-12-11

### Added
- **Update notice right on the dashboard (`App.tsx`, `views/DashboardView.tsx`):** If the automatic GitHub check finds an update at startup, a notice banner appears at the top of the dashboard with buttons for “Update Now”, “What's New” and to dismiss it.
- **Bilingual GitHub documentation (`README.md`, `README.de.md`):** The GitHub main page (`README.md`) is now written in English, complemented by the German version (`README.de.md`) with a direct language switch in the header.

### Changed
- **Drive-neutral wording (`views/DashboardView.tsx`, `lib/format.ts`, `media/mod.rs`, `views/PipelineView.tsx`, `views/SettingsView.tsx`):** Terms like “5. NAS”, “NAS I/O free”, “NAS copy” or “Waiting for NAS read access” were replaced by neutral wording (“5. Save”, “Storage I/O free”, “Saving”, “Waiting for read/write access...”), so users without a NAS also get along right away.
- **History updates existing error entries (`db/mod.rs`):** If a failed video is started again, Bitcrimp directly updates the existing error entry in the history with the new result (success, skipped or updated error message) and cleans up the statistics counters without double counting.
- **Friendlier analysis status message (`media/mod.rs`):** During the quality pre-analysis, the dashboard now shows more understandable hints like “Determining optimal quality (test 2 · CQ 23 · VMAF 90.3 · approx. 62 % smaller)” instead of raw “Sample #…” messages.
- **Smoother remaining-time display (`scheduler/engine.rs`, `lib/format.ts`):** Worker and total remaining time are smoothed in the scheduler using an exponential moving average (EMA), count down smoothly at a 1-second rate and avoid rounding artifacts like “60 s”.

## [1.1.0] – 2026-12-10

### Added
- **Optional language filter for audio tracks & subtitles (`models/mod.rs`, `media/ffprobe.rs`, `media/preprocess.rs`, `media/mod.rs`, `views/SettingsView.tsx`, `views/PipelineView.tsx`):** Via `keepAudioLanguages` and `keepSubtitleLanguages` (with quick buttons in the settings), unwanted audio tracks and subtitles can be filtered out losslessly beforehand (including `none` to remove all subtitles and a mute guard if no audio language matches).
- **Selectable target container format `.mkv` / `.mp4` (`models/mod.rs`, `media/ffprobe.rs`, `media/ab_av1.rs`, `media/staging.rs`, `media/safe_replace.rs`, `media/scanner.rs`, `views/SettingsView.tsx`, `views/PipelineView.tsx`):** Users can now choose between `MKV (Matroska)` and `MP4`. With `MP4`, Bitcrimp automatically sets `movflags=+faststart`, for HEVC `tag:v=hvc1`, converts text subtitles to `mov_text` and safely omits image subtitles (PGS/VobSub/DVB) that are not MP4-compatible.
- **In-app changelog view (`lib/changelog.ts`, `components/ChangelogModal.tsx`, `Sidebar.tsx`, `SettingsView.tsx`, `App.tsx`):** New “What's New – Changelog” view directly via the sidebar (next to the version) or under “App Info & GitHub Updates”, including display of the release notes for available GitHub updates.
- **Universal GPU & codec support (`models/mod.rs`, `media/encoders.rs`, `media/ab_av1.rs`, `media/mod.rs`, `media/staging.rs`, `media/safe_replace.rs`, `scheduler/policy.rs`, `commands/mod.rs`, `views/SettingsView.tsx`, `views/PipelineView.tsx`):** Bitcrimp now also runs without an NVIDIA AV1 card, on NVIDIA (`nvenc`), Intel (`qsv`), AMD (`amf`) and via CPU software (`libsvtav1`, `libx265`, `libx264`). Target codec (`AV1`, `HEVC`, `H.264`) and backend (`Automatic`, `NVIDIA`, `Intel`, `AMD`, `CPU`) are freely selectable — including a parallel FFmpeg hardware check (`detect_encoders`), dynamic CRF/CQ search ranges for VMAF/XPSNR and automatic CPU worker limiting.
- **Revised GitHub main page (`README.md`):** Modern layout with centered header, status badges, hardware/codec matrix, Mermaid pipeline diagram, compact feature table and collapsible developer section.
- **Restart failed videos from the history (`db/mod.rs`, `commands/mod.rs`, `lib.rs`, `lib/tauri.ts`, `App.tsx`, `views/HistoryView.tsx`):** In the history, failed videos can now be put back into the queue directly with a click per row (`retry_history_entry`) or collectively via “Retry Failed” in the header (`retry_failed_history_entries`) (including removal from the skip list) and are started automatically if the scheduler is idle.

### Fixed
- **Embedded thumbnails (`attached_pic`), legacy containers & `libopus` `Non-monotonic DTS` (`media/ffprobe.rs`, `media/staging.rs`, `media/preprocess.rs`, `media/ab_av1.rs`, `media/mod.rs`):** `ffprobe` now captures the real video stream index (`video_stream_index`) and embedded covers (`has_attached_pic`); affected files and legacy containers (`.wmv`, `.asf`, `.avi`, `.flv`, `.mpg`, `.mpeg`, `.vob`) are losslessly cleaned to MKV with `-fflags +genpts` before `ab-av1` (including subtitle SRT fallback), and all `libopus` encodes use `af=aresample=async=1` against backward-jumping audio timestamps.

## [1.0.0] – 2026-12-10

First public release with Windows NSIS installer (`Bitcrimp_1.0.0_x64-setup.exe`), signed GitHub auto-updates (`latest.json`) and an automatic GitHub release pipeline.

### Added
- **Release & update infrastructure (`src-tauri/tauri.conf.json`, `.github/workflows/release.yml`, `README.md`, `LICENSE`):** Signed Windows NSIS installer for version `1.0.0`, stored updater public key for GitHub Releases, plus German project documentation and Apache-2.0 license & disclaimer.
- **Smart sample acceleration (`models/mod.rs`, `media/ab_av1.rs`, `views/SettingsView.tsx`):** New default mode `SearchSpeed::Balanced` (selectable in the settings between `Balanced`, `Fast` and `Thorough`) shortens 4K analyses in particular by about a factor of 8×–15× via short 10 s samples (`--samples 3–5`), a targeted NVENC CQ search range (`18–44`, `--score-tolerance 0.3`) and VMAF frame subsampling (`n_subsample=4` for 4K / `2` for HD).
- **Protection against tiny/defective dummy files (`media/scanner.rs`, `scheduler/engine.rs`, `views/QueueView.tsx`):** Video files under 1 MiB (e.g. 575-byte torrent ad files) are automatically ignored during the folder scan (counted in the scan report as `Too small (< 1 MB)`) and skipped at startup for already queued jobs instead of triggering an analysis error.
- **Scalability for large libraries (`db/schema.sql`, `db/mod.rs`, `commands/mod.rs`, `media/scanner.rs`, `scheduler/engine.rs`, `components/PaginationBar.tsx`, `views/QueueView.tsx`, `views/HistoryView.tsx`, `App.tsx`):**
  - All blocking SQLite and file system commands converted to `async` + `tokio::task::spawn_blocking` (no blocking of the WebView2 UI thread).
  - The SMB folder scan reads size/timestamp directly from the `WalkDir` directory entry (no extra network round trips), matches against `load_skip_list_index()` in RAM and writes in batches of 500 (`enqueue_jobs_batch` / `add_skip_entries_batch`).
  - Queue, history and skip list render at most 100 rows at a time via `<PaginationBar />` (with `useDeferredValue` for lag-free search).
  - Telemetry uses the index-backed `count_pending_jobs()`, and `App.tsx` loads data per tab and throttled (1.5 s trailing throttle).
- **5-step live view & pre-analysis progress on the dashboard (`models/mod.rs`, `media/nas_lock.rs`, `media/safe_replace.rs`, `media/ab_av1.rs`, `media/mod.rs`, `scheduler/engine.rs`, `views/DashboardView.tsx`):** Each active worker now shows a clear 5-step process bar (`1. Fetch` → `2. Analyze` → `3. Encode` → `4. Verify` → `5. NAS`) with real phase progress: live byte display for NAS copies, live streaming of the `ab-av1 crf-search` samples (sample number, CQ, VMAF/XPSNR, estimated savings) and encode and verification status.
- **Automatically shrinking queue & history tooltips (`db/mod.rs`, `lib.rs`, `media/mod.rs`, `scheduler/engine.rs`, `views/QueueView.tsx`, `views/HistoryView.tsx`):** Finished transcoded and skipped videos are automatically removed from the queue (`prune_finished_queue_jobs` also at app start), so it always stays clear how many videos are still open. All results stay permanently in the history (dashboard counters count from `job_history`), complemented by detailed status, savings and CQ/VMAF tooltips.
- **Straight to the target folder in Windows Explorer (`commands/mod.rs`, `lib/tauri.ts`, `views/HistoryView.tsx`, `views/QueueView.tsx`):** Clickable file path links and folder icons (`reveal_in_explorer`) on finished videos in history, queue and skip list open Windows Explorer directly in the target folder and select the finished file.
- **Lightning folder scan & just-in-time analysis (`db/mod.rs`, `media/scanner.rs`, `media/mod.rs`, `scheduler/engine.rs`, `views/QueueView.tsx`, `views/PipelineView.tsx`):** Large libraries are queued in seconds via an SQLite batch transaction (`enqueue_jobs_batch`) without mass `ffprobe`. Only when a worker slot is free does the scheduler check just the next video via `ffprobe` (including codec skip check & exact 4K VRAM protection) and hand the result straight to the pipeline.
- **Smart audio mode & surround control (`models/mod.rs`, `media/ffprobe.rs`, `media/ab_av1.rs`, `views/SettingsView.tsx`):** New default mode `auto` detects audio codec, channels and bitrate automatically (copy Opus/small AAC ≤ 128k stereo 1:1, mono → Opus 64k, stereo → Opus 112k, 5.1/7.1 either 1:1 for AVR/home theater or Opus 256k/320k).
- **Automatic HDR color space preservation (`media/ffprobe.rs`, `media/ab_av1.rs`, `views/SettingsView.tsx`):** `ffprobe` now also reads `color_primaries`, `color_transfer` and `color_space`; for HDR10/HLG/BT.2020 these values are automatically passed cleanly to 10-bit NVENC (`preserveHdrMetadata`, active by default).
- **Basic vs. advanced settings & bilingual DE/EN (`lib/i18n.tsx`, `components/Sidebar.tsx`, `views/*.tsx`, `media/mod.rs`):** Settings are now clearly divided into everyday basic options (“Smart Automation”) and a collapsed expert panel (“For Advanced Users”). The entire interface, tooltips, number formats and skip messages can be switched to German or English (`DE` / `EN`) with one click.
- **Understandable skip hints & plain-language explanations (`media/mod.rs`, `lib/format.ts`, `views/HistoryView.tsx`, `views/QueueView.tsx`, `views/PipelineView.tsx`):** Instead of the raw English `ab-av1` text (`Failed to find a suitable crf`), Bitcrimp now stores and shows clear explanations (“Not an error – video was skipped for protection…”, including estimated savings or size increase such as `+4.8 % larger`), including a skip list hint box and an SD `.avi` example under “Workflow & Logic”.
- **Tool downloader (`media/tools.rs`, `commands/mod.rs`):** One-click download and extraction of the latest official Windows builds of `ab-av1` (`alexheretic/ab-av1`) and `ffmpeg`/`ffprobe` (`BtbN/FFmpeg-Builds`) into the local app tools folder (`download_tool`).
- **Live dashboard (`views/DashboardView.tsx`):** Per-second telemetry via `bitcrimp://telemetry`, Start/Pause/Stop after current job/Cancel immediately (with a native `<dialog>` confirmation window), 4 metric cards (`tabular-nums`), hardware bar (GPU encode %, VRAM, temp, CPU, RAM, RAM disk, NAS I/O) and active worker slots (`RAM`/`SSD` badge, CQ, quality target, step, progress bar, FPS, remaining time).
- **Queue (`views/QueueView.tsx`, `media/scanner.rs`, `db/mod.rs`):** Add SMB/UNC folders via native folder dialog, path input or drag & drop, live progress display during the folder scan (`bitcrimp://scan-progress` for folder search and `ffprobe` check), pre-analysis & transcode status area (number of videos still to analyze + “Requeue all failed”), scan report, filtering, accessible sortable table (`aria-sort`, `Intl.Collator`), row actions plus multi-select (including Shift+click) to remove or retry (`remove_queue_jobs`, `retry_queue_jobs`) and “Clear queue” (`clear_queue`).
- **History & skip list (`views/HistoryView.tsx`, `components/LogModal.tsx`, `db/mod.rs`):** Searchable and sortable history table with status badges, error log modal (`<dialog>`), “Clear History” (`clear_history`) and single/full reset of the skip list.
- **Workflow & Logic (`views/PipelineView.tsx`, `components/HelpTip.tsx`, `views/SettingsView.tsx`):** New explanation view with a simplified presentation of the quality/savings logic (`ab-av1` samples, interlacing, RAM disk, NVENC parameters, safe replace) live-linked to the current settings, plus accessible `?` tooltips on all settings.
- **Settings, tool manager & GitHub updater (`views/SettingsView.tsx`, `App.tsx`):** Safety confirmation before enabling “Replace originals”, folder picker for paths, temp cleanup, tool status table with one-click download, as well as automatic update check at startup and one-click update via `tauri-plugin-updater` + `relaunch()`.

### Fixed
- **Reliable live remaining time (`Rest:` / `ETA:`) in all phases (`media/ab_av1.rs`, `media/mod.rs`):** `parse_encode_progress_line` now also parses `ab-av1` `eta` text formats (`eta 2m 15s`, `eta 45s`, `eta 01:23`, `eta 2 minutes`); `run_encode_cancellable` buffers the last reported FPS/%/ETA values against line flicker, and the pipeline consistently calculates remaining times for fetch, analysis, encoding (including the `predicted_encode_seconds` start estimate) and NAS copy via FPS/runtime estimation and byte rate.
- **Real `ffprobe` error messages (`media/ffprobe.rs`):** `ffprobe` is now called with `-v error` instead of `-v quiet` (including fallback to the exit code if `stderr` stays empty), so file errors like `File ended prematurely` are shown in full in the future.
- **Really empty the queue after pre-analysis/completion (`db/mod.rs`, `media/mod.rs`, `scheduler/engine.rs`, `lib.rs`):** `remove_queue_job` actively protects running statuses (`analyzing`, `copyingBack`, etc.) against accidental deletion in the UI, which is why completed/skipped jobs were not removed from `queue_jobs` after the worker finished and stayed as “Pre-Analyzing”. The new worker function `complete_and_remove_queue_job` deletes cleanly after booking into history/skip list, and `prune_finished_queue_jobs` cleans up existing old ghost entries at app start.
- **`ab-av1` 10-bit pixel format (`media/ab_av1.rs`):** Uses `--pix-format yuv420p10le` instead of `--enc pix_fmt=p010le`, since `ab-av1 0.12.0` blocks `-pix_fmt` via `--enc` and `yuv420p10le` feeds cleanly into `av1_nvenc`.
- **Startup crash without Tokio context (`commands/mod.rs`, `scheduler/engine.rs`):** `start_scheduler` now runs as an `async` Tauri command, and `SchedulerEngine::start` automatically uses `tauri::async_runtime::spawn` outside a direct Tokio runtime.

## [1.1.1] – 2026-12-11 – Phase 3 (Dynamic worker scheduler, NVML monitoring & graceful shutdown)

### Added
- **Live hardware monitor (`scheduler/hardware.rs`):** NVML telemetry (GPU name, encode utilization %, VRAM used/total, GPU temperature °C), `sysinfo` (CPU %, RAM) and RAM disk usage with automatic fallback without an NVIDIA GPU.
- **VRAM protection policy (`scheduler/policy.rs`):** Dynamic worker limiting by resolution (max. 2 parallel workers at 4K, up to 3–4 at 1080p/smaller) including a VRAM safety reserve.
- **Dynamic worker scheduler (`scheduler/engine.rs`):** Asynchronous worker pool with `Start`, `Pause`, `Stop after current job`, per-second telemetry events (`bitcrimp://telemetry`) and throughput/remaining-time calculation.
- **Cancellable pipeline & graceful shutdown (`media/ab_av1.rs`, `media/mod.rs`, `lib.rs`):** Running live progress parser (`fps`, `%`, `ETA`), immediate termination of running `ab-av1`/`ffmpeg` processes on cancel or app exit, resetting interrupted jobs to `pending` and cleaning up temp folders.
- **Extended queue control (`db/mod.rs`, `commands/mod.rs`):** Tauri commands for scheduler control, hardware snapshot and queue actions (`move_queue_job`, `set_queue_job_priority`, `skip_queue_job`, `retry_queue_job`).

## [1.1.1] – 2026-12-11 – Phase 2 (Rust media core)

### Added
- **Tool manager (`media/tools.rs`):** Resolution and version check for `ffmpeg`, `ffprobe` and `ab-av1` (configured path, app tools folder or `PATH`) with `CREATE_NO_WINDOW` on Windows.
- **SMB/UNC scanner (`media/scanner.rs`):** Recursive search of local and network folders (`\\SERVER\Share\...`) including automatic skipping of `VIDEO_TS`/`BDMV`, name collision detection, skip list cache and `ffprobe` quick scan.
- **Analysis & interlace detection (`media/ffprobe.rs`, `media/idet.rs`):** Structured JSON parser (resolution, codec, FPS, HDR, audio/subtitle tracks) and automatic `idet` scan below 4K (`bwdif` only for real interlacing, 4K+ is skipped).
- **`ab-av1` integration (`media/ab_av1.rs`):** `crf-search --stdout-format json` NDJSON parser (`sample-encode-done`, `crf-search-done`, `crf-search-error`) with abort on too little savings, plus `encode` (`av1_nvenc`, 10-bit `p010le`, `uhq`/`hq`, `aq-strength`, `--verify`, `--fail-fast`).
- **NAS protection & RAM disk manager (`media/nas_lock.rs`, `media/staging.rs`):** Sequential NAS I/O mutex, atomic free space check via `GetDiskFreeSpaceExW` with automatic SSD fallback, immediate deletion of the local source copy after the encode and startup cleanup of orphaned temp folders.
- **Dry-run & safe replace (`media/safe_replace.rs`):** Runtime tolerance check (max. 3 % / 5 s), size protection, copy as `*_tmp_<id>.mkv` to the NAS with exact byte comparison before replacing.
- **Database & Tauri commands (`db/mod.rs`, `commands/mod.rs`):** Persistence for queue, skip list and history/statistics plus commands `check_tools`, `scan_folder`, `probe_video_file`, `remove_queue_job`, `remove_skip_entry`, `clear_skip_list` and `cleanup_temp_files`.

## [0.1.0] – Phase 1 (Project skeleton)

### Added
- **Tauri v2 + Rust backend (`bitcrimp_lib`):** Basic structure with `tokio`, `rusqlite` (bundled, WAL mode), `nvml-wrapper`, `sysinfo`, `tauri-plugin-dialog`, `tauri-plugin-updater` and `tauri-plugin-process`.
- **SQLite schema (`schema.sql`):** Tables for `schema_migrations`, `settings`, `queue_jobs`, `job_history`, `skip_list` and `app_stats` including defaults (dry-run mode active out of the box, 4K max. 2 workers, HD max. 4 workers, VMAF 95.5, profile UHQ).
- **Windows NSIS installer & updater:** Preconfigured in `src-tauri/tauri.conf.json` (`targets: ["nsis"]`, `createUpdaterArtifacts: true`, GitHub Releases endpoint). Before the first signed release, the public signature key (`tauri signer generate`) must be entered in `plugins.updater.pubkey`.
- **GitHub Actions release workflow (`.github/workflows/release.yml`):** Automatic build and release upload of the NSIS setup (`.exe`), signature file and `latest.json` on every `v*` tag.
- **Frontend skeleton:** React 19 + TypeScript + Tailwind CSS v4 with Windows 11 workstation theme (light/dark automatic via `color-scheme` & `light-dark()`, steel-blue accent, `tabular-nums`, slim sidebar with Dashboard, Queue, History & Skip List and working settings persistence in SQLite).
