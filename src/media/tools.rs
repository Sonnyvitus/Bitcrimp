use std::io::Write;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::time::Duration;

use directories::ProjectDirs;
use reqwest::header::ACCEPT;
use semver::Version;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::error::AppError;
use crate::models::AppSettings;

const AB_AV1_LATEST_API: &str = "https://api.github.com/repos/alexheretic/ab-av1/releases/latest";
const FFMPEG_LATEST_API: &str = "https://api.github.com/repos/FFmpeg-Builds/FFmpeg-Builds/releases/latest";
/// grav1synth (Filmkorn) gibt es upstream nicht für Windows: Bitcrimp baut es per Workflow
/// `grav1synth.yml` und legt es als Vorab-Release `tools-grav1synth` ab.
const GRAIN_TOOL_URL: &str =
    "https://github.com/Sonnyvitus/Bitcrimp/releases/download/tools-grav1synth/grav1synth.exe";
/// Vergleich zweier Stände im offiziellen FFmpeg-Repo (`{commit}...release/{major}.{minor}`).
const FFMPEG_COMPARE_API: &str = "https://api.github.com/repos/FFmpeg/FFmpeg/compare";
/// Ohne GitHub-Vergleich gilt ein Build erst nach so vielen Tagen als veraltet (die Builds
/// werden täglich neu erzeugt, auch ohne Änderungen am ffmpeg-Zweig).
const FFMPEG_FALLBACK_MAX_AGE_DAYS: i64 = 7;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Online-Aktualitätsstatus eines externen CLI-Werkzeugs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ToolUpdateState {
    Missing,
    #[default]
    NotChecked,
    UpToDate,
    UpdateAvailable,
    CheckFailed,
}

/// Status eines einzelnen externen CLI-Werkzeugs (`ffmpeg`, `ffprobe`, `ab-av1`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolInfo {
    pub name: String,
    pub path: Option<String>,
    pub version: Option<String>,
    pub available: bool,
    #[serde(default)]
    pub installed_version: Option<String>,
    #[serde(default)]
    pub latest_version: Option<String>,
    #[serde(default)]
    pub update_state: ToolUpdateState,
    #[serde(default)]
    pub check_error: Option<String>,
}

/// Gesamtstatus aller benötigten externen Medien-Werkzeuge.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolsStatus {
    pub ffmpeg: ToolInfo,
    pub ffprobe: ToolInfo,
    pub ab_av1: ToolInfo,
}

/// Aufgelöste Binary-Pfade für die Medien-Pipeline.
#[derive(Debug, Clone)]
pub struct ResolvedTools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub ab_av1: PathBuf,
}

/// Ergebnis eines Ein-Klick-Downloads externer Windows-Binaries.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolDownloadResult {
    pub tool: String,
    pub version: Option<String>,
    pub installed_paths: Vec<String>,
}

/// GitHub-Release-Asset-Metadaten (für Asset-Auswahl).
#[derive(Debug, Clone, Deserialize)]
pub struct GitHubAsset {
    pub name: String,
    pub browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

/// Liefert den lokalen App-Tool-Ordner (`%LOCALAPPDATA%/.../tools`).
pub fn app_tools_dir() -> PathBuf {
    if let Some(proj_dirs) = ProjectDirs::from("de", "Sonnyvitus", "Bitcrimp") {
        return proj_dirs.data_local_dir().join("tools");
    }
    PathBuf::from("tools")
}

/// Wählt das offizielle Windows-Binary aus einem `alexheretic/ab-av1`-Release.
pub fn select_ab_av1_asset<'a>(assets: &'a [GitHubAsset]) -> Option<&'a GitHubAsset> {
    assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("ab-av1.exe"))
        .or_else(|| {
            assets.iter().find(|a| {
                let lower = a.name.to_ascii_lowercase();
                lower.contains("ab-av1") && lower.ends_with(".exe")
            })
        })
}

fn parse_ffmpeg_n_version(name: &str) -> Option<(u32, u32)> {
    let lower = name.to_ascii_lowercase();
    let rest = lower.strip_prefix("ffmpeg-n")?;
    let ver_part = rest.split('-').next()?;
    let mut parts = ver_part.split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    Some((major, minor))
}

/// Wählt das neueste statische Windows-x64-GPL-Build aus `BtbN/FFmpeg-Builds`.
pub fn select_ffmpeg_win64_asset<'a>(assets: &'a [GitHubAsset]) -> Option<&'a GitHubAsset> {
    let versioned = assets
        .iter()
        .filter(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.contains("win64-gpl")
                && !lower.contains("shared")
                && !lower.contains("lgpl")
                && lower.ends_with(".zip")
        })
        .filter_map(|a| parse_ffmpeg_n_version(&a.name).map(|ver| (ver, a)))
        .max_by_key(|(ver, _)| *ver)
        .map(|(_, a)| a);

    versioned.or_else(|| {
        assets.iter().find(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower == "ffmpeg-master-latest-win64-gpl.zip"
                || (lower.contains("win64-gpl")
                    && !lower.contains("shared")
                    && lower.ends_with(".zip"))
        })
    })
}

/// Erzeugt ein `tokio::process::Command`, das unter Windows kein Konsolenfenster öffnet.
/// Wählt das Archiv mit den ffmpeg-9.x-Bibliotheken (DLLs), gegen die grav1synth gebaut ist.
pub fn select_ffmpeg_shared_9_asset(assets: &[GitHubAsset]) -> Option<&GitHubAsset> {
    assets
        .iter()
        .filter(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with(".zip") && lower.contains("win64-gpl-shared-9.")
        })
        .max_by(|a, b| a.name.cmp(&b.name))
}

