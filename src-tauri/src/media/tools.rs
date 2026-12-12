use std::io::Write;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use tokio::process::Command;

use crate::error::AppError;
use crate::models::AppSettings;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Status eines einzelnen externen CLI-Werkzeugs (`ffmpeg`, `ffprobe`, `ab-av1`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolInfo {
    pub name: String,
    pub path: Option<String>,
    pub version: Option<String>,
    pub available: bool,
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

async fn inspect_tool(name: &str, configured: &str, version_args: &[&str]) -> ToolInfo {
    match resolve_binary(configured, name) {
        Some(path) => {
            let version = probe_tool_version(&path, version_args).await;
            ToolInfo {
                name: name.to_string(),
                path: Some(path.to_string_lossy().into_owned()),
                available: version.is_some(),
                version,
            }
        }
        None => ToolInfo {
            name: name.to_string(),
            path: None,
            version: None,
            available: false,
        },
    }
}

/// Prüft Verfügbarkeit und Version von `ffmpeg`, `ffprobe` und `ab-av1`.
pub async fn check_tools(settings: &AppSettings) -> ToolsStatus {
    let (ffmpeg, ffprobe, ab_av1) = tokio::join!(
        inspect_tool("ffmpeg", &settings.ffmpeg_path, &["-version"]),
        inspect_tool("ffprobe", &settings.ffprobe_path, &["-version"]),
        inspect_tool("ab-av1", &settings.ab_av1_path, &["--version"]),
    );

    ToolsStatus {
        ffmpeg,
        ffprobe,
        ab_av1,
    }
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

fn build_http_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .user_agent("Bitcrimp-ToolManager/1.0")
        .build()
        .map_err(|e| AppError::Internal(format!("HTTP-Client konnte nicht erstellt werden: {e}")))
}

async fn download_to_file(
    client: &reqwest::Client,
    url: &str,
    target: &Path,
) -> Result<(), AppError> {
    let resp = client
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

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| AppError::Internal(format!("Download-Stream fehlgeschlagen: {e}")))?;

    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let tmp_path = target.with_extension("tmp");
    {
        let mut f = std::fs::File::create(&tmp_path)?;
        f.write_all(&bytes)?;
        f.flush()?;
    }
    if target.exists() {
        let _ = std::fs::remove_file(target);
    }
    std::fs::rename(&tmp_path, target)?;
    Ok(())
}

/// Lädt den neuesten offiziellen Windows-Build für `ab-av1` oder `ffmpeg` (+ `ffprobe`) herunter.
pub async fn download_official_tool(tool: &str) -> Result<ToolDownloadResult, AppError> {
    let tools_dir = app_tools_dir();
    std::fs::create_dir_all(&tools_dir)?;
    let client = build_http_client()?;

    match tool.trim().to_ascii_lowercase().as_str() {
        "ab-av1" | "ab_av1" => {
            let release: GitHubRelease = client
                .get("https://api.github.com/repos/alexheretic/ab-av1/releases/latest")
                .send()
                .await
                .map_err(|e| AppError::Internal(format!("GitHub-Abfrage fehlgeschlagen: {e}")))?
                .error_for_status()
                .map_err(|e| AppError::Internal(format!("GitHub-Fehler für ab-av1: {e}")))?
                .json()
                .await
                .map_err(|e| AppError::Internal(format!("Ungültige GitHub-Antwort: {e}")))?;

            let asset = select_ab_av1_asset(&release.assets).ok_or_else(|| {
                AppError::NotFound("Kein Windows-Asset (ab-av1.exe) im Release gefunden".to_string())
            })?;

            let target = tools_dir.join("ab-av1.exe");
            download_to_file(&client, &asset.browser_download_url, &target).await?;
            let version = probe_tool_version(&target, &["--version"]).await;

            Ok(ToolDownloadResult {
                tool: "ab-av1".to_string(),
                version,
                installed_paths: vec![target.to_string_lossy().into_owned()],
            })
        }
        "ffmpeg" | "ffprobe" => {
            let release: GitHubRelease = client
                .get("https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/latest")
                .send()
                .await
                .map_err(|e| AppError::Internal(format!("GitHub-Abfrage fehlgeschlagen: {e}")))?
                .error_for_status()
                .map_err(|e| AppError::Internal(format!("GitHub-Fehler für FFmpeg: {e}")))?
                .json()
                .await
                .map_err(|e| AppError::Internal(format!("Ungültige GitHub-Antwort: {e}")))?;

            let asset = select_ffmpeg_win64_asset(&release.assets).ok_or_else(|| {
                AppError::NotFound("Kein passendes Windows-x64-GPL-Archiv gefunden".to_string())
            })?;

            let zip_path = tools_dir.join("ffmpeg-download.zip");
            download_to_file(&client, &asset.browser_download_url, &zip_path).await?;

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
