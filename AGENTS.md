# AGENTS.md – Leitprinzipien für Bitcrimp

Diese Datei wird von KI-Assistenten (Antigravity/Gemini, Codex, Claude über `CLAUDE.md`) beim Arbeiten an **Bitcrimp** automatisch geladen. Alle Änderungen am Projekt müssen diesen Grundsätzen folgen.

## 1. Kernziel des Tools
- **Beste Bildqualität bei maximaler Platzersparnis:** Jedes Video wird per Stichprobe (`ab-av1 crf-search`) auf das konfigurierte VMAF- oder XPSNR-Ziel optimiert. Wenn sich ein Encode nicht lohnt oder das Ergebnis größer wäre, bleibt das Original unangetastet.
- **Jobs so schnell und effizient wie möglich, bei gleicher Qualität:** Zuerst Wartezeit, doppelte Arbeit und unnötige Schreibzugriffe streichen. Nie an Qualitätsziel, Probenzahl oder Messgenauigkeit sparen. Jede Beschleunigung vorher alt gegen neu an echten Videos vergleichen.
- **Universell nutzbar:** Unterstützt alle gängigen Grafikkarten (**NVIDIA NVENC**, **Intel QSV**, **AMD AMF**) sowie **CPU-Software-Encoding** (`libsvtav1`, `libx265`, `libx264`), wählbare Ziel-Codecs (**AV1**, **HEVC**, **H.264**), Zielformate (`.mkv`, `.mp4`) und optionale Sprachfilter.

## 2. Technik & Ressourcenschonung
- **100 % natives Rust (Core + Iced-0.14-GUI):** Rechenintensive Logik, Scanner, Datenbankzugriffe, Prozesssteuerung sowie die komplette GPU-beschleunigte Oberfläche (`iced 0.14` mit `wgpu`/`tiny-skia`) laufen in reinem Rust – asynchron (`tokio`) und ohne WebView2/TypeScript/Node.js.
- **Ressourcenschonend arbeiten:**
  - Geringer RAM-, CPU- und I/O-Footprint (reaktives Rendering ohne Leerlauf-Redraws, gecachte `canvas`-Graphen, Pagination in großen Tabellen, RAM-Disk-Staging mit SSD-Fallback).
  - Strenger Schutz von System & NAS: sequenzielle NAS-I/O-Sperre (`NasIoLock`), VRAM- und Auflösungsgrenzen im Scheduler sowie gedrosselte Worker-Limits bei CPU-Encoding.

## 3. GUI, Verständlichkeit & Design („kein AI Slop“)
- **Für Einsteiger sofort verständlich:**
  - Sinnvolle „Intelligente Automatik“ ab Werk (Testmodus aktiv, automatische Hardware-/Codec-Wahl, klare Erklärungen & `?`-Tooltips).
  - Komplexere Stellschrauben gehören sauber in den eingeklappten Expertenbereich („Für Fortgeschrittene“).
  - Fehlermeldungen und Statushinweise (z. B. übersprungene Dateien) immer klar, ruhig und in verständlicher Sprache statt roher Technik-Logs.
- **Optisch ansprechend, aber kein AI Slop:**
  - Ruhiges, funktionales **Windows-11-Workstation-Design** mit klarer Typografie, `tabular-nums`, sauberem Kontrast und System-Light/Dark-Theme.
  - **Kein neues Design ohne ausdrücklichen Wunsch:** Das schwarz-grüne Design aus 1.7.0 gefiel nicht und wurde in 1.7.1 zurückgebaut.
  - **UI-Änderungen ansehen:** `BITCRIMP_PREVIEW_DIR=<Ordner> cargo test --lib preview -- --ignored` schreibt jede Seite mit erfundenen Daten als PNG (dunkel, hell, schmal, Dialoge).
  - **Verboten:** Übertriebene Farbverläufe, Neon-Glows, verspielte Deko-Animationen, generische „KI-Dashboard“-Effekte oder überladene Karten-Wüsten. Jedes UI-Element braucht einen echten Nutzen.

## 4. Datensicherheit & Absturzsicherheit
- **Null Datenverlust:** Testmodus (`dry_run`) bleibt ab Werk aktiv. Originale dürfen niemals gelöscht werden, bevor Verifizierung (Codec, Laufzeit-Toleranz, Größenschutz) und der exakte Größenvergleich auf dem Zielspeicher bestanden sind.
- **Saubere Wiederherstellung:** Nach Absturz, Abbruch oder App-Neustart müssen unterbrochene Jobs sauber auf `pending` zurückgesetzt und verwaiste Temp-Ordner automatisch aufgeräumt werden.