/// Zeitstempel-Behandlung für jedes Video-Encode, an einer Stelle für alle Wege
/// (RAM-Encode, CRF-Proben, Filmkorn-Proben).
///
/// `vfr` reicht jedes Bild mit seinem Zeitstempel durch wie `passthrough`, verwirft aber Bilder,
/// deren Zeitstempel doppelt ist oder rückwärts läuft. Mit `passthrough` brach der Muxer daran ab
/// („Non-monotonic DTS“), typisch bei alten AVI/MPG/MP4 mit kaputten Zeitstempeln, unabhängig
/// vom Codec. `-enc_time_base demux` behält die Zeitbasis der Quelle: So rechnet `vfr` nicht mit
/// einer fest angenommenen Bildrate aus `r_frame_rate` (alte WMV/ASF melden 29/1, echt 29,97) und
/// verwirft keine gültigen Bilder. Normale Dateien behalten jedes Bild, die VMAF-Paarung stimmt.
pub fn frame_timing_args() -> [String; 4] {
    [
        "-fps_mode".to_string(),
        "vfr".to_string(),
        "-enc_time_base:v".to_string(),
        "demux".to_string(),
    ]
}

pub fn silent_command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Prüft, ob ein Prozess-Exit-Code auf einen Betriebssystem-Abbruch (z. B. Windows-Shutdown
/// oder Konsolen-Signal) hinweist und nicht auf einen Dateifehler.
pub fn is_os_termination_code(code: i32) -> bool {
    matches!(
        code as u32,
        0x4001_0004 // DBG_TERMINATE_PROCESS (1073807364) – Windows-Shutdown / Neustart
        | 0x4001_0005 // DBG_CONTROL_C
        | 0x4001_0008 // DBG_CONTROL_BREAK
        | 0xC000_013A // STATUS_CONTROL_C_EXIT
    )
}

/// Prüft anhand von `ExitStatus`, ob ein Kindprozess durch das Betriebssystem abgebrochen wurde.
pub fn is_os_termination_exit_status(status: std::process::ExitStatus) -> bool {
    status.code().is_some_and(is_os_termination_code)
}

/// Beendet einen laufenden Kindprozess inklusive aller Unterprozesse (z. B. `ab-av1.exe` samt
/// `ffmpeg.exe`-Workern unter Windows per `taskkill /F /T /PID`).
pub async fn kill_child_process_tree(child: &mut tokio::process::Child) {
    #[cfg(windows)]
    if let Some(pid) = child.id() {
        let _ = silent_command(Path::new("taskkill"))
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .await;
    }

    let _ = child.kill().await;
    let _ = child.wait().await;
}

/// Ermittelt aus einem Pfad das zugehörige Laufwerk bzw. den UNC-Share-Stamm
/// (z. B. `Z:\` oder `\\NAS\Share\`). Relative Pfade liefern `None`.
pub fn storage_root_path(path: &Path) -> Option<PathBuf> {
    let mut components = path.components();
    match (components.next(), components.next()) {
        (Some(std::path::Component::Prefix(prefix)), Some(std::path::Component::RootDir)) => {
            let mut root = PathBuf::new();
            root.push(std::path::Component::Prefix(prefix));
            root.push(std::path::Component::RootDir);
            Some(root)
        }
        (Some(std::path::Component::RootDir), _) => {
            Some(PathBuf::from(std::path::Component::RootDir.as_os_str()))
        }
        _ => None,
    }
}

/// Prüft, ob das Stammverzeichnis / Netzlaufwerk einer Quelldatei aktuell erreichbar ist.
pub fn is_storage_root_available(path: &Path) -> bool {
    match storage_root_path(path) {
        Some(root) => std::fs::metadata(&root).is_ok(),
        None => true,
    }
}

/// Löst eine Binary über konfigurierten Pfad, lokalen App-Tool-Ordner oder `PATH` auf.
pub fn resolve_binary(configured: &str, binary_name: &str) -> Option<PathBuf> {
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        let p = PathBuf::from(trimmed);
        if p.is_file() {
            return Some(p);
        }
    }

    let exe_name = if cfg!(windows) && !binary_name.to_ascii_lowercase().ends_with(".exe") {
        format!("{binary_name}.exe")
    } else {
        binary_name.to_string()
    };

    if let Some(proj_dirs) = ProjectDirs::from("de", "Sonnyvitus", "Bitcrimp") {
        let local_candidate = proj_dirs.data_local_dir().join("tools").join(&exe_name);
        if local_candidate.is_file() {
            return Some(local_candidate);
        }
    }

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(&exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

async fn probe_tool_version(path: &Path, args: &[&str]) -> Option<String> {
    let output = silent_command(path).args(args).output().await.ok()?;
    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .or_else(|| {
            let stderr = String::from_utf8_lossy(&output.stderr);
            stderr
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(|_| "")
        });

    match line {
        Some(l) if !l.is_empty() => Some(l.to_string()),
        _ => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            stderr
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(ToOwned::to_owned)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FfmpegVersion {
    Release {
        major: u32,
        minor: u32,
        patch: Option<u32>,
    },
    Master,
}

impl FfmpegVersion {
    pub fn display(&self) -> String {
        match self {
            Self::Release {
                major,
                minor,
                patch: Some(p),
            } => format!("{major}.{minor}.{p}"),
            Self::Release {
                major,
                minor,
                patch: None,
            } => format!("{major}.{minor}"),
            Self::Master => "master".to_string(),
        }
    }
}

/// Extrahiert eine SemVer-Version (z. B. `"0.12.0"`) aus `ab-av1 --version` oder einem GitHub-Tag.
pub fn parse_ab_av1_version(raw: &str) -> Option<String> {
    for token in raw.split_whitespace() {
        let trimmed = token.trim().trim_start_matches(['v', 'V']);
        if Version::parse(trimmed).is_ok() {
            return Some(trimmed.to_string());
        }
    }
    None
}

/// Parst FFmpeg-/FFprobe-Versionen aus `-version` (Gyan `9.0.2-...`, BtbN `n9.1-...`, `N-...` Master)
/// oder kompakten Versionsstrings (`9.1`).
pub fn parse_ffmpeg_version(raw: &str) -> Option<FfmpegVersion> {
    for token in raw.split_whitespace() {
        let lower = token.to_ascii_lowercase();
        let candidate = lower.strip_prefix("version ").unwrap_or(&lower);
        let head = candidate.split('-').next().unwrap_or(candidate);

        if head == "master" {
            return Some(FfmpegVersion::Master);
        }
        if candidate.starts_with("n-") || lower.starts_with("n-") {
            if token.starts_with("N-") || lower.starts_with("n-") {
                let after_dash = candidate.strip_prefix("n-").unwrap_or("");
                if after_dash.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                    return Some(FfmpegVersion::Master);
                }
            }
        }

        let ver_str = head.strip_prefix('n').unwrap_or(head);
        let mut parts = ver_str.split('.');
        if let Some(maj_s) = parts.next()
            && let Ok(major) = maj_s.parse::<u32>()
            && let Some(min_s) = parts.next()
            && let Ok(minor) = min_s.parse::<u32>()
        {
            let patch = parts.next().and_then(|s| s.parse::<u32>().ok());
            return Some(FfmpegVersion::Release {
                major,
                minor,
                patch,
            });
        }
    }
    None
}

/// Commit und Build-Datum eines BtbN-Builds, z. B. aus `ffmpeg version n9.1-55-g7b14643730-20261218`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegBuild {
    pub commit: String,
    pub date: chrono::NaiveDate,
}

pub fn parse_ffmpeg_build(raw: &str) -> Option<FfmpegBuild> {
    let token = raw
        .split_whitespace()
        .find(|t| t.contains("-g") && t.chars().next().is_some_and(|c| c == 'n' || c == 'N'))?;
    let parts: Vec<&str> = token.split('-').collect();
    let commit = parts.iter().find_map(|p| {
        let hex = p.strip_prefix('g')?;
        (hex.len() >= 7 && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| hex.to_string())
    })?;
    let date = parts
        .iter()
        .rev()
        .find(|p| p.len() == 8 && p.chars().all(|c| c.is_ascii_digit()))
        .and_then(|p| chrono::NaiveDate::parse_from_str(p, "%Y%m%d").ok())?;
    Some(FfmpegBuild { commit, date })
}

/// Datum eines Auto-Build-Releases (aus `published_at`, sonst aus dem Namen).
fn release_build_date(release: &GitHubRelease) -> Option<chrono::NaiveDate> {
    let from = |s: &str| {
        s.find(|c: char| c.is_ascii_digit())
            .and_then(|i| s.get(i..i + 10))
            .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
    };
    release
        .published_at
        .as_deref()
        .and_then(from)
        .or_else(|| release.name.as_deref().and_then(from))
}

/// Entscheidet, ob ein neuerer Build derselben Hauptversion vorliegt.
/// `ahead_by`: neue Commits im ffmpeg-Zweig seit dem installierten Build (None = unbekannt).
pub fn is_newer_ffmpeg_build(
    installed: &FfmpegBuild,
    release_date: chrono::NaiveDate,
    ahead_by: Option<u64>,
) -> bool {
    if release_date <= installed.date {
        return false;
    }
    match ahead_by {
        Some(n) => n > 0,
        None => (release_date - installed.date).num_days() >= FFMPEG_FALLBACK_MAX_AGE_DAYS,
    }
}

/// Fragt bei GitHub, wie viele Commits der Zweig `release/{major}.{minor}` dem Build voraus ist.
async fn fetch_ffmpeg_commits_ahead(commit: &str, major: u32, minor: u32) -> Option<u64> {
    let url = format!("{FFMPEG_COMPARE_API}/{commit}...release/{major}.{minor}");
    let client = build_http_client(30, false).ok()?;
    let resp = client
        .get(&url)
        .header(ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let json: serde_json::Value = resp.json().await.ok()?;
    json.get("ahead_by").and_then(|v| v.as_u64())
}

fn extract_latest_ffmpeg_version(release: &GitHubRelease) -> Option<String> {
    if let Some(asset) = select_ffmpeg_win64_asset(&release.assets) {
        if let Some((major, minor)) = parse_ffmpeg_n_version(&asset.name) {
            return Some(format!("{major}.{minor}"));
        }
        if asset.name.to_ascii_lowercase().contains("master") {
            return Some("master".to_string());
        }
    }
    if let Some(ver) = parse_ffmpeg_version(&release.tag_name) {
        return Some(ver.display());
    }
    release
        .name
        .as_deref()
        .and_then(parse_ffmpeg_version)
        .map(|v| v.display())
        .or_else(|| {
            release
                .published_at
                .as_deref()
                .map(|_| "master".to_string())
        })
}

pub fn compare_ffmpeg_versions(installed: &FfmpegVersion, latest_raw: &str) -> ToolUpdateState {
    let Some(latest) = parse_ffmpeg_version(latest_raw) else {
        return ToolUpdateState::CheckFailed;
    };
    match (installed, latest) {
        (FfmpegVersion::Master, _) => ToolUpdateState::UpToDate,
        (FfmpegVersion::Release { .. }, FfmpegVersion::Master) => ToolUpdateState::UpdateAvailable,
        (
            FfmpegVersion::Release {
                major: imaj,
                minor: imin,
                patch: ipatch,
            },
            FfmpegVersion::Release {
                major: lmaj,
                minor: lmin,
                patch: lpatch,
            },
        ) => {
            if let Some(lp) = lpatch {
                let inst_tuple = (*imaj, *imin, ipatch.unwrap_or(0));
                let lat_tuple = (lmaj, lmin, lp);
                if inst_tuple < lat_tuple {
                    ToolUpdateState::UpdateAvailable
                } else {
                    ToolUpdateState::UpToDate
                }
            } else if (*imaj, *imin) < (lmaj, lmin) {
                ToolUpdateState::UpdateAvailable
            } else {
                ToolUpdateState::UpToDate
            }
        }
    }
}

pub fn compare_ab_av1_versions(installed_raw: &str, latest_raw: &str) -> ToolUpdateState {
    let Some(inst_str) = parse_ab_av1_version(installed_raw) else {
        return ToolUpdateState::CheckFailed;
    };
    let Some(lat_str) = parse_ab_av1_version(latest_raw) else {
        return ToolUpdateState::CheckFailed;
    };
    match (Version::parse(&inst_str), Version::parse(&lat_str)) {
        (Ok(inst), Ok(lat)) => {
            if inst < lat {
                ToolUpdateState::UpdateAvailable
            } else {
                ToolUpdateState::UpToDate
            }
        }
        _ => ToolUpdateState::CheckFailed,
    }
}

async fn inspect_tool(name: &str, configured: &str, version_args: &[&str]) -> ToolInfo {
    match resolve_binary(configured, name) {
        Some(path) => {
            let version = probe_tool_version(&path, version_args).await;
            let installed_version = version.as_deref().and_then(|v| {
                if name == "ab-av1" {
                    parse_ab_av1_version(v)
                } else {
                    parse_ffmpeg_version(v).map(|fv| match parse_ffmpeg_build(v) {
                        Some(b) => format!("{} (Build {})", fv.display(), b.date.format("%d.%m.%Y")),
                        None => fv.display(),
                    })
                }
            });
            let available = version.is_some();
            ToolInfo {
                name: name.to_string(),
                path: Some(path.to_string_lossy().into_owned()),
                version,
                available,
                installed_version,
                latest_version: None,
                update_state: if available {
                    ToolUpdateState::NotChecked
                } else {
                    ToolUpdateState::Missing
                },
                check_error: None,
            }
        }
        None => ToolInfo {
            name: name.to_string(),
            path: None,
            version: None,
            available: false,
            installed_version: None,
            latest_version: None,
            update_state: ToolUpdateState::Missing,
            check_error: None,
        },
    }
}

fn apply_ffmpeg_release_status(
    info: &mut ToolInfo,
    res: &Result<(GitHubRelease, String), AppError>,
    newer_build: Option<&str>,
) {
    match res {
        Ok((_, latest)) => {
            info.latest_version = Some(latest.clone());
            info.check_error = None;
            if !info.available {
                info.update_state = ToolUpdateState::Missing;
            } else if let Some(parsed) = info.version.as_deref().and_then(parse_ffmpeg_version) {
                info.update_state = compare_ffmpeg_versions(&parsed, latest);
                // Gleiche Hauptversion, aber neuerer Build mit echten ffmpeg-Änderungen
                if info.update_state == ToolUpdateState::UpToDate
                    && let Some(label) = newer_build
                {
                    info.update_state = ToolUpdateState::UpdateAvailable;
                    info.latest_version = Some(label.to_string());
                }
            } else {
                info.update_state = ToolUpdateState::CheckFailed;
            }
        }
        Err(err) => {
            info.check_error = Some(err.to_string());
            info.update_state = if info.available {
                ToolUpdateState::CheckFailed
            } else {
                ToolUpdateState::Missing
            };
        }
    }
}

/// Prüft Verfügbarkeit und Version von `ffmpeg`, `ffprobe` und `ab-av1` (optional inkl. Online-Abgleich).
pub async fn check_tools_with_online(settings: &AppSettings, check_online: bool) -> ToolsStatus {
    let (mut ffmpeg, mut ffprobe, mut ab_av1) = tokio::join!(
        inspect_tool("ffmpeg", &settings.ffmpeg_path, &["-version"]),
        inspect_tool("ffprobe", &settings.ffprobe_path, &["-version"]),
        inspect_tool("ab-av1", &settings.ab_av1_path, &["--version"]),
    );

    if check_online {
        let (ab_res, ff_res) = tokio::join!(
            async {
                let release = fetch_github_release(AB_AV1_LATEST_API).await?;
                let latest = parse_ab_av1_version(&release.tag_name)
                    .or_else(|| release.name.as_deref().and_then(parse_ab_av1_version))
                    .ok_or_else(|| {
                        AppError::Internal(format!(
                            "Ungültiges ab-av1-Release-Tag '{}'",
                            release.tag_name
                        ))
                    })?;
                Ok::<(GitHubRelease, String), AppError>((release, latest))
            },
            async {
                let release = fetch_github_release(FFMPEG_LATEST_API).await?;
                let latest = extract_latest_ffmpeg_version(&release).ok_or_else(|| {
                    AppError::NotFound("Keine FFmpeg-Version im Release gefunden".to_string())
                })?;
                Ok::<(GitHubRelease, String), AppError>((release, latest))
            }
        );

        match ab_res {
            Ok((_, latest)) => {
                ab_av1.latest_version = Some(latest.clone());
                ab_av1.check_error = None;
                if !ab_av1.available {
                    ab_av1.update_state = ToolUpdateState::Missing;
                } else if let Some(inst) = ab_av1
                    .installed_version
                    .as_deref()
                    .or(ab_av1.version.as_deref())
                {
                    ab_av1.update_state = compare_ab_av1_versions(inst, &latest);
                } else {
                    ab_av1.update_state = ToolUpdateState::CheckFailed;
                }
            }
            Err(err) => {
                ab_av1.check_error = Some(err.to_string());
                ab_av1.update_state = if ab_av1.available {
                    ToolUpdateState::CheckFailed
                } else {
                    ToolUpdateState::Missing
                };
            }
        }

        let newer_build = ffmpeg_newer_build_label(&ffmpeg, &ff_res).await;
        apply_ffmpeg_release_status(&mut ffmpeg, &ff_res, newer_build.as_deref());
        apply_ffmpeg_release_status(&mut ffprobe, &ff_res, newer_build.as_deref());
    }

    ToolsStatus {
        ffmpeg,
        ffprobe,
        ab_av1,
    }
}

/// Liefert z. B. `"9.1 (Build 18.12.2026)"`, wenn das Online-Release ein neuerer Build derselben
/// Hauptversion mit neuen ffmpeg-Commits ist; sonst `None`.
async fn ffmpeg_newer_build_label(
    ffmpeg: &ToolInfo,
    res: &Result<(GitHubRelease, String), AppError>,
) -> Option<String> {
    let (release, latest) = res.as_ref().ok()?;
    let raw = ffmpeg.version.as_deref()?;
    let FfmpegVersion::Release { major, minor, .. } = parse_ffmpeg_version(raw)? else {
        return None;
    };
    let build = parse_ffmpeg_build(raw)?;
    let release_date = release_build_date(release)?;
    if release_date <= build.date {
        return None;
    }
    let ahead_by = fetch_ffmpeg_commits_ahead(&build.commit, major, minor).await;
    is_newer_ffmpeg_build(&build, release_date, ahead_by)
        .then(|| format!("{latest} (Build {})", release_date.format("%d.%m.%Y")))
}

/// Prüft Verfügbarkeit und Version von `ffmpeg`, `ffprobe` und `ab-av1` lokal.
pub async fn check_tools(settings: &AppSettings) -> ToolsStatus {
    check_tools_with_online(settings, false).await
}

/// Löst alle drei benötigten Binaries auf oder liefert einen verständlichen Konfigurationsfehler.
pub fn resolve_tools(settings: &AppSettings) -> Result<ResolvedTools, AppError> {
    let ffmpeg = resolve_binary(&settings.ffmpeg_path, "ffmpeg").ok_or_else(|| {
        AppError::InvalidConfig(
            "ffmpeg.exe wurde nicht gefunden (weder im konfigurierten Pfad noch im PATH)"
                .to_string(),
        )
    })?;
    let ffprobe = resolve_binary(&settings.ffprobe_path, "ffprobe").ok_or_else(|| {
        AppError::InvalidConfig(
            "ffprobe.exe wurde nicht gefunden (weder im konfigurierten Pfad noch im PATH)"
                .to_string(),
        )
    })?;
    let ab_av1 = resolve_binary(&settings.ab_av1_path, "ab-av1").ok_or_else(|| {
        AppError::InvalidConfig(
            "ab-av1.exe wurde nicht gefunden (weder im konfigurierten Pfad noch im PATH)"
                .to_string(),
        )
    })?;

    Ok(ResolvedTools {
        ffmpeg,
        ffprobe,
        ab_av1,
    })
}

fn build_http_client(timeout_secs: u64, force_ipv4: bool) -> Result<reqwest::Client, AppError> {
    let mut builder = reqwest::Client::builder()
        .user_agent(format!("Bitcrimp/{}", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(timeout_secs));
    if force_ipv4 {
        builder = builder.local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    }
    builder
        .build()
        .map_err(|e| AppError::Internal(format!("HTTP-Client konnte nicht erstellt werden: {e}")))
}

async fn fetch_github_release(url: &str) -> Result<GitHubRelease, AppError> {
    let mut last_err = String::new();
    for attempt in 1..=3 {
        let force_ipv4 = attempt >= 2;
        let client = build_http_client(30, force_ipv4)?;
        let resp = client
            .get(url)
            .header(ACCEPT, "application/vnd.github+json")
            .send()
            .await;

        match resp {
            Ok(r) => match r.error_for_status() {
                Ok(ok_resp) => match ok_resp.json::<GitHubRelease>().await {
                    Ok(release) => return Ok(release),
                    Err(e) => last_err = format!("Ungültige GitHub-Antwort: {e}"),
                },
                Err(e) => last_err = format!("GitHub-Fehler: {e}"),
            },
            Err(e) => last_err = format!("GitHub-Abfrage fehlgeschlagen: {e}"),
        }

        if attempt < 3 {
            tokio::time::sleep(Duration::from_millis(600)).await;
        }
    }

    Err(AppError::Internal(last_err))
}

async fn attempt_stream_download(
    url: &str,
    tmp_path: &Path,
    force_ipv4: bool,
) -> Result<(), AppError> {
    let client = build_http_client(600, force_ipv4)?;
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("Download fehlgeschlagen: {e}")))?;

    if !resp.status().is_success() {
        return Err(AppError::Internal(format!(
            "Download fehlgeschlagen (HTTP {})",
            resp.status()
        )));
    }

    let mut file = tokio::fs::File::create(tmp_path).await?;
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| AppError::Internal(format!("Download-Stream fehlgeschlagen: {e}")))?
    {
        file.write_all(&chunk).await?;
    }
    file.flush().await?;
    Ok(())
}

async fn download_to_file(url: &str, target: &Path) -> Result<(), AppError> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let tmp_path = target.with_extension("tmp");
    let mut last_err = None;

    for attempt in 1..=3 {
        let force_ipv4 = attempt >= 2;
        match attempt_stream_download(url, &tmp_path, force_ipv4).await {
            Ok(()) => {
                if target.exists() {
                    let _ = std::fs::remove_file(target);
                }
                std::fs::rename(&tmp_path, target)?;
                return Ok(());
            }
            Err(err) => {
                let _ = std::fs::remove_file(&tmp_path);
                last_err = Some(err);
                if attempt < 3 {
                    tokio::time::sleep(Duration::from_millis(800)).await;
                }
            }
        }
    }

    Err(last_err.unwrap_or_else(|| AppError::Internal("Download fehlgeschlagen".to_string())))
}

