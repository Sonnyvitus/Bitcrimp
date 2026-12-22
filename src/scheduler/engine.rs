use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

use chrono::Utc;
use tokio::sync::{Notify, broadcast, watch};
use uuid::Uuid;

use crate::db::Database;
use crate::error::AppError;
use crate::media::{self, corrupt, ffprobe, scanner, tools};
use crate::media::nas_lock::NasIoLock;
use crate::media::staging::{CleanupReport, StagingManager};
use crate::models::{
    ActiveWorkerSnapshot, AppLanguage, AppSettings, HistoryStatus, JobHistoryEntry, QualityMetric,
    QueueJob, QueueStatus, SchedulerSnapshot, SchedulerState, SkipListEntry, SkipReason,
};
use crate::scheduler::hardware::HardwareMonitor;
use crate::scheduler::policy::{self, ActiveWorkerSummary, ResolutionTier};

#[derive(Debug, Clone)]
struct ActiveWorkerEntry {
    snapshot: ActiveWorkerSnapshot,
    tier: ResolutionTier,
    smoothed_eta_secs: Option<f64>,
    eta_updated_at: Option<Instant>,
    last_step: QueueStatus,
}

struct RuntimeState {
    state: SchedulerState,
    session_started_at: Option<Instant>,
    session_completed_count: u64,
    active_workers: HashMap<String, ActiveWorkerEntry>,
    next_slot_id: usize,
    loop_running: bool,
    smoothed_overall_eta: Option<f64>,
    overall_eta_updated_at: Option<Instant>,
    pause_reason: Option<String>,
}

/// Glättet ETA-Schätzungen per exponentiellem gleitendem Durchschnitt (EMA) und
/// zieht die seit der letzten Schätzung vergangene Zeit ab, um Sprünge zu dämpfen.
fn smooth_eta(
    prev_smoothed: Option<f64>,
    elapsed_since_prev: f64,
    new_raw: i64,
    step_changed: bool,
) -> f64 {
    let raw = new_raw.max(0) as f64;
    if step_changed {
        return raw;
    }
    match prev_smoothed {
        Some(prev) => {
            let decayed = (prev - elapsed_since_prev.max(0.0)).max(0.0);
            (decayed * 0.8 + raw * 0.2).max(0.0)
        }
        None => raw,
    }
}

/// Mindestabstand zwischen zwei Hardware-Messungen für die Live-Anzeige.
const HARDWARE_SAMPLE_INTERVAL: std::time::Duration = std::time::Duration::from_millis(900);

/// Berechnet die sekundengenau heruntergezählte Restzeit seit der letzten Glättung.
fn live_eta_secs(
    smoothed: Option<f64>,
    updated_at: Option<Instant>,
    now: Instant,
) -> Option<i64> {
    let val = smoothed?;
    let elapsed = updated_at
        .map(|ts| now.saturating_duration_since(ts).as_secs_f64())
        .unwrap_or(0.0);
    Some((val - elapsed).max(0.0).round() as i64)
}

/// Koordiniert dynamische Encode-Worker mit VRAM-Schutz, Telemetrie und Graceful Shutdown.
pub struct SchedulerEngine {
    db: Arc<Database>,
    nas_lock: Arc<NasIoLock>,
    staging: Arc<StagingManager>,
    hardware: Arc<HardwareMonitor>,
    /// Zuletzt gemessene Hardware-Werte (NVML/sysinfo sind teuer): die Oberfläche fragt den
    /// Fortschritt bis zu 4x pro Sekunde ab, die Hardware wird aber höchstens 1x pro Sekunde gemessen.
    hardware_cache: Mutex<Option<(Instant, crate::models::HardwareSnapshot)>>,
    runtime: Mutex<RuntimeState>,
    cancel_tx: Mutex<watch::Sender<bool>>,
    notify: Arc<Notify>,
    snapshot_tx: broadcast::Sender<SchedulerSnapshot>,
}

impl SchedulerEngine {
    pub fn new(
        db: Arc<Database>,
        nas_lock: Arc<NasIoLock>,
        staging: Arc<StagingManager>,
    ) -> Arc<Self> {
        let (tx, _rx) = watch::channel(false);
        let (snapshot_tx, _snap_rx) = broadcast::channel(32);
        Arc::new(Self {
            db,
            nas_lock,
            staging,
            hardware: Arc::new(HardwareMonitor::new()),
            hardware_cache: Mutex::new(None),
            runtime: Mutex::new(RuntimeState {
                state: SchedulerState::Idle,
                session_started_at: None,
                session_completed_count: 0,
                active_workers: HashMap::new(),
                next_slot_id: 1,
                loop_running: false,
                smoothed_overall_eta: None,
                overall_eta_updated_at: None,
                pause_reason: None,
            }),
            cancel_tx: Mutex::new(tx),
            notify: Arc::new(Notify::new()),
            snapshot_tx,
        })
    }

    pub fn subscribe_snapshots(&self) -> broadcast::Receiver<SchedulerSnapshot> {
        self.snapshot_tx.subscribe()
    }

    fn is_shutting_down(&self) -> bool {
        self.runtime
            .lock()
            .map(|rt| rt.state == SchedulerState::ShuttingDown)
            .unwrap_or(false)
    }

