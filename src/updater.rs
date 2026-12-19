use std::path::PathBuf;
use std::process::Command;

use reqwest::header::{ACCEPT, USER_AGENT};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

const LATEST_JSON_URL: &str =
    "https://github.com/Sonnyvitus/Bitcrimp/releases/latest/download/latest.json";
const GITHUB_RELEASES_API_URL: &str =
    "https://api.github.com/repos/Sonnyvitus/Bitcrimp/releases/latest";

/// Verfügbares GitHub-Release-Update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailableUpdate {
    pub version: String,
    pub pub_date: Option<String>,
    pub notes: String,
    pub download_url: String,
    pub sha256: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NativeLatestManifest {
    version: String,
    #[serde(default)]
    pub_date: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    platforms: Option<std::collections::HashMap<String, PlatformEntry>>,
}

#[derive(Debug, Deserialize)]
struct PlatformEntry {
    url: String,
}

#[derive(Debug, Deserialize)]
struct GitHubReleaseApi {
    tag_name: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

/// Vergleicht zwei SemVer-Strings (optional mit führendem `v`) und prüft, ob `candidate > current`.
pub fn is_newer_version(current_raw: &str, candidate_raw: &str) -> Result<bool, String> {
    let cur_clean = current_raw.trim().trim_start_matches(['v', 'V']);
    let cand_clean = candidate_raw.trim().trim_start_matches(['v', 'V']);
    let current = Version::parse(cur_clean)
        .map_err(|e| format!("Ungültige aktuelle Version '{current_raw}': {e}"))?;
    let candidate = Version::parse(cand_clean)
        .map_err(|e| format!("Ungültige Release-Version '{candidate_raw}': {e}"))?;
    Ok(candidate > current)
}

/// Parst sowohl das neue native `latest.json`-Format als auch das frühere Tauri-`latest.json`.
pub fn parse_latest_manifest(json_str: &str) -> Result<AvailableUpdate, String> {
    let parsed: NativeLatestManifest =
        serde_json::from_str(json_str).map_err(|e| format!("Manifest-JSON ungültig: {e}"))?;
    let version = parsed.version.trim().trim_start_matches(['v', 'V']).to_string();

    let download_url = if let Some(url) = parsed.url.filter(|u| !u.trim().is_empty()) {
        url
    } else if let Some(platforms) = parsed.platforms {
        platforms
            .get("windows-x86_64")
            .map(|p| p.url.clone())
            .ok_or_else(|| "Manifest enthält keine Windows-x64-Download-URL".to_string())?
    } else {
        return Err("Manifest enthält keine Download-URL".to_string());
    };

    Ok(AvailableUpdate {
        version,
        pub_date: parsed.pub_date,
        notes: parsed.notes.unwrap_or_default(),
        download_url,
        sha256: parsed.sha256.map(|s| s.trim().to_ascii_lowercase()),
    })
}

fn build_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| format!("HTTP-Client konnte nicht erstellt werden: {e}"))
}

/// Prüft auf GitHub Releases, ob eine neuere Version als `current_version` vorliegt.
pub async fn check_for_update(current_version: &str) -> Result<Option<AvailableUpdate>, String> {
    let client = build_client()?;
    let ua = format!("Bitcrimp/{current_version}");

    let manifest_resp = client
        .get(LATEST_JSON_URL)
        .header(USER_AGENT, &ua)
        .header(ACCEPT, "application/json")
        .send()
        .await;

    let candidate = match manifest_resp {
        Ok(resp) if resp.status().is_success() => {
            let text = resp
                .text()
                .await
                .map_err(|e| format!("Update-Manifest konnte nicht gelesen werden: {e}"))?;
            parse_latest_manifest(&text)?
        }
        _ => {
            // Fallback auf GitHub Releases API (z. B. wenn latest.json noch nicht existiert)
            let api_resp = client
                .get(GITHUB_RELEASES_API_URL)
                .header(USER_AGENT, &ua)
                .header(ACCEPT, "application/vnd.github+json")
                .send()
                .await
                .map_err(|e| format!("GitHub-Abfrage fehlgeschlagen: {e}"))?;

            if !api_resp.status().is_success() {
                return Err(format!(
                    "GitHub Release-Check HTTP {}",
                    api_resp.status().as_u16()
                ));
            }

            let release: GitHubReleaseApi = api_resp
                .json()
                .await
                .map_err(|e| format!("GitHub-Release-Antwort ungültig: {e}"))?;
            let installer_asset = release
                .assets
                .iter()
                .find(|a| {
                    let lower = a.name.to_ascii_lowercase();
                    lower.ends_with("x64-setup.exe") || lower.ends_with(".exe")
                })
                .ok_or_else(|| "Kein Windows-Installer im neuesten Release gefunden".to_string())?;

            AvailableUpdate {
                version: release
                    .tag_name
                    .trim()
                    .trim_start_matches(['v', 'V'])
                    .to_string(),
                pub_date: release.published_at,
                notes: release.body.unwrap_or_default(),
                download_url: installer_asset.browser_download_url.clone(),
                sha256: None,
            }
        }
    };

    if is_newer_version(current_version, &candidate.version)? {
        Ok(Some(candidate))
    } else {
        Ok(None)
    }
}

/// Berechnet den SHA-256-Hex-Digest von Rohdaten (Kleinbuchstaben).
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