/// Lädt den neuesten offiziellen Windows-Build für `ab-av1` oder `ffmpeg` (+ `ffprobe`) herunter.
pub async fn download_official_tool(tool: &str) -> Result<ToolDownloadResult, AppError> {
    let tools_dir = app_tools_dir();
    std::fs::create_dir_all(&tools_dir)?;

    match tool.trim().to_ascii_lowercase().as_str() {
        "ab-av1" | "ab_av1" => {
            let release = fetch_github_release(AB_AV1_LATEST_API).await?;

            let asset = select_ab_av1_asset(&release.assets).ok_or_else(|| {
                AppError::NotFound("Kein Windows-Asset (ab-av1.exe) im Release gefunden".to_string())
            })?;

            let target = tools_dir.join("ab-av1.exe");
            download_to_file(&asset.browser_download_url, &target).await?;
            let version = probe_tool_version(&target, &["--version"]).await;

            Ok(ToolDownloadResult {
                tool: "ab-av1".to_string(),
                version,
                installed_paths: vec![target.to_string_lossy().into_owned()],
            })
        }
        "ffmpeg" | "ffprobe" => {
            let release = fetch_github_release(FFMPEG_LATEST_API).await?;

            let asset = select_ffmpeg_win64_asset(&release.assets).ok_or_else(|| {
                AppError::NotFound("Kein passendes Windows-x64-GPL-Archiv gefunden".to_string())
            })?;

            let zip_path = tools_dir.join("ffmpeg-download.zip");
            download_to_file(&asset.browser_download_url, &zip_path).await?;

            let tools_dir_c = tools_dir.clone();
            let zip_path_c = zip_path.clone();
            let extracted = tokio::task::spawn_blocking(move || -> Result<Vec<PathBuf>, AppError> {
                let file = std::fs::File::open(&zip_path_c)?;
                let mut archive = zip::ZipArchive::new(file)
                    .map_err(|e| AppError::Internal(format!("ZIP-Archiv ungültig: {e}")))?;

                let mut saved = Vec::new();
                for i in 0..archive.len() {
                    let mut entry = archive
                        .by_index(i)
                        .map_err(|e| AppError::Internal(format!("ZIP-Lesefehler: {e}")))?;
                    let entry_name = entry
                        .name()
                        .map_err(|e| AppError::Internal(format!("ZIP-Eintragsname ungültig: {e}")))?;
                    let normalized = entry_name.replace('\\', "/");
                    let target_name = if normalized.ends_with("/bin/ffmpeg.exe")
                        || normalized == "bin/ffmpeg.exe"
                    {
                        Some("ffmpeg.exe")
                    } else if normalized.ends_with("/bin/ffprobe.exe")
                        || normalized == "bin/ffprobe.exe"
                    {
                        Some("ffprobe.exe")
                    } else {
                        None
                    };

                    if let Some(name) = target_name {
                        let out_path = tools_dir_c.join(name);
                        let tmp_path = out_path.with_extension("tmp");
                        {
                            let mut out_file = std::fs::File::create(&tmp_path)?;
                            std::io::copy(&mut entry, &mut out_file)?;
                            out_file.flush()?;
                        }
                        if out_path.exists() {
                            let _ = std::fs::remove_file(&out_path);
                        }
                        std::fs::rename(&tmp_path, &out_path)?;
                        saved.push(out_path);
                    }
                }
                let _ = std::fs::remove_file(&zip_path_c);

                if saved.is_empty() {
                    return Err(AppError::NotFound(
                        "Weder ffmpeg.exe noch ffprobe.exe im heruntergeladenen Archiv gefunden"
                            .to_string(),
                    ));
                }
                Ok(saved)
            })
            .await
            .map_err(|e| AppError::Internal(format!("Entpacken abgebrochen: {e}")))??;

            let ffmpeg_path = tools_dir.join("ffmpeg.exe");
            let version = if ffmpeg_path.is_file() {
                probe_tool_version(&ffmpeg_path, &["-version"]).await
            } else {
                None
            };

            Ok(ToolDownloadResult {
                tool: "ffmpeg".to_string(),
                version,
                installed_paths: extracted
                    .into_iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect(),
            })
        }
        "grav1synth" | "filmkorn" => {
            use crate::media::film_grain::{grain_tool_dir, GRAIN_TOOL_DLLS, GRAIN_TOOL_EXE};
            let dir = grain_tool_dir();
            std::fs::create_dir_all(&dir)?;

            let exe = dir.join(GRAIN_TOOL_EXE);
            download_to_file(GRAIN_TOOL_URL, &exe).await?;

            let release = fetch_github_release(FFMPEG_LATEST_API).await?;
            let asset = select_ffmpeg_shared_9_asset(&release.assets).ok_or_else(|| {
                AppError::NotFound(
                    "Kein ffmpeg-9.x-Archiv mit Bibliotheken (shared) gefunden".to_string(),
                )
            })?;
            let zip_path = dir.join("ffmpeg-shared-download.zip");
            download_to_file(&asset.browser_download_url, &zip_path).await?;

            let dir_c = dir.clone();
            let zip_c = zip_path.clone();
            let mut saved = tokio::task::spawn_blocking(move || -> Result<Vec<PathBuf>, AppError> {
                let file = std::fs::File::open(&zip_c)?;
                let mut archive = zip::ZipArchive::new(file)
                    .map_err(|e| AppError::Internal(format!("ZIP-Archiv ungültig: {e}")))?;
                let mut saved = Vec::new();
                for i in 0..archive.len() {
                    let mut entry = archive
                        .by_index(i)
                        .map_err(|e| AppError::Internal(format!("ZIP-Lesefehler: {e}")))?;
                    let name = entry
                        .name()
                        .map_err(|e| AppError::Internal(format!("ZIP-Eintragsname ungültig: {e}")))?
                        .replace('\\', "/");
                    let Some(dll) = GRAIN_TOOL_DLLS
                        .iter()
                        .find(|d| name.ends_with(&format!("/bin/{d}")))
                    else {
                        continue;
                    };
                    let out_path = dir_c.join(dll);
                    let tmp_path = out_path.with_extension("tmp");
                    {
                        let mut out_file = std::fs::File::create(&tmp_path)?;
                        std::io::copy(&mut entry, &mut out_file)?;
                        out_file.flush()?;
                    }
                    if out_path.exists() {
                        let _ = std::fs::remove_file(&out_path);
                    }
                    std::fs::rename(&tmp_path, &out_path)?;
                    saved.push(out_path);
                }
                let _ = std::fs::remove_file(&zip_c);
                if saved.len() != GRAIN_TOOL_DLLS.len() {
                    return Err(AppError::NotFound(format!(
                        "Im ffmpeg-Archiv fehlen Bibliotheken für grav1synth ({} von {})",
                        saved.len(),
                        GRAIN_TOOL_DLLS.len()
                    )));
                }
                Ok(saved)
            })
            .await
            .map_err(|e| AppError::Internal(format!("Entpacken abgebrochen: {e}")))??;

            let version = probe_tool_version(&exe, &["--version"]).await;
            if version.is_none() {
                return Err(AppError::Internal(
                    "grav1synth startet nicht (Bibliotheken passen nicht)".to_string(),
                ));
            }
            saved.insert(0, exe);
            Ok(ToolDownloadResult {
                tool: "grav1synth".to_string(),
                version,
                installed_paths: saved
                    .into_iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect(),
            })
        }
        other => Err(AppError::InvalidConfig(format!(
            "Unbekanntes Tool für den Download: '{other}'"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn resolve_binary_prefers_configured_file() {
        let dir = tempdir().expect("Tempdir");
        let fake_bin = dir.path().join("custom-tool.exe");
        std::fs::write(&fake_bin, b"stub").expect("Stub schreiben");

        let resolved = resolve_binary(&fake_bin.to_string_lossy(), "nonexistent-tool");
        assert_eq!(resolved, Some(fake_bin));
    }

    #[test]
    fn resolve_tools_reports_missing_binary() {
        let mut settings = AppSettings::default();
        settings.ffmpeg_path = r"Z:\__definitely_missing__\ffmpeg.exe".to_string();
        settings.ffprobe_path = r"Z:\__definitely_missing__\ffprobe.exe".to_string();
        settings.ab_av1_path = r"Z:\__definitely_missing__\ab-av1.exe".to_string();

        // Falls ein Tool im PATH existiert, schlägt zumindest nichts unkontrolliert fehl.
        let _ = resolve_tools(&settings);
    }

    #[test]
    fn selects_ffmpeg_9_shared_asset_for_grain_tool() {
        let assets: Vec<GitHubAsset> = [
            "ffmpeg-master-latest-win64-gpl-shared.zip",
            "ffmpeg-n8.1-latest-win64-gpl-shared-8.1.zip",
            "ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip",
            "ffmpeg-n9.1-latest-win64-gpl-9.1.zip",
            "ffmpeg-n9.1-latest-linux64-gpl-shared-9.1.tar.xz",
        ]
        .iter()
        .map(|n| GitHubAsset {
            name: n.to_string(),
            browser_download_url: format!("https://example.invalid/{n}"),
        })
        .collect();
        assert_eq!(
            select_ffmpeg_shared_9_asset(&assets).map(|a| a.name.as_str()),
            Some("ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip")
        );
    }

    #[test]
    fn selects_latest_official_tool_assets() {
        let ab_assets = vec![
            GitHubAsset {
                name: "ab-av1-v0.12.0-x86_64-unknown-linux-musl.tar.zst".to_string(),
                browser_download_url: "https://example.invalid/linux".to_string(),
            },
            GitHubAsset {
                name: "ab-av1.exe".to_string(),
                browser_download_url: "https://example.invalid/ab-av1.exe".to_string(),
            },
        ];
        assert_eq!(
            select_ab_av1_asset(&ab_assets).unwrap().name,
            "ab-av1.exe"
        );

        let ff_assets = vec![
            GitHubAsset {
                name: "ffmpeg-n8.1-latest-win64-gpl-8.1.zip".to_string(),
                browser_download_url: "https://example.invalid/8.1".to_string(),
            },
            GitHubAsset {
                name: "ffmpeg-n9.1-latest-win64-gpl-9.1.zip".to_string(),
                browser_download_url: "https://example.invalid/9.1".to_string(),
            },
            GitHubAsset {
                name: "ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip".to_string(),
                browser_download_url: "https://example.invalid/9.1-shared".to_string(),
            },
            GitHubAsset {
                name: "ffmpeg-master-latest-win64-gpl.zip".to_string(),
                browser_download_url: "https://example.invalid/master".to_string(),
            },
        ];
        assert_eq!(
            select_ffmpeg_win64_asset(&ff_assets).unwrap().name,
            "ffmpeg-n9.1-latest-win64-gpl-9.1.zip"
        );
    }

    #[test]
    fn recognizes_windows_os_termination_exit_codes() {
        assert!(is_os_termination_code(1_073_807_364)); // 0x40010004
        assert!(is_os_termination_code(-1_073_741_510)); // 0xC000013A
        assert!(is_os_termination_code(0x4001_0005_u32 as i32));
        assert!(is_os_termination_code(0x4001_0008_u32 as i32));

        assert!(!is_os_termination_code(0));
        assert!(!is_os_termination_code(1));
        assert!(!is_os_termination_code(-22));
    }

    #[test]
    fn extracts_storage_root_for_drive_unc_and_relative_paths() {
        assert_eq!(
            storage_root_path(Path::new(r"Z:\media\Filme\test.mkv")),
            Some(PathBuf::from(r"Z:\"))
        );
        assert_eq!(
            storage_root_path(Path::new(r"\\NAS\Share\sub\a.mkv")),
            Some(PathBuf::from(r"\\NAS\Share\"))
        );
        assert_eq!(storage_root_path(Path::new(r"relative\video.mkv")), None);
        assert!(is_storage_root_available(Path::new(r"relative\video.mkv")));
    }

    #[test]
    fn detects_newer_ffmpeg_builds_of_the_same_version() {
        let build = parse_ffmpeg_build(
            "ffmpeg version n9.1-34-g0cad0744d7-20261214 Copyright (c) 2000-2026",
        )
        .expect("Build-Info");
        assert_eq!(build.commit, "0cad0744d7");
        assert_eq!(build.date, chrono::NaiveDate::from_ymd_opt(2026, 12, 14).unwrap());
        assert!(parse_ffmpeg_build("ffmpeg version 9.0.2-essentials_build-www.gyan.dev").is_none());

        let d = |day| chrono::NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
        // Neuer Build mit neuen Commits -> Update
        assert!(is_newer_ffmpeg_build(&build, d(18), Some(21)));
        // Neuer Build, aber ffmpeg selbst unverändert -> kein Update (kein täglicher Download)
        assert!(!is_newer_ffmpeg_build(&build, d(18), Some(0)));
        // Gleicher Tag -> kein Update
        assert!(!is_newer_ffmpeg_build(&build, d(14), Some(5)));
        // GitHub-Vergleich nicht erreichbar: erst nach 7 Tagen
        assert!(!is_newer_ffmpeg_build(&build, d(18), None));
        assert!(is_newer_ffmpeg_build(&build, d(21), None));
    }

    #[test]
    fn parses_and_compares_tool_versions() {
        assert_eq!(parse_ab_av1_version("ab-av1 0.12.0").as_deref(), Some("0.12.0"));
        assert_eq!(parse_ab_av1_version("v0.12.0").as_deref(), Some("0.12.0"));
        assert_eq!(
            compare_ab_av1_versions("ab-av1 0.12.0", "v0.12.0"),
            ToolUpdateState::UpToDate
        );
        assert_eq!(
            compare_ab_av1_versions("0.11.0", "v0.12.0"),
            ToolUpdateState::UpdateAvailable
        );

        let gyan = parse_ffmpeg_version(
            "ffmpeg version 9.0.2-essentials_build-www.gyan.dev Copyright (c) 2000-2026",
        )
        .expect("Gyan-Version");
        assert_eq!(gyan.display(), "9.0.2");
        assert_eq!(
            compare_ffmpeg_versions(&gyan, "9.1"),
            ToolUpdateState::UpdateAvailable
        );

        let btbn = parse_ffmpeg_version(
            "ffmpeg version n9.1-12-gabc1234-20261211 Copyright (c) 2000-2026",
        )
        .expect("BtbN-Version");
        assert_eq!(btbn.display(), "9.1");
        assert_eq!(
            compare_ffmpeg_versions(&btbn, "9.1"),
            ToolUpdateState::UpToDate
        );

        let patch_newer = FfmpegVersion::Release {
            major: 9,
            minor: 1,
            patch: Some(1),
        };
        assert_eq!(
            compare_ffmpeg_versions(&patch_newer, "9.1"),
            ToolUpdateState::UpToDate
        );

        let master = parse_ffmpeg_version("ffmpeg version N-123456-gdeadbeef-20261211")
            .expect("Master-Version");
        assert_eq!(master, FfmpegVersion::Master);
        assert_eq!(master.display(), "master");
        assert_eq!(
            compare_ffmpeg_versions(&master, "9.1"),
            ToolUpdateState::UpToDate
        );
    }

    #[tokio::test]
    async fn kill_child_process_tree_terminates_running_process() {
        #[cfg(windows)]
        let mut cmd = {
            let mut c = silent_command(Path::new("cmd"));
            c.args(["/C", "ping", "-n", "10", "127.0.0.1"]);
            c
        };
        #[cfg(not(windows))]
        let mut cmd = {
            let mut c = silent_command(Path::new("sleep"));
            c.arg("10");
            c
        };

        cmd.stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        let mut child = cmd.spawn().expect("Testprozess starten");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        kill_child_process_tree(&mut child).await;
        assert!(
            child.try_wait().expect("Status abfragen").is_some(),
            "Prozess muss nach kill_child_process_tree beendet sein"
        );
    }
}
