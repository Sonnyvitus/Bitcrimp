use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::models::{AppSettings, OutputFormat, StagingLocation, VideoCodec};

const JOB_DIR_PREFIX: &str = "mp_job_";

/// Verfügbarer und gesamter Speicherplatz eines Laufwerks oder Pfads.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiskSpace {
    pub available_bytes: u64,
    pub total_bytes: u64,
}

/// Bericht über das Aufräumen verwaister temporärer Arbeitsordner.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CleanupReport {
    pub removed_dirs: usize,
    pub freed_bytes: u64,
    pub errors: Vec<String>,
}

#[derive(Debug, Default)]
struct StagingReservations {
    ram_reserved_bytes: u64,
    ssd_reserved_bytes: u64,
    /// Ordnernamen laufender Jobs. Die Temp-Bereinigung lässt sie in Ruhe.
    active_dirs: HashSet<OsString>,
}

/// Verwaltet RAM-Disk-Vorladen mit atomarer Platzprüfung und automatischem SSD-Fallback.
#[derive(Debug, Default)]
pub struct StagingManager {
    reservations: Mutex<StagingReservations>,
}

/// Aktive Reservierung eines temporären Job-Ordners (gibt Platz bei `Drop` frei).
#[derive(Debug)]
pub struct StagingLease {
    manager: Arc<StagingManager>,
    job_dir: PathBuf,
    location: StagingLocation,
    reserved_bytes: u64,
    released: bool,
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetDiskFreeSpaceExW(
        lp_directory_name: *const u16,
        lp_free_bytes_available_to_caller: *mut u64,
        lp_total_number_of_bytes: *mut u64,
        lp_total_number_of_free_bytes: *mut u64,
    ) -> i32;
}

fn nearest_existing_ancestor(path: &Path) -> Option<PathBuf> {
    let mut current = Some(path);
    while let Some(p) = current {
        if p.exists() {
            return Some(p.to_path_buf());
        }
        current = p.parent();
    }
    None
}

/// Ermittelt atomar freien und gesamten Speicherplatz für `path` (inkl. RAM-Disks & UNC-Pfade).
pub fn query_disk_space(path: &Path) -> Result<DiskSpace, AppError> {
    let probe_path = nearest_existing_ancestor(path).ok_or_else(|| {
        AppError::NotFound(format!(
            "Kein erreichbarer Überordner für '{}' gefunden",
            path.display()
        ))
    })?;

    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let mut wide: Vec<u16> = probe_path.as_os_str().encode_wide().collect();
        wide.push(0);

        let mut available = 0_u64;
        let mut total = 0_u64;
        let mut free_total = 0_u64;

        let ok = unsafe {
            GetDiskFreeSpaceExW(wide.as_ptr(), &mut available, &mut total, &mut free_total)
        };
        if ok == 0 {
            return Err(AppError::Io(std::io::Error::last_os_error()));
        }

        Ok(DiskSpace {
            available_bytes: available,
            total_bytes: total,
        })
    }

    #[cfg(not(windows))]
    {
        let _ = probe_path;
        Err(AppError::Internal(
            "Speicherplatzabfrage wird primär unter Windows unterstützt".to_string(),
        ))
    }
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let mut total = 0_u64;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total = total.saturating_add(dir_size_bytes(&p));
            } else if let Ok(meta) = entry.metadata() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