/// Lädt das Installer-Binary (mit 1× Retry bei Netzwerkfehler), prüft optional SHA-256
/// und startet den NSIS-Installer im Silent-Update-Modus (`/S`).
pub async fn download_and_launch_installer<F>(
    update: &AvailableUpdate,
    mut on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(f32),
{
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| format!("HTTP-Client konnte nicht erstellt werden: {e}"))?;
    let ua = format!("Bitcrimp/{}", env!("CARGO_PKG_VERSION"));

    remove_old_installers(&update.version);
    let temp_path = std::env::temp_dir().join(format!("Bitcrimp-Update-{}.exe", update.version));
    let mut last_err = String::new();

    for attempt in 1..=2 {
        on_progress(0.0);
        match attempt_download(&client, &ua, &update.download_url, &temp_path, &mut on_progress)
            .await
        {
            Ok(()) => {
                if let Some(expected_hash) = &update.sha256 {
                    let bytes = tokio::fs::read(&temp_path)
                        .await
                        .map_err(|e| format!("Installer konnte nicht gelesen werden: {e}"))?;
                    let actual_hash = sha256_hex(&bytes);
                    if !actual_hash.eq_ignore_ascii_case(expected_hash) {
                        let _ = tokio::fs::remove_file(&temp_path).await;
                        return Err(format!(
                            "SHA-256-Prüfsumme stimmt nicht überein (erwartet {expected_hash}, erhalten {actual_hash})"
                        ));
                    }
                }
                on_progress(100.0);
                launch_installer(&temp_path)?;
                return Ok(temp_path);
            }
            Err(err) => {
                last_err = err;
                let _ = tokio::fs::remove_file(&temp_path).await;
                if attempt < 2 {
                    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
                }
            }
        }
    }

    Err(last_err)
}

async fn attempt_download<F>(
    client: &reqwest::Client,
    user_agent: &str,
    url: &str,
    dest: &PathBuf,
    on_progress: &mut F,
) -> Result<(), String>
where
    F: FnMut(f32),
{
    let mut resp = client
        .get(url)
        .header(USER_AGENT, user_agent)
        .send()
        .await
        .map_err(|e| format!("Download fehlgeschlagen: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Download HTTP {}", resp.status().as_u16()));
    }

    let total_bytes = resp.content_length().unwrap_or(0);
    let mut downloaded: u64 = 0;

    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| format!("Temp-Datei konnte nicht angelegt werden: {e}"))?;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Download-Stream abgebrochen: {e}"))?
    {
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Schreibfehler beim Download: {e}"))?;
        downloaded += chunk.len() as u64;
        if total_bytes > 0 {
            let pct = ((downloaded as f64 / total_bytes as f64) * 100.0).clamp(0.0, 100.0) as f32;
            on_progress(pct);
        }
    }

    file.flush()
        .await
        .map_err(|e| format!("Datei-Flush fehlgeschlagen: {e}"))?;
    Ok(())
}

/// Entfernt Installer früherer Updates aus dem Temp-Ordner (je ~7 MB, sammelten sich sonst an).
fn remove_old_installers(current_version: &str) {
    let keep = format!("Bitcrimp-Update-{current_version}.exe");
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if name.starts_with("Bitcrimp-Update-") && name.ends_with(".exe") && name != keep {
            let _ = std::fs::remove_file(&path);
        } else if name.starts_with("Bitcrimp-") && name.contains("-updater-") && path.is_dir() {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

fn launch_installer(installer_path: &PathBuf) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new(installer_path)
            .arg("/S")
            .arg("/AUTOSTART")
            .spawn()
            .map_err(|e| format!("Installer konnte nicht gestartet werden: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = installer_path;
        Err("Installer-Start wird nur unter Windows unterstützt".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix_and_ordering() {
        assert!(is_newer_version("1.1.4", "1.1.5").unwrap());
        assert!(is_newer_version("1.1.4", "v1.2.0").unwrap());
        assert!(!is_newer_version("1.1.4", "1.1.4").unwrap());
        assert!(!is_newer_version("1.2.0", "1.1.9").unwrap());
    }

    #[test]
    fn parses_native_and_legacy_latest_manifests() {
        let native_json = r#"{
            "version": "v1.2.0",
            "pub_date": "2026-12-12T10:00:00Z",
            "notes": "Native Rust UI",
            "url": "https://example.com/Bitcrimp_1.2.0_x64-setup.exe",
            "sha256": "ABCDEF0123456789"
        }"#;
        let native = parse_latest_manifest(native_json).unwrap();
        assert_eq!(native.version, "1.2.0");
        assert_eq!(native.sha256.as_deref(), Some("abcdef0123456789"));
        assert_eq!(native.notes, "Native Rust UI");

        let legacy_json = r#"{
            "version": "1.1.5",
            "notes": "Patch",
            "platforms": {
                "windows-x86_64": {
                    "url": "https://example.com/Bitcrimp_1.1.5_x64-setup.exe"
                }
            }
        }"#;
        let legacy = parse_latest_manifest(legacy_json).unwrap();
        assert_eq!(legacy.version, "1.1.5");
        assert_eq!(
            legacy.download_url,
            "https://example.com/Bitcrimp_1.1.5_x64-setup.exe"
        );
        assert!(legacy.sha256.is_none());
    }

    #[test]
    fn computes_exact_sha256_hex() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"bitcrimp"),
            "b0833a756535051b36a741cdd3926b46d6bd1e4e0be6e5539db6702d38c4df14"
        );
    }
}