## 5. Praxis-Robustheit bei echten Medienbibliotheken
- **Unsaubere Dateien automatisch abfangen:** Eingebettete Vorschaubilder (`attached_pic`), Legacy-Container (`.wmv`, `.asf`, `.avi` …), kaputte Audio-Timestamps (`aresample=async=1`), Bild-Untertitel in `.mp4` sowie Torrent-Dummies (< 1 MiB) sollen ohne manuelle Eingriffe sauber behandelt oder sicher übersprungen werden.
- **Kein stilles Verschlechtern:** HDR-Farbräume, Kapitel und Surround-Ton (soweit konfiguriert) erhalten; Sprachfilter besitzen einen Stumm-Schutz (falls keine Tonspur passt, bleiben alle Tonspuren erhalten).

## 6. Datenschutz, Lokalität & Zweisprachigkeit
- **100 % lokal & schlank:** Keine Telemetrie, kein Tracking, keine Accounts, keine Cloud-Abhängigkeiten. Netzwerkzugriffe erfolgen ausschließlich auf ausdrücklichen Zweck (GitHub-Update-Check und optionaler Tool-Download von `ab-av1`/`ffmpeg`).
- **Konsequent zweisprachig (`DE` / `EN`):** Alle neuen UI-Texte, Tooltips, Statusmeldungen, Erklärungen und In-App-Changelogs immer direkt auf Deutsch und Englisch pflegen.

## 7. Wartbarkeit, Tests & Rückwärtskompatibilität
- **Keine Breaking Upgrades:** Neue Felder in `AppSettings` oder `ProbeResult` immer mit `#[serde(default)]` (und DB-Änderungen über kompatible Migrationen) anlegen, damit bestehende SQLite-Datenbanken beim Update weiter funktionieren.
- **Jede Logik testen:** Neue Kernfunktionen im Rust-Code immer mit Unit-Tests absichern und vor jedem Abschluss `cargo test` sowie `cargo build --release` fehlerfrei ausführen.

## 8. Pflege-, Doku- & Git-Regeln
- **Changelogs immer mitpflegen:** Bei jeder relevanten Änderung sowohl `CHANGELOG.md` als auch den In-App-Changelog (`src/ui/changelog.rs`) aktuell halten.
- **Echte Release-Notes auf GitHub:** GitHub Releases (und `latest.json`) müssen immer die vollständigen Änderungen aus `CHANGELOG.md` enthalten – niemals nur einen Platzhalter wie „Siehe CHANGELOG.md“.
- **GitHub-Hauptseite & About pflegen:** `README.md` (Englisch) und `README.de.md` (Deutsch) aktuell, grafisch sauber und zweisprachig halten; bei Bedarf auch den GitHub-„About“-Bereich aktualisieren.
- **Erst sammeln, nicht sofort pushen:** Änderungen lokal sammeln, testen (`cargo test`, `cargo build --release`) und **vor dem Commit/Push auf GitHub um Freigabe fragen**.
- **Version bei jedem Push anheben & Tag pushen:** Sobald Änderungen auf GitHub gepusht werden, immer die Version entsprechend SemVer in `Cargo.toml`, `CHANGELOG.md` und `src/ui/changelog.rs` (ohne `is_preview`) anheben, committen und den passenden Release-Tag (`vX.Y.Z`) mit pushen, damit das Auto-Update ausgelöst wird.
- **Ausnahme reine Build-/CI-Änderungen:** Änderungen nur an `.github/workflows/` (oder anderen reinen Build-Abläufen, ohne Programmänderung) direkt auf `main` pushen, **ohne** Versionssprung und **ohne** Tag.
- **Schneller Release-Build:** Tests im Release-Profil (`cargo test --release`, teilt die übersetzten Pakete mit `cargo build --release`), Rust-Cache mit gemeinsamem `shared-key` und `warm-cache.yml`, das den Cache bei Pushes auf `main` füllt (Tag-Builds dürfen nur den Cache von `main` lesen und speichern selbst nichts).
- **Tool-Update-Abgleich (`ffmpeg`, `ffprobe`, `ab-av1`):** Bei jedem Update von `ffmpeg`, `ffprobe` oder `ab-av1` kurz die Release-Notes/Änderungen prüfen und abgleichen, ob die Bitcrimp-Settings und Encoder-Parameter (insbesondere für NVENC / RTX 5080, QSV, AMF, CPU) noch optimal sind.