    fn pause_due_to_unreachable_storage(&self, source_path: &Path, language: AppLanguage) {
        let root_label = tools::storage_root_path(source_path)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| source_path.to_string_lossy().into_owned());
        let msg = match language {
            AppLanguage::De => format!(
                "Speicherort '{root_label}' ist derzeit nicht erreichbar (z. B. Netzlaufwerk getrennt). Verarbeitung wurde automatisch pausiert – klicke auf „Fortsetzen“, sobald das Laufwerk wieder verbunden ist."
            ),
            AppLanguage::En => format!(
                "Storage location '{root_label}' is currently unreachable (e.g. network drive disconnected). Processing was automatically paused — click 'Resume' once the drive is reconnected."
            ),
        };

        if let Ok(mut rt) = self.runtime.lock() {
            if rt.state == SchedulerState::Running {
                rt.state = SchedulerState::Paused;
            }
            rt.pause_reason = Some(msg);
        }
        self.notify.notify_waiters();
    }

    pub fn start(self: &Arc<Self>) -> Result<SchedulerSnapshot, AppError> {
        // Frischen Abbruch-Kanal bereitstellen, falls zuvor ein Abbruch stattfand.
        if let Ok(mut tx_guard) = self.cancel_tx.lock() {
            if *tx_guard.borrow() {
                let (fresh_tx, _rx) = watch::channel(false);
                *tx_guard = fresh_tx;
            }
        }

        let should_spawn_loop = {
            let mut rt = self
                .runtime
                .lock()
                .map_err(|_| AppError::Internal("Scheduler-Lock ist beschädigt".to_string()))?;

            if rt.state == SchedulerState::ShuttingDown {
                return Err(AppError::InvalidConfig(
                    "Scheduler fährt gerade herunter".to_string(),
                ));
            }

            if rt.state == SchedulerState::Idle {
                rt.session_started_at = Some(Instant::now());
                rt.session_completed_count = 0;
            }

            rt.state = SchedulerState::Running;
            rt.pause_reason = None;
            if rt.loop_running {
                false
            } else {
                rt.loop_running = true;
                true
            }
        };

        if should_spawn_loop {
            let engine = Arc::clone(self);
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn(async move {
                    engine.run_loop().await;
                });
            } else {
                tokio::spawn(async move {
                    engine.run_loop().await;
                });
            }
        }

        self.notify.notify_waiters();
        let snap = self.snapshot();
        self.emit_snapshot(&snap);
        Ok(snap)
    }

    pub fn pause(&self) -> SchedulerSnapshot {
        if let Ok(mut rt) = self.runtime.lock()
            && rt.state == SchedulerState::Running
        {
            rt.state = SchedulerState::Paused;
            rt.pause_reason = None;
        }
        self.notify.notify_waiters();
        let snap = self.snapshot();
        self.emit_snapshot(&snap);
        snap
    }

    pub fn stop_after_current(&self) -> SchedulerSnapshot {
        if let Ok(mut rt) = self.runtime.lock()
            && matches!(rt.state, SchedulerState::Running | SchedulerState::Paused)
        {
            rt.pause_reason = None;
            if rt.active_workers.is_empty() {
                rt.state = SchedulerState::Idle;
                rt.session_started_at = None;
                rt.smoothed_overall_eta = None;
                rt.overall_eta_updated_at = None;
            } else {
                rt.state = SchedulerState::StoppingAfterCurrent;
            }
        }
        self.notify.notify_waiters();
        let snap = self.snapshot();
        self.emit_snapshot(&snap);
        snap
    }

    /// Beendet alle laufenden Subprozesse sofort, setzt unterbrochene Jobs zurück
    /// und räumt temporäre Dateien auf RAM-Disk & SSD auf.
    pub async fn graceful_shutdown(&self) -> CleanupReport {
        if let Ok(mut rt) = self.runtime.lock() {
            rt.state = SchedulerState::ShuttingDown;
        }

        if let Ok(tx) = self.cancel_tx.lock() {
            let _ = tx.send(true);
        }
        self.notify.notify_waiters();

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let workers_empty = self
                .runtime
                .lock()
                .map(|rt| rt.active_workers.is_empty())
                .unwrap_or(true);

            if workers_empty || Instant::now() >= deadline {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        let _ = self.db.reset_interrupted_jobs();

        let report = match self.db.get_settings() {
            Ok(settings) => self.staging.cleanup_orphaned_temp_dirs(
                &settings.ramdisk_path,
                &settings.ssd_fallback_path,
            ),
            Err(_) => CleanupReport::default(),
        };

        if let Ok(mut rt) = self.runtime.lock() {
            rt.active_workers.clear();
            rt.state = SchedulerState::Idle;
            rt.session_started_at = None;
            rt.smoothed_overall_eta = None;
            rt.overall_eta_updated_at = None;
            rt.pause_reason = None;
            rt.loop_running = false;
        }

        let snap = self.snapshot();
        self.emit_snapshot(&snap);
        report
    }

    pub fn sample_hardware(&self) -> crate::models::HardwareSnapshot {
        let ramdisk_path = self
            .db
            .get_settings()
            .map(|s| s.ramdisk_path)
            .unwrap_or_default();
        self.hardware.sample(&ramdisk_path)
    }

    /// Liefert Hardware-Werte, die höchstens ~1 s alt sind (misst nur bei Bedarf neu).
    fn cached_hardware(&self, ramdisk_path: &str) -> crate::models::HardwareSnapshot {
        if let Ok(guard) = self.hardware_cache.lock()
            && let Some((at, hw)) = guard.as_ref()
            && at.elapsed() < HARDWARE_SAMPLE_INTERVAL
        {
            return hw.clone();
        }
        let hw = self.hardware.sample(ramdisk_path);
        if let Ok(mut guard) = self.hardware_cache.lock() {
            *guard = Some((Instant::now(), hw.clone()));
        }
        hw
    }

    pub fn snapshot(&self) -> SchedulerSnapshot {
        let settings = self.db.get_settings().unwrap_or_default();
        let hardware = self.cached_hardware(&settings.ramdisk_path);
        let pending_count = self.db.count_pending_jobs().unwrap_or(0).max(0) as u64;
        let now = Instant::now();

        let (state, elapsed_secs, completed_count, mut workers, files_per_hour, estimated_remaining_secs, pause_reason) =
            self.runtime
                .lock()
                .map(|mut rt| {
                    let elapsed = rt
                        .session_started_at
                        .map(|s| s.elapsed().as_secs())
                        .unwrap_or(0);
                    let workers: Vec<ActiveWorkerSnapshot> = rt
                        .active_workers
                        .values()
                        .map(|e| {
                            let mut snap = e.snapshot.clone();
                            snap.eta_secs = live_eta_secs(e.smoothed_eta_secs, e.eta_updated_at, now);
                            snap
                        })
                        .collect();

                    let files_per_hour = if elapsed >= 5 && rt.session_completed_count > 0 {
                        (rt.session_completed_count as f64) / (elapsed as f64 / 3600.0)
                    } else {
                        0.0
                    };

                    let estimated_remaining_secs = if rt.state == SchedulerState::Idle
                        || (pending_count == 0 && workers.is_empty())
                    {
                        rt.smoothed_overall_eta = None;
                        rt.overall_eta_updated_at = None;
                        None
                    } else {
                        let active_max_eta = workers
                            .iter()
                            .filter_map(|w| w.eta_secs)
                            .filter(|&e| e >= 0)
                            .max()
                            .map(|e| e as f64);

                        let raw_overall: Option<i64> = if pending_count == 0 {
                            active_max_eta.map(|v| v.round() as i64)
                        } else if files_per_hour > 0.0 {
                            let pending_eta = (pending_count as f64 / files_per_hour) * 3600.0;
                            Some((pending_eta + active_max_eta.unwrap_or(0.0)).round() as i64)
                        } else {
                            None
                        };

                        if let Some(raw) = raw_overall {
                            let since_prev = rt
                                .overall_eta_updated_at
                                .map(|ts| now.saturating_duration_since(ts).as_secs_f64())
                                .unwrap_or(0.0);
                            let smoothed =
                                smooth_eta(rt.smoothed_overall_eta, since_prev, raw, false);
                            rt.smoothed_overall_eta = Some(smoothed);
                            rt.overall_eta_updated_at = Some(now);
                            Some(smoothed.round().max(0.0) as u64)
                        } else {
                            rt.smoothed_overall_eta = None;
                            rt.overall_eta_updated_at = None;
                            None
                        }
                    };

                    (
                        rt.state,
                        elapsed,
                        rt.session_completed_count,
                        workers,
                        files_per_hour,
                        estimated_remaining_secs,
                        rt.pause_reason.clone(),
                    )
                })
                .unwrap_or((SchedulerState::Idle, 0, 0, Vec::new(), 0.0, None, None));

        workers.sort_by_key(|w| w.slot_id);

        let total_fps: f64 = workers.iter().filter_map(|w| w.fps).sum();

        SchedulerSnapshot {
            state,
            session_elapsed_secs: elapsed_secs,
            session_completed_count: completed_count,
            total_fps,
            files_per_hour,
            estimated_remaining_secs,
            active_workers: workers,
            hardware,
            nas_io_busy: self.nas_lock.is_busy(),
            pause_reason,
        }
    }

    pub fn emit_current_snapshot(&self) {
        let snap = self.snapshot();
        self.emit_snapshot(&snap);
    }

    fn emit_snapshot(&self, snap: &SchedulerSnapshot) {
        let _ = self.snapshot_tx.send(snap.clone());
    }

    async fn run_loop(self: Arc<Self>) {
        loop {
            let (cur_state, active_ids, active_summaries) = {
                let mut rt = match self.runtime.lock() {
                    Ok(g) => g,
                    Err(_) => return,
                };

                if matches!(rt.state, SchedulerState::Idle | SchedulerState::ShuttingDown) {
                    rt.loop_running = false;
                    return;
                }

                if rt.state == SchedulerState::StoppingAfterCurrent && rt.active_workers.is_empty()
                {
                    rt.state = SchedulerState::Idle;
                    rt.session_started_at = None;
                    rt.smoothed_overall_eta = None;
                    rt.overall_eta_updated_at = None;
                    rt.loop_running = false;
                    drop(rt);
                    self.emit_current_snapshot();
                    return;
                }

                let ids: Vec<String> = rt.active_workers.keys().cloned().collect();
                let summaries: Vec<ActiveWorkerSummary> = rt
                    .active_workers
                    .values()
                    .map(|w| ActiveWorkerSummary { tier: w.tier })
                    .collect();

                (rt.state, ids, summaries)
            };

            if cur_state != SchedulerState::Running {
                tokio::select! {
                    _ = self.notify.notified() => {}
                    _ = tokio::time::sleep(Duration::from_millis(400)) => {}
                }
                continue;
            }

            let next_job = match self.db.get_next_pending_job(&active_ids) {
                Ok(job) => job,
                Err(_) => None,
            };

            let Some(mut job) = next_job else {
                if active_ids.is_empty() {
                    if let Ok(mut rt) = self.runtime.lock() {
                        rt.state = SchedulerState::Idle;
                        rt.session_started_at = None;
                        rt.smoothed_overall_eta = None;
                        rt.overall_eta_updated_at = None;
                        rt.loop_running = false;
                    }
                    self.emit_current_snapshot();
                    return;
                }

                tokio::select! {
                    _ = self.notify.notified() => {}
                    _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                }
                continue;
            };

            let settings = self.db.get_settings().unwrap_or_default();
            if !tools::is_storage_root_available(Path::new(&job.source_path)) {
                self.pause_due_to_unreachable_storage(Path::new(&job.source_path), settings.language);
                self.emit_current_snapshot();
                continue;
            }
            let hw = self.hardware.sample(&settings.ramdisk_path);
            let free_vram = HardwareMonitor::free_vram_bytes(&hw);
            let free_ram = HardwareMonitor::free_ram_bytes(&hw);

            // Just-in-Time-Probe: Wenn der Ordner-Scan aus Geschwindigkeitsgründen noch
            // kein `ffprobe` ausgeführt hat, wird genau dieses nächste Video jetzt geprüft.
            let mut precomputed_probe: Option<ffprobe::ProbeResult> = None;
            if job.codec.is_none() {
                if job.source_size_bytes >= 0
                    && scanner::is_tiny_dummy_file(job.source_size_bytes as u64)
                {
                    let msg = match settings.language {
                        AppLanguage::De => format!(
                            "Übersprungen: Datei ist kleiner als 1 MB ({} Bytes – vermutlich Dummy- oder defekte Datei)",
                            job.source_size_bytes
                        ),
                        AppLanguage::En => format!(
                            "Skipped: File is smaller than 1 MB ({} bytes – likely dummy or corrupt file)",
                            job.source_size_bytes
                        ),
                    };
                    let _ = self.db.record_job_history(&JobHistoryEntry {
                        id: Uuid::new_v4().to_string(),
                        source_path: job.source_path.clone(),
                        output_path: None,
                        file_name: job.file_name.clone(),
                        old_size_bytes: job.source_size_bytes,
                        new_size_bytes: None,
                        savings_bytes: 0,
                        savings_pct: None,
                        determined_cq: None,
                        quality_metric: Some(settings.quality_metric.as_str().to_string()),
                        quality_score: None,
                        encoder_profile: Some(settings.encoder_profile.as_str().to_string()),
                        duration_secs: 0.0,
                        status: HistoryStatus::Skipped,
                        error_log: Some(msg),
                        finished_at: Utc::now().to_rfc3339(),
                    });
                    let _ = self.db.complete_and_remove_queue_job(&job.id);
                    if let Ok(mut rt) = self.runtime.lock() {
                        rt.session_completed_count += 1;
                    }
                    self.emit_current_snapshot();
                    continue;
                }

                if !policy::can_dispatch_job(
                    ResolutionTier::HdOrSmaller,
                    &active_summaries,
                    free_vram,
                    free_ram,
                    &settings,
                ) {
                    tokio::select! {
                        _ = self.notify.notified() => {}
                        _ = tokio::time::sleep(Duration::from_millis(900)) => {}
                    }
                    continue;
                }

                let probe_res = match tools::resolve_binary(&settings.ffprobe_path, "ffprobe") {
                    Some(ffprobe_bin) => {
                        let _guard = self.nas_lock.acquire().await;
                        let path = Path::new(&job.source_path);
                        match media::safe_replace::recover_interrupted_replace(path, &job.id) {
                            Ok(_) => ffprobe::probe_file(&ffprobe_bin, path).await,
                            Err(err) => Err(err),
                        }
                    }
                    None => Err(AppError::InvalidConfig(
                        "ffprobe.exe wurde nicht gefunden (bitte in den Einstellungen prüfen)"
                            .to_string(),
                    )),
                };

                match probe_res {
                    Ok(probe) => {
                        let _ = self.db.update_job_probe(
                            &job.id,
                            probe.width,
                            probe.height,
                            &probe.video_codec,
                            probe.bitrate,
                            probe.duration_secs,
                            probe.fps,
                            None,
                        );
                        job.width = Some(probe.width);
                        job.height = Some(probe.height);
                        job.codec = Some(probe.video_codec.clone());
                        job.bitrate = probe.bitrate;
                        job.duration_secs = Some(probe.duration_secs);
                        job.fps = probe.fps;

                        if scanner::codec_matches_skip_list(
                            &probe.video_codec,
                            &settings.skip_codecs,
                        ) {
                            let msg = match settings.language {
                                AppLanguage::De => {
                                    format!("Übersprungen: Codec ist bereits '{}'", probe.video_codec)
                                }
                                AppLanguage::En => {
                                    format!("Skipped: Codec is already '{}'", probe.video_codec)
                                }
                            };
                            let now = Utc::now().to_rfc3339();
                            let mtime = file_modified_unix_secs(Path::new(&job.source_path));
                            let _ = self.db.add_skip_entry(&SkipListEntry {
                                source_path: job.source_path.clone(),
                                file_name: job.file_name.clone(),
                                file_size_bytes: job.source_size_bytes,
                                file_mtime: mtime,
                                reason: SkipReason::AlreadyTargetCodec,
                                predicted_savings_pct: None,
                                details: Some(msg.clone()),
                                created_at: now.clone(),
                            });
                            let _ = self.db.record_job_history(&JobHistoryEntry {
                                id: Uuid::new_v4().to_string(),
                                source_path: job.source_path.clone(),
                                output_path: None,
                                file_name: job.file_name.clone(),
                                old_size_bytes: job.source_size_bytes,
                                new_size_bytes: None,
                                savings_bytes: 0,
                                savings_pct: None,
                                determined_cq: None,
                                quality_metric: Some(settings.quality_metric.as_str().to_string()),
                                quality_score: None,
                                encoder_profile: Some(
                                    settings.encoder_profile.as_str().to_string(),
                                ),
                                duration_secs: 0.0,
                                status: HistoryStatus::Skipped,
                                error_log: Some(msg),
                                finished_at: now,
                            });
                            let _ = self.db.complete_and_remove_queue_job(&job.id);
                            if let Ok(mut rt) = self.runtime.lock() {
                                rt.session_completed_count += 1;
                            }
                            self.emit_current_snapshot();
                            continue;
                        }

                        precomputed_probe = Some(probe);
                    }
                    Err(err) => {
                        if matches!(err, AppError::Cancelled) || self.is_shutting_down() {
                            continue;
                        }
                        if !tools::is_storage_root_available(Path::new(&job.source_path)) {
                            self.pause_due_to_unreachable_storage(
                                Path::new(&job.source_path),
                                settings.language,
                            );
                            self.emit_current_snapshot();
                            continue;
                        }
                        if !matches!(err, AppError::SourceProtected(_))
                            && self.drop_job_if_source_gone(&job)
                        {
                            self.emit_current_snapshot();
                            continue;
                        }
                        if !self.handle_corrupt_source(&job, &settings, &err).await {
                            self.record_job_failure(&job, &settings, &err.to_string());
                        }
                        if let Ok(mut rt) = self.runtime.lock() {
                            rt.session_completed_count += 1;
                        }
                        self.emit_current_snapshot();
                        continue;
                    }
                }
            }

            let next_tier = ResolutionTier::from_dimensions(job.width, job.height);

            if !policy::can_dispatch_job(
                next_tier,
                &active_summaries,
                free_vram,
                free_ram,
                &settings,
            ) {
                tokio::select! {
                    _ = self.notify.notified() => {}
                    _ = tokio::time::sleep(Duration::from_millis(900)) => {}
                }
                continue;
            }

            // Slot registrieren und Worker starten
            let cancel_rx = match self.cancel_tx.lock() {
                Ok(tx) => tx.subscribe(),
                Err(_) => return,
            };

            let registered = {
                let mut rt = match self.runtime.lock() {
                    Ok(g) => g,
                    Err(_) => return,
                };
                if rt.state != SchedulerState::Running {
                    false
                } else {
                    let slot_id = rt.next_slot_id;
                    rt.next_slot_id += 1;

                    let (metric_name, metric_target) = match settings.quality_metric {
                        QualityMetric::Vmaf => ("VMAF".to_string(), settings.vmaf_target),
                        QualityMetric::Xpsnr => ("XPSNR".to_string(), settings.xpsnr_target),
                    };

                    rt.active_workers.insert(
                        job.id.clone(),
                        ActiveWorkerEntry {
                            tier: next_tier,
                            smoothed_eta_secs: None,
                            eta_updated_at: None,
                            last_step: QueueStatus::Staging,
                            snapshot: ActiveWorkerSnapshot {
                                slot_id,
                                job_id: job.id.clone(),
                                file_name: job.file_name.clone(),
                                staging_location: job.staging_location,
                                width: job.width,
                                height: job.height,
                                determined_cq: job.determined_cq,
                                quality_metric: metric_name,
                                quality_target: metric_target,
                                step: QueueStatus::Staging,
                                progress_pct: 0.0,
                                stage_progress_pct: Some(0.0),
                                stage_detail: None,
                                fps: None,
                                eta_secs: None,
                            },
                        },
                    );
                    true
                }
            };

            if !registered {
                continue;
            }

            let engine = Arc::clone(&self);
            tokio::spawn(async move {
                engine
                    .execute_worker(job, settings, precomputed_probe, cancel_rx)
                    .await;
            });
        }
    }

    /// Datei wurde nach dem Einreihen gelöscht oder umbenannt: kein echter Fehler. Der Eintrag
    /// verlässt still die Warteschlange, statt den Verlauf zu füllen. Zählt nur, wenn das Laufwerk
    /// das Fehlen eindeutig bestätigt; bei einem Zugriffsfehler bleibt es ein normaler Fehler.
    fn drop_job_if_source_gone(&self, job: &QueueJob) -> bool {
        let path = Path::new(&job.source_path);
        if !tools::is_storage_root_available(path) || !matches!(path.try_exists(), Ok(false)) {
            return false;
        }
        tracing::info!(
            "Quelldatei '{}' existiert nicht mehr, Job wird entfernt",
            job.source_path
        );
        let _ = self.db.complete_and_remove_queue_job(&job.id);
        true
    }

    fn record_job_failure(&self, job: &QueueJob, settings: &AppSettings, msg: &str) {
        let _ = self.db.record_job_history(&JobHistoryEntry {
            id: Uuid::new_v4().to_string(),
            source_path: job.source_path.clone(),
            output_path: None,
            file_name: job.file_name.clone(),
            old_size_bytes: job.source_size_bytes,
            new_size_bytes: None,
            savings_bytes: 0,
            savings_pct: None,
            determined_cq: job.determined_cq,
            quality_metric: Some(settings.quality_metric.as_str().to_string()),
            quality_score: None,
            encoder_profile: Some(settings.encoder_profile.as_str().to_string()),
            duration_secs: 0.0,
            status: HistoryStatus::Failed,
            error_log: Some(msg.to_string()),
            finished_at: Utc::now().to_rfc3339(),
        });
        let _ = self.db.complete_and_remove_queue_job(&job.id);
    }

    /// Option „Defekte Videos löschen“: Ist `err` ein Defekt der Datei, wird die Quelle frisch
    /// und doppelt geprüft (`media::corrupt`) und nur dann endgültig gelöscht.
    /// Gibt `true` zurück, wenn der Job damit samt Verlaufseintrag erledigt ist; sonst
    /// zeichnet der Aufrufer den normalen Fehler auf.
    async fn handle_corrupt_source(&self, job: &QueueJob, settings: &AppSettings, err: &AppError) -> bool {
        if !settings.delete_corrupt_files || !matches!(err, AppError::CorruptMedia(_)) {
            return false;
        }
        let lang = settings.language;
        if settings.dry_run {
            let note = match lang {
                AppLanguage::De => "Testmodus: nicht gelöscht",
                AppLanguage::En => "dry-run: not deleted",
            };
            self.record_job_failure(job, settings, &format!("{err} – {note}"));
            return true;
        }
        let (Some(ffprobe_bin), Some(ffmpeg_bin)) = (
            tools::resolve_binary(&settings.ffprobe_path, "ffprobe"),
            tools::resolve_binary(&settings.ffmpeg_path, "ffmpeg"),
        ) else {
            return false;
        };
        let path = Path::new(&job.source_path);
        let verdict = {
            let _guard = self.nas_lock.acquire().await;
            corrupt::confirm_unplayable(&ffprobe_bin, &ffmpeg_bin, path).await
        };
        let reason = match verdict {
            Ok(reason) => reason,
            Err(why) => {
                let label = match lang {
                    AppLanguage::De => "nicht gelöscht",
                    AppLanguage::En => "not deleted",
                };
                self.record_job_failure(job, settings, &format!("{err} – {label}: {why}"));
                return true;
            }
        };
        let removed = {
            let _guard = self.nas_lock.acquire().await;
            std::fs::remove_file(path)
        };
        if let Err(e) = removed {
            let label = match lang {
                AppLanguage::De => "Löschen fehlgeschlagen",
                AppLanguage::En => "deletion failed",
            };
            self.record_job_failure(job, settings, &format!("{err} – {label}: {e}"));
            return true;
        }
        tracing::warn!(
            "Defekte Videodatei gelöscht: '{}' ({} Bytes) – {}",
            job.source_path,
            job.source_size_bytes,
            reason
        );
        let msg = match lang {
            AppLanguage::De => format!("Defekte Videodatei gelöscht: {} – {reason}", job.source_path),
            AppLanguage::En => format!("Corrupt video file deleted: {} – {reason}", job.source_path),
        };
        let _ = self.db.record_job_history(&JobHistoryEntry {
            id: Uuid::new_v4().to_string(),
            source_path: job.source_path.clone(),
            output_path: None,
            file_name: job.file_name.clone(),
            old_size_bytes: job.source_size_bytes,
            new_size_bytes: None,
            savings_bytes: 0,
            savings_pct: None,
            determined_cq: None,
            quality_metric: Some(settings.quality_metric.as_str().to_string()),
            quality_score: None,
            encoder_profile: Some(settings.encoder_profile.as_str().to_string()),
            duration_secs: 0.0,
            status: HistoryStatus::Skipped,
            error_log: Some(msg),
            finished_at: Utc::now().to_rfc3339(),
        });
        let _ = self.db.complete_and_remove_queue_job(&job.id);
        true
    }

    async fn execute_worker(
        self: Arc<Self>,
        job: QueueJob,
        settings: AppSettings,
        precomputed_probe: Option<ffprobe::ProbeResult>,
        mut cancel_rx: watch::Receiver<bool>,
    ) {
        let engine_for_progress = Arc::clone(&self);
        let job_id_for_progress = job.id.clone();

        let result = media::process_single_job_with_control(
            &job,
            &self.db,
            &self.nas_lock,
            &self.staging,
            &settings,
            precomputed_probe,
            &mut cancel_rx,
            move |update| {
                if let Ok(mut rt) = engine_for_progress.runtime.lock()
                    && let Some(entry) = rt.active_workers.get_mut(&job_id_for_progress)
                {
                    let now = Instant::now();
                    let step_changed = update.step != entry.last_step;
                    entry.last_step = update.step;

                    entry.snapshot.step = update.step;
                    entry.snapshot.progress_pct = update.progress_pct;
                    entry.snapshot.stage_progress_pct = update.stage_progress_pct;
                    entry.snapshot.stage_detail = update.stage_detail;
                    if update.staging_location.is_some() {
                        entry.snapshot.staging_location = update.staging_location;
                    }
                    if update.determined_cq.is_some() {
                        entry.snapshot.determined_cq = update.determined_cq;
                    }
                    entry.snapshot.fps = update.fps;
                    if let Some(raw_eta) = update.eta_secs {
                        let elapsed = entry
                            .eta_updated_at
                            .map(|ts| now.saturating_duration_since(ts).as_secs_f64())
                            .unwrap_or(0.0);
                        let smoothed =
                            smooth_eta(entry.smoothed_eta_secs, elapsed, raw_eta, step_changed);
                        entry.smoothed_eta_secs = Some(smoothed);
                        entry.eta_updated_at = Some(now);
                        entry.snapshot.eta_secs = Some(smoothed.round() as i64);
                    } else if step_changed {
                        entry.smoothed_eta_secs = None;
                        entry.eta_updated_at = None;
                        entry.snapshot.eta_secs = None;
                    }
                }
            },
        )
        .await;

        match result {
            Ok(_) => {
                if let Ok(mut rt) = self.runtime.lock() {
                    rt.session_completed_count += 1;
                }
            }
            Err(AppError::Cancelled) => {
                let _ = self
                    .db
                    .update_job_status(&job.id, QueueStatus::Pending, 0.0, None, None);
            }
            Err(err) => {
                if *cancel_rx.borrow() || self.is_shutting_down() {
                    let _ = self
                        .db
                        .update_job_status(&job.id, QueueStatus::Pending, 0.0, None, None);
                } else if !tools::is_storage_root_available(Path::new(&job.source_path)) {
                    let _ = self
                        .db
                        .update_job_status(&job.id, QueueStatus::Pending, 0.0, None, None);
                    self.pause_due_to_unreachable_storage(
                        Path::new(&job.source_path),
                        settings.language,
                    );
                } else if matches!(err, AppError::SourceProtected(_)) {
                    // Immer sichtbar melden, auch wenn das Original gerade anders heißt.
                    self.record_job_failure(&job, &settings, &err.to_string());
                    if let Ok(mut rt) = self.runtime.lock() {
                        rt.session_completed_count += 1;
                    }
                } else if !self.drop_job_if_source_gone(&job) {
                    if !self.handle_corrupt_source(&job, &settings, &err).await {
                        self.record_job_failure(&job, &settings, &err.to_string());
                    }
                    if let Ok(mut rt) = self.runtime.lock() {
                        rt.session_completed_count += 1;
                    }
                }
            }
        }

        if let Ok(mut rt) = self.runtime.lock() {
            rt.active_workers.remove(&job.id);
        }
        self.notify.notify_waiters();
        self.emit_current_snapshot();
    }
}