impl StagingManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reserviert atomar einen Arbeitsordner auf der RAM-Disk oder weicht auf die SSD aus.
    pub fn allocate_job_dir(
        self: &Arc<Self>,
        job_id: &str,
        source_size_bytes: u64,
        estimated_output_bytes: u64,
        settings: &AppSettings,
    ) -> Result<StagingLease, AppError> {
        let reserve_bytes = settings.ramdisk_reserve_mb.saturating_mul(1024 * 1024);
        let required_bytes = source_size_bytes
            .saturating_add(estimated_output_bytes)
            .saturating_add(reserve_bytes);

        let mut guard = self
            .reservations
            .lock()
            .map_err(|_| AppError::Internal("Staging-Lock ist beschädigt".to_string()))?;

        let folder_name = format!("{JOB_DIR_PREFIX}{job_id}");

        let ram_trimmed = settings.ramdisk_path.trim();
        if !ram_trimmed.is_empty() {
            let ram_root = Path::new(ram_trimmed);
            if let Ok(space) = query_disk_space(ram_root)
                && space.available_bytes
                    >= guard.ram_reserved_bytes.saturating_add(required_bytes)
            {
                let job_dir = ram_root.join(&folder_name);
                if std::fs::create_dir_all(&job_dir).is_ok() {
                    guard.ram_reserved_bytes =
                        guard.ram_reserved_bytes.saturating_add(required_bytes);
                    guard.active_dirs.insert(folder_name.into());
                    return Ok(StagingLease {
                        manager: Arc::clone(self),
                        job_dir,
                        location: StagingLocation::Ram,
                        reserved_bytes: required_bytes,
                        released: false,
                    });
                }
            }
        }

        let ssd_trimmed = settings.ssd_fallback_path.trim();
        if ssd_trimmed.is_empty() {
            return Err(AppError::InvalidConfig(
                "Kein gültiger RAM-Disk- oder SSD-Fallback-Pfad konfiguriert".to_string(),
            ));
        }

        let ssd_root = Path::new(ssd_trimmed);
        if let Ok(space) = query_disk_space(ssd_root) {
            let min_needed = source_size_bytes.saturating_add(estimated_output_bytes);
            if space.available_bytes < guard.ssd_reserved_bytes.saturating_add(min_needed) {
                return Err(AppError::Io(std::io::Error::other(format!(
                    "Weder auf RAM-Disk noch auf SSD '{}' ist genügend freier Speicherplatz vorhanden",
                    ssd_root.display()
                ))));
            }
        }

        let job_dir = ssd_root.join(&folder_name);
        std::fs::create_dir_all(&job_dir)?;
        guard.ssd_reserved_bytes = guard.ssd_reserved_bytes.saturating_add(required_bytes);
        guard.active_dirs.insert(folder_name.into());

        Ok(StagingLease {
            manager: Arc::clone(self),
            job_dir,
            location: StagingLocation::Ssd,
            reserved_bytes: required_bytes,
            released: false,
        })
    }

    fn release_reservation(&self, location: StagingLocation, bytes: u64, job_dir: &Path) {
        if let Ok(mut guard) = self.reservations.lock() {
            if let Some(name) = job_dir.file_name() {
                guard.active_dirs.remove(name);
            }
            match location {
                StagingLocation::Ram => {
                    guard.ram_reserved_bytes = guard.ram_reserved_bytes.saturating_sub(bytes);
                }
                StagingLocation::Ssd => {
                    guard.ssd_reserved_bytes = guard.ssd_reserved_bytes.saturating_sub(bytes);
                }
            }
        }
    }

    pub fn current_reservations(&self) -> (u64, u64) {
        self.reservations
            .lock()
            .map(|g| (g.ram_reserved_bytes, g.ssd_reserved_bytes))
            .unwrap_or((0, 0))
    }

    /// Räumt verwaiste `mp_job_*`-Ordner auf RAM-Disk und SSD auf (z. B. nach Absturz/Abbruch).
    /// Ordner laufender Jobs bleiben stehen.
    pub fn cleanup_orphaned_temp_dirs(
        &self,
        ramdisk_path: &str,
        ssd_fallback_path: &str,
    ) -> CleanupReport {
        let mut report = CleanupReport::default();

        for raw_root in [ramdisk_path.trim(), ssd_fallback_path.trim()] {
            if raw_root.is_empty() {
                continue;
            }
            let root = Path::new(raw_root);
            if !root.is_dir() {
                continue;
            }

            let entries = match std::fs::read_dir(root) {
                Ok(e) => e,
                Err(err) => {
                    report
                        .errors
                        .push(format!("Konnte '{}' nicht lesen: {err}", root.display()));
                    continue;
                }
            };

            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if path.is_dir() && name_str.starts_with(JOB_DIR_PREFIX) {
                    // Sperre halten, damit nicht gleichzeitig ein Job diesen Ordner belegt.
                    let Ok(guard) = self.reservations.lock() else {
                        continue;
                    };
                    if guard.active_dirs.contains(&name) {
                        continue;
                    }
                    let size = dir_size_bytes(&path);
                    match std::fs::remove_dir_all(&path) {
                        Ok(()) => {
                            report.removed_dirs += 1;
                            report.freed_bytes = report.freed_bytes.saturating_add(size);
                        }
                        Err(err) => {
                            report.errors.push(format!(
                                "Konnte Temp-Ordner '{}' nicht löschen: {err}",
                                path.display()
                            ));
                        }
                    }
                }
            }
        }

        report
    }
}

impl StagingLease {
    pub fn location(&self) -> StagingLocation {
        self.location
    }

    pub fn job_dir(&self) -> &Path {
        &self.job_dir
    }

    pub fn staged_input_path(&self, file_name: &str) -> PathBuf {
        self.job_dir.join(format!("src_{file_name}"))
    }

    pub fn staged_clean_input_path(&self, file_stem: &str) -> PathBuf {
        self.job_dir.join(format!("clean_{file_stem}.mkv"))
    }

    pub fn staged_output_path(
        &self,
        file_stem: &str,
        codec: VideoCodec,
        format: OutputFormat,
    ) -> PathBuf {
        self.job_dir
            .join(format!("{file_stem}.{}.{}", codec.as_str(), format.extension()))
    }

    pub fn ab_av1_temp_dir(&self) -> PathBuf {
        self.job_dir.join("ab_av1_samples")
    }

    /// Löscht die lokale Quellkopie sofort nach abgeschlossenem Encode.
    pub fn remove_staged_input(&self, staged_input: &Path) {
        if staged_input.exists() {
            let _ = std::fs::remove_file(staged_input);
        }
    }

    /// Entfernt den gesamten Job-Ordner und gibt die Speicherreservierung frei.
    pub fn cleanup(mut self) -> Result<(), AppError> {
        let res = if self.job_dir.exists() {
            std::fs::remove_dir_all(&self.job_dir)
        } else {
            Ok(())
        };
        self.manager
            .release_reservation(self.location, self.reserved_bytes, &self.job_dir);
        self.released = true;
        res.map_err(AppError::from)
    }
}

impl Drop for StagingLease {
    fn drop(&mut self) {
        if !self.released {
            if self.job_dir.exists() {
                let _ = std::fs::remove_dir_all(&self.job_dir);
            }
            self.manager
                .release_reservation(self.location, self.reserved_bytes, &self.job_dir);
            self.released = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn queries_disk_space_and_falls_back_to_ssd_when_ram_too_small() {
        let ram_dir = tempdir().expect("RAM-Tempdir");
        let ssd_dir = tempdir().expect("SSD-Tempdir");

        let space = query_disk_space(ram_dir.path()).expect("Speicherabfrage");
        assert!(space.total_bytes > 0);

        let manager = Arc::new(StagingManager::new());

        // Normale Größe -> sollte RAM wählen
        let mut settings = AppSettings::default();
        settings.ramdisk_path = ram_dir.path().to_string_lossy().into_owned();
        settings.ssd_fallback_path = ssd_dir.path().to_string_lossy().into_owned();
        settings.ramdisk_reserve_mb = 1;

        let lease_ram = manager
            .allocate_job_dir("job1", 1024, 512, &settings)
            .expect("RAM-Lease");
        assert_eq!(lease_ram.location(), StagingLocation::Ram);
        assert!(lease_ram.job_dir().exists());
        lease_ram.cleanup().expect("Cleanup ok");
        assert_eq!(manager.current_reservations(), (0, 0));

        // Unmöglich große Reserve -> fällt auf SSD zurück (wenn SSD ausreichend Platz für Datei hat)
        settings.ramdisk_reserve_mb = 1_000_000_000;
        let lease_ssd = manager
            .allocate_job_dir("job2", 1024, 512, &settings)
            .expect("SSD-Fallback-Lease");
        assert_eq!(lease_ssd.location(), StagingLocation::Ssd);
        assert!(lease_ssd.job_dir().exists());
        drop(lease_ssd);
        assert_eq!(manager.current_reservations(), (0, 0));
    }

    #[test]
    fn removes_staged_input_and_cleans_orphans() {
        let ram_dir = tempdir().expect("RAM-Tempdir");
        let ssd_dir = tempdir().expect("SSD-Tempdir");

        let orphan = ram_dir.path().join("mp_job_crashed_99");
        std::fs::create_dir_all(&orphan).expect("Orphan dir");
        std::fs::write(orphan.join("leftover.mkv"), vec![1_u8; 4096]).expect("Orphan file");

        // Ein laufender Job darf seinen Ordner nicht verlieren.
        let manager = Arc::new(StagingManager::new());
        let mut settings = AppSettings::default();
        settings.ssd_fallback_path = ssd_dir.path().to_string_lossy().into_owned();
        let lease = manager.allocate_job_dir("laeuft", 1024, 512, &settings).unwrap();
        let running = lease.job_dir().to_path_buf();

        let clean = || {
            manager.cleanup_orphaned_temp_dirs(
                &ram_dir.path().to_string_lossy(),
                &ssd_dir.path().to_string_lossy(),
            )
        };
        let report = clean();
        assert_eq!(report.removed_dirs, 1);
        assert_eq!(report.freed_bytes, 4096);
        assert!(!orphan.exists());
        assert!(running.exists());

        drop(lease);
        assert!(!running.exists());
        std::fs::create_dir_all(&running).unwrap();
        assert_eq!(clean().removed_dirs, 1);
    }

    #[test]
    fn uses_ssd_directly_when_ramdisk_is_disabled_by_default() {
        let ssd_dir = tempdir().expect("SSD-Tempdir");
        let manager = Arc::new(StagingManager::new());

        let mut settings = AppSettings::default();
        assert!(settings.ramdisk_path.trim().is_empty());
        settings.ssd_fallback_path = ssd_dir.path().to_string_lossy().into_owned();

        let lease = manager
            .allocate_job_dir("default_ssd", 1024, 512, &settings)
            .expect("SSD-Lease");
        assert_eq!(lease.location(), StagingLocation::Ssd);
        assert!(lease.job_dir().starts_with(ssd_dir.path()));
        lease.cleanup().expect("Cleanup ok");
    }
}