fn file_modified_unix_secs(path: &Path) -> Option<i64> {
    std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn state_transitions_start_pause_stop_after_current_idle() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let nas = Arc::new(NasIoLock::new());
        let staging = Arc::new(StagingManager::new());
        let engine = SchedulerEngine::new(db, nas, staging);

        assert_eq!(engine.snapshot().state, SchedulerState::Idle);

        let snap = engine.start().expect("Start");
        assert_eq!(snap.state, SchedulerState::Running);

        let paused = engine.pause();
        assert_eq!(paused.state, SchedulerState::Paused);

        let stopped = engine.stop_after_current();
        // Ohne aktive Worker geht der Scheduler sofort auf Idle zurück
        assert_eq!(stopped.state, SchedulerState::Idle);
    }

    #[tokio::test]
    async fn graceful_shutdown_resets_interrupted_jobs_and_cleans_temp_dirs() {
        let ram_dir = tempdir().unwrap();
        let ssd_dir = tempdir().unwrap();
        let orphan = ram_dir.path().join("mp_job_abort_1");
        std::fs::create_dir_all(&orphan).unwrap();
        std::fs::write(orphan.join("temp.mkv"), vec![1_u8; 2048]).unwrap();

        let db = Arc::new(Database::open_in_memory().unwrap());
        let mut settings = db.get_settings().unwrap();
        settings.ramdisk_path = ram_dir.path().to_string_lossy().into_owned();
        settings.ssd_fallback_path = ssd_dir.path().to_string_lossy().into_owned();
        db.save_settings(&settings).unwrap();

        let now = Utc::now().to_rfc3339();
        db.enqueue_job(&QueueJob {
            id: "interrupted-1".to_string(),
            source_path: r"\\NAS\Filme\Running.mkv".to_string(),
            file_name: "Running.mkv".to_string(),
            folder_group: r"\\NAS\Filme".to_string(),
            source_size_bytes: 1_000_000,
            priority: 0,
            sort_order: 1,
            status: QueueStatus::Encoding,
            width: Some(1920),
            height: Some(1080),
            codec: Some("h264".to_string()),
            bitrate: None,
            duration_secs: Some(60.0),
            fps: Some(24.0),
            interlaced: Some(false),
            determined_cq: None,
            predicted_vmaf: None,
            predicted_savings_pct: None,
            staging_location: None,
            progress_pct: 42.0,
            current_fps: None,
            eta_secs: None,
            error_message: None,
            created_at: now.clone(),
            updated_at: now,
        })
        .unwrap();

        let nas = Arc::new(NasIoLock::new());
        let staging = Arc::new(StagingManager::new());
        let engine = SchedulerEngine::new(Arc::clone(&db), nas, staging);

        let report = engine.graceful_shutdown().await;
        assert_eq!(report.removed_dirs, 1);
        assert!(!orphan.exists());

        let pending = db.get_next_pending_job(&[]).unwrap().unwrap();
        assert_eq!(pending.id, "interrupted-1");
        assert_eq!(engine.snapshot().state, SchedulerState::Idle);
    }

    #[test]
    fn smooth_eta_damps_spikes_decays_and_resets_on_step_change() {
        // Erster Wert wird direkt übernommen
        let first = smooth_eta(None, 0.0, 100, false);
        assert!((first - 100.0).abs() < 1e-6);

        // Nach 1 Sekunde und stark abweichendem Ausreißer (200s) wird weich geglättet
        let second = smooth_eta(Some(first), 1.0, 200, false);
        // decayed = 99.0; 99.0 * 0.8 + 200.0 * 0.2 = 119.2
        assert!((second - 119.2).abs() < 1e-6);

        // Bei Phasenwechsel wird direkt der neue Basiswert gesetzt
        let switched = smooth_eta(Some(second), 1.0, 45, true);
        assert!((switched - 45.0).abs() < 1e-6);

        // live_eta_secs zählt nach verstrichener Zeit sauber herunter
        let base = Instant::now();
        let ticked = live_eta_secs(Some(30.0), Some(base), base + Duration::from_secs(4));
        assert_eq!(ticked, Some(26));
    }

    #[test]
    fn record_job_failure_moves_job_from_queue_to_history() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let settings = db.get_settings().unwrap();
        let now = Utc::now().to_rfc3339();
        let job = QueueJob {
            id: "fail-move-1".to_string(),
            source_path: r"\\NAS\Filme\Kaputt.mkv".to_string(),
            file_name: "Kaputt.mkv".to_string(),
            folder_group: r"\\NAS\Filme".to_string(),
            source_size_bytes: 2_000_000,
            priority: 0,
            sort_order: 1,
            status: QueueStatus::Encoding,
            width: Some(1920),
            height: Some(1080),
            codec: Some("h264".to_string()),
            bitrate: None,
            duration_secs: Some(60.0),
            fps: Some(24.0),
            interlaced: Some(false),
            determined_cq: Some(28.0),
            predicted_vmaf: None,
            predicted_savings_pct: None,
            staging_location: None,
            progress_pct: 50.0,
            current_fps: None,
            eta_secs: None,
            error_message: None,
            created_at: now.clone(),
            updated_at: now,
        };
        db.enqueue_job(&job).unwrap();

        let nas = Arc::new(NasIoLock::new());
        let staging = Arc::new(StagingManager::new());
        let engine = SchedulerEngine::new(Arc::clone(&db), nas, staging);

        engine.record_job_failure(&job, &settings, "Test-Fehler");

        assert!(db.list_queue_jobs().unwrap().is_empty());
        let hist = db.list_history(10).unwrap();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].source_path, job.source_path);
        assert_eq!(hist[0].status, HistoryStatus::Failed);
        assert_eq!(hist[0].error_log.as_deref(), Some("Test-Fehler"));

        let summary = db.get_dashboard_summary().unwrap();
        assert_eq!(summary.failed_count, 1);
        assert_eq!(summary.pending_count, 0);
        assert_eq!(summary.active_count, 0);
    }

    #[test]
    fn missing_source_leaves_queue_without_history_entry() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let dir = tempdir().unwrap();
        let file = dir.path().join("film.mp4");
        std::fs::write(&file, b"x").unwrap();
        let now = Utc::now().to_rfc3339();
        let job = QueueJob {
            id: "gone-1".to_string(),
            source_path: file.to_string_lossy().into_owned(),
            file_name: "film.mp4".to_string(),
            folder_group: String::new(),
            source_size_bytes: 2_000_000,
            priority: 0,
            sort_order: 1,
            status: QueueStatus::Pending,
            width: None,
            height: None,
            codec: None,
            bitrate: None,
            duration_secs: None,
            fps: None,
            interlaced: None,
            determined_cq: None,
            predicted_vmaf: None,
            predicted_savings_pct: None,
            staging_location: None,
            progress_pct: 0.0,
            current_fps: None,
            eta_secs: None,
            error_message: None,
            created_at: now.clone(),
            updated_at: now,
        };
        db.enqueue_job(&job).unwrap();
        let engine = SchedulerEngine::new(
            Arc::clone(&db),
            Arc::new(NasIoLock::new()),
            Arc::new(StagingManager::new()),
        );

        assert!(!engine.drop_job_if_source_gone(&job));
        assert_eq!(db.list_queue_jobs().unwrap().len(), 1);

        std::fs::remove_file(&file).unwrap();
        assert!(engine.drop_job_if_source_gone(&job));
        assert!(db.list_queue_jobs().unwrap().is_empty());
        assert!(db.list_history(10).unwrap().is_empty());
    }

    #[tokio::test]
    async fn unreachable_storage_pauses_scheduler_with_reason_and_start_clears_it() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let nas = Arc::new(NasIoLock::new());
        let staging = Arc::new(StagingManager::new());
        let engine = SchedulerEngine::new(db, nas, staging);

        engine.start().expect("Start");
        engine.pause_due_to_unreachable_storage(
            Path::new(r"\\UNREACHABLE-NAS\Share\film.mkv"),
            AppLanguage::De,
        );

        let paused = engine.snapshot();
        assert_eq!(paused.state, SchedulerState::Paused);
        let reason = paused.pause_reason.expect("Pause-Grund erwartet");
        assert!(reason.contains(r"\\UNREACHABLE-NAS\Share\"));

        let resumed = engine.start().expect("Resume");
        assert_eq!(resumed.state, SchedulerState::Running);
        assert!(resumed.pause_reason.is_none());
    }
}
