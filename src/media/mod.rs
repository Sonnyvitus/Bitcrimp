//! Medien-Engine (Phase 2): Scanner, Analyse, Staging, Encoding und Safe-Replace.

pub mod ab_av1;
pub mod audio_plan;
pub mod color_tags;
pub mod completeness;
pub mod corrupt;
pub mod film_grain;
pub mod encoders;
pub mod ffprobe;
pub mod holes;
pub mod idet;
pub mod nas_lock;
pub mod preprocess;
pub mod ram_crf;
pub mod ram_encode;
pub mod resolution;
pub mod safe_replace;
pub mod scanner;
pub mod staging;
pub mod tools;

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use chrono::Utc;
use tokio::sync::watch;
use uuid::Uuid;

use crate::db::Database;
use crate::error::AppError;
use crate::media::ab_av1::CrfSearchOutcome;
use crate::media::nas_lock::NasIoLock;
use crate::media::staging::StagingManager;
use crate::models::{
    AppLanguage, AppSettings, HistoryStatus, JobHistoryEntry, QualityMetric, QueueJob, QueueStatus,
    SkipListEntry, SkipReason, StagingLocation,
};

/// Live-Fortschrittsupdate eines Workers während der Pipeline.
#[derive(Debug, Clone)]
pub struct WorkerProgressUpdate {
    pub step: QueueStatus,
    pub progress_pct: f64,
    pub stage_progress_pct: Option<f64>,
    pub stage_detail: Option<String>,
    pub staging_location: Option<StagingLocation>,
    pub determined_cq: Option<f64>,
    pub fps: Option<f64>,
    pub eta_secs: Option<i64>,
}

/// Ergebnis einer vollständigen Einzelvideo-Verarbeitung.
#[derive(Debug, Clone)]
pub enum JobProcessResult {
    Completed {
        final_path: String,
        savings_bytes: i64,
        savings_pct: f64,
        cq: f64,
        quality_score: Option<f64>,
    },
    SkippedLowSavings {
        predicted_savings_pct: Option<f64>,
        reason: String,
    },
}

/// CQ-Wert ohne überflüssige Nullen: `29`, `29,5`, `29,25`.
pub fn format_cq(cq: f64, language: AppLanguage) -> String {
    let raw = format!("{cq:.2}");
    let short = raw.trim_end_matches('0').trim_end_matches('.');
    match language {
        AppLanguage::De => short.replace('.', ","),
        AppLanguage::En => short.to_string(),
    }
}

fn format_decimal(value: f64, decimals: usize, language: AppLanguage) -> String {
    let raw = format!("{value:.decimals$}");
    match language {
        AppLanguage::De => raw.replace('.', ","),
        AppLanguage::En => raw,
    }
}

fn format_percent(value: f64, language: AppLanguage) -> String {
    if (value - value.round()).abs() < 0.05 {
        format!("{:.0}", value.round())
    } else {
        format_decimal(value, 1, language)
    }
}

/// Erzeugt eine sofort verständliche Begründung in der gewählten Sprache (`de`/`en`), warum ein
/// Video nach der Stichproben-Analyse zum Schutz des Originals übersprungen wird (kein Fehler).
pub fn format_insufficient_savings_reason(
    settings: &AppSettings,
    predicted_savings_pct: Option<f64>,
) -> String {
    let (metric_label, metric_target) = match settings.quality_metric {
        QualityMetric::Vmaf => ("VMAF", format_decimal(settings.vmaf_target, 1, settings.language)),
        QualityMetric::Xpsnr => ("XPSNR", format_decimal(settings.xpsnr_target, 1, settings.language)),
    };
    let min_savings = format_percent(settings.min_savings_percent.max(0.0), settings.language);

    match settings.language {
        AppLanguage::De => match predicted_savings_pct {
            Some(pct) if pct < 0.0 => {
                let growth = format_decimal(pct.abs(), 1, AppLanguage::De);
                format!(
                    "Kein Fehler – Video wurde zum Schutz übersprungen: Um dein Qualitätsziel ({metric_label} {metric_target}) zu halten, wäre die neue Datei ca. {growth} % größer als das Original. Original bleibt unverändert."
                )
            }
            Some(pct) => {
                let savings = format_decimal(pct, 1, AppLanguage::De);
                format!(
                    "Kein Fehler – Video wurde zum Schutz übersprungen: Um dein Qualitätsziel ({metric_label} {metric_target}) zu halten, wären nur ca. {savings} % Platzersparnis möglich (Minimum: {min_savings} %). Original bleibt unverändert."
                )
            }
            None => format!(
                "Kein Fehler – Video wurde zum Schutz übersprungen: Dein Qualitätsziel ({metric_label} {metric_target}) ließ sich nicht mit mindestens {min_savings} % Platzersparnis erreichen. Original bleibt unverändert."
            ),
        },
        AppLanguage::En => match predicted_savings_pct {
            Some(pct) if pct < 0.0 => {
                let growth = format_decimal(pct.abs(), 1, AppLanguage::En);
                format!(
                    "Not an error – video skipped to protect the original: To meet your quality target ({metric_label} {metric_target}), the encoded file would be approx. {growth}% larger than the original. Original remains untouched."
                )
            }
            Some(pct) => {
                let savings = format_decimal(pct, 1, AppLanguage::En);
                format!(
                    "Not an error – video skipped to protect the original: To meet your quality target ({metric_label} {metric_target}), only approx. {savings}% savings would be possible (minimum: {min_savings}%). Original remains untouched."
                )
            }
            None => format!(
                "Not an error – video skipped to protect the original: Your quality target ({metric_label} {metric_target}) could not be reached with at least {min_savings}% space savings. Original remains untouched."
            ),
        },
    }
}

/// Erzeugt eine klare Begründung in der gewählten Sprache (`de`/`en`), wenn selbst bei der
/// höchsten getesteten Qualitätsstufe im Suchbereich das Qualitätsziel nicht erreicht wurde.
pub fn format_unreachable_quality_reason(
    settings: &AppSettings,
    best_cq: f64,
    best_score: f64,
) -> String {
    let (metric_label, metric_target) = match settings.quality_metric {
        QualityMetric::Vmaf => ("VMAF", format_decimal(settings.vmaf_target, 1, settings.language)),
        QualityMetric::Xpsnr => ("XPSNR", format_decimal(settings.xpsnr_target, 1, settings.language)),
    };
    let achieved = format_decimal(best_score, 1, settings.language);
    let best_cq = format_cq(best_cq, settings.language);

    match settings.language {
        AppLanguage::De => format!(
            "Kein Fehler – Video wurde zum Schutz übersprungen: Dein Qualitätsziel ({metric_label} {metric_target}) wurde selbst bei höchster getesteter Qualität (CQ {best_cq}: {metric_label} {achieved}) nicht erreicht. Original bleibt unverändert."
        ),
        AppLanguage::En => format!(
            "Not an error – video skipped to protect the original: Your quality target ({metric_label} {metric_target}) could not be reached even at the highest tested quality (CQ {best_cq}: {metric_label} {achieved}). Original remains untouched."
        ),
    }
}

/// Erzeugt eine verständliche Begründung in der gewählten Sprache (`de`/`en`), wenn ein Video
/// nach dem vollständigen Encode den Größenschutz nicht erfüllt (z. B. Stichprobe lag knapp über
/// dem Minimum, fertige Datei aber leicht darunter).
pub fn format_post_encode_size_guard_reason(
    settings: &AppSettings,
    actual_savings_pct: f64,
) -> String {
    let min_savings = format_percent(settings.min_savings_percent.max(0.0), settings.language);
    match settings.language {
        AppLanguage::De => {
            if actual_savings_pct <= 0.0 {
                let growth = format_decimal(actual_savings_pct.abs(), 1, AppLanguage::De);
                format!(
                    "Kein Fehler – Original nach Kodierung geschützt: Die fertige Datei wäre um {growth} % größer als das Original gewesen. Original bleibt unverändert."
                )
            } else {
                let actual = format_decimal(actual_savings_pct, 1, AppLanguage::De);
                format!(
                    "Kein Fehler – Original nach Kodierung geschützt: Tatsächliche Platzersparnis lag bei {actual} % (Minimum: {min_savings} %). Original bleibt unverändert."
                )
            }
        }
        AppLanguage::En => {
            if actual_savings_pct <= 0.0 {
                let growth = format_decimal(actual_savings_pct.abs(), 1, AppLanguage::En);
                format!(
                    "Not an error – original protected after encoding: The encoded file would have been {growth}% larger than the original. Original remains untouched."
                )
            } else {
                let actual = format_decimal(actual_savings_pct, 1, AppLanguage::En);
                format!(
                    "Not an error – original protected after encoding: Actual space savings were {actual}% (minimum: {min_savings}%). Original remains untouched."
                )
            }
        }
    }
}

fn format_bytes_compact(bytes: u64, language: AppLanguage) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{} GB", format_decimal(b / GIB, 2, language))
    } else {
        let mb = (b / MIB).round() as u64;
        format!("{mb} MB")
    }
}

fn estimate_transfer_eta_secs(copied: u64, total: u64, elapsed_secs: f64) -> Option<i64> {
    if copied > 0 && total > copied && elapsed_secs >= 1.0 {
        let rate = copied as f64 / elapsed_secs;
        if rate > 0.0 {
            return Some((((total - copied) as f64) / rate).round() as i64);
        }
    }
    None
}

fn format_copy_detail(copied: u64, total: u64, language: AppLanguage) -> String {
    let pct = if total > 0 {
        ((copied as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let copied_str = format_bytes_compact(copied, language);
    let total_str = format_bytes_compact(total, language);
    match language {
        AppLanguage::De => format!("{copied_str} / {total_str} ({:.0} %)", pct),
        AppLanguage::En => format!("{copied_str} / {total_str} ({:.0}%)", pct),
    }
}

fn format_crf_search_detail(
    progress: &ab_av1::CrfSearchProgress,
    settings: &AppSettings,
) -> String {
    let sample_num = if progress.latest_sample.is_some() {
        progress.completed_samples.max(1)
    } else {
        progress.completed_samples + 1
    };

    if let Some(sample) = progress.latest_sample.as_ref() {
        let cq = format_cq(sample.crf, settings.language);
        let metric_info = match (settings.quality_metric, sample.vmaf, sample.xpsnr) {
            (QualityMetric::Vmaf, Some(v), _) => {
                format!("VMAF {}", format_decimal(v, 1, settings.language))
            }
            (QualityMetric::Xpsnr, _, Some(x)) => {
                format!("XPSNR {}", format_decimal(x, 1, settings.language))
            }
            _ => settings.quality_metric.as_str().to_uppercase(),
        };
        let savings_pct = (100.0 - sample.predicted_encode_percent).clamp(-200.0, 100.0);
        let savings_text = if savings_pct < 0.0 {
            match settings.language {
                AppLanguage::De => {
                    format!("ca. {} % größer", format_decimal(savings_pct.abs(), 1, AppLanguage::De))
                }
                AppLanguage::En => {
                    format!("~{}% larger", format_decimal(savings_pct.abs(), 1, AppLanguage::En))
                }
            }
        } else {
            match settings.language {
                AppLanguage::De => {
                    format!("ca. {} % kleiner", format_decimal(savings_pct, 0, AppLanguage::De))
                }
                AppLanguage::En => {
                    format!("~{}% smaller", format_decimal(savings_pct, 0, AppLanguage::En))
                }
            }
        };

        return match settings.language {
            AppLanguage::De => format!(
                "Ermittle optimale Qualität (Test {sample_num} · CQ {cq} · {metric_info} · {savings_text})"
            ),
            AppLanguage::En => format!(
                "Finding optimal quality (Test {sample_num} · CQ {cq} · {metric_info} · {savings_text})"
            ),
        };
    }

    match (settings.language, progress.sample_pct) {
        (AppLanguage::De, Some(pct)) => {
            format!(
                "Ermittle optimale Einstellungen – Test {sample_num} ({:.0} %)...",
                pct.clamp(0.0, 100.0)
            )
        }
        (AppLanguage::De, None) => {
            format!("Ermittle optimale Einstellungen – starte Test {sample_num}...")
        }
        (AppLanguage::En, Some(pct)) => {
            format!(
                "Finding optimal settings – test {sample_num} ({:.0}%)...",
                pct.clamp(0.0, 100.0)
            )
        }
        (AppLanguage::En, None) => {
            format!("Finding optimal settings – starting test {sample_num}...")
        }
    }
}

fn ensure_not_cancelled(cancel_rx: &watch::Receiver<bool>) -> Result<(), AppError> {
    if *cancel_rx.borrow() {
        Err(AppError::Cancelled)
    } else {
        Ok(())
    }
}

/// Lädt eine Quelldatei im SSD-Fallback in den Arbeitsordner; falls Container-Bereinigung
/// oder Sprachfilter aktiv sind, remuxt `ffmpeg` direkt von der Quelle (1 Schreibvorgang statt 2).
#[allow(clippy::too_many_arguments)]
async fn stage_source_to_disk_single_pass<F>(
    ffmpeg_bin: &Path,
    source_path: &Path,
    file_name: &str,
    lease: &staging::StagingLease,
    probe: &ffprobe::ProbeResult,
    settings: &AppSettings,
    nas_lock: &NasIoLock,
    cancel_rx: &mut watch::Receiver<bool>,
    on_update: F,
    determined_cq: Option<f64>,
) -> Result<(std::path::PathBuf, ffprobe::ProbeResult), AppError>
where
    F: Fn(WorkerProgressUpdate) + Send + Sync + Clone + 'static,
{
    let lang = settings.language;
    let staging_loc = lease.location();

    if preprocess::needs_input_remux(source_path, probe, settings) {
        on_update(WorkerProgressUpdate {
            step: QueueStatus::Staging,
            progress_pct: 31.0,
            stage_progress_pct: Some(50.0),
            stage_detail: Some(match lang {
                AppLanguage::De => "Bereinige Container & Streams direkt...".to_string(),
                AppLanguage::En => "Cleaning container & streams directly...".to_string(),
            }),
            staging_location: Some(staging_loc),
            determined_cq,
            fps: None,
            eta_secs: None,
        });

        let direct = {
            let _guard = nas_lock.acquire().await;
            preprocess::remux_direct_from_source(
                ffmpeg_bin,
                source_path,
                lease,
                probe,
                settings,
                cancel_rx,
            )
            .await?
        };
        if let Some(pair) = direct {
            return Ok(pair);
        }
    }

    on_update(WorkerProgressUpdate {
        step: QueueStatus::Staging,
        progress_pct: 30.0,
        stage_progress_pct: Some(0.0),
        stage_detail: Some(match lang {
            AppLanguage::De => "Warte auf Lesezugriff...".to_string(),
            AppLanguage::En => "Waiting for storage read...".to_string(),
        }),
        staging_location: Some(staging_loc),
        determined_cq,
        fps: None,
        eta_secs: None,
    });

    let staged_input = lease.staged_input_path(file_name);
    let stage_started = Instant::now();
    let on_stage_progress = on_update.clone();
    nas_lock
        .copy_from_nas_with_progress(
            source_path.to_path_buf(),
            staged_input.clone(),
            move |copied, total| {
                let stage_pct = if total > 0 {
                    ((copied as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
                } else {
                    0.0
                };
                let eta_secs =
                    estimate_transfer_eta_secs(copied, total, stage_started.elapsed().as_secs_f64());
                on_stage_progress(WorkerProgressUpdate {
                    step: QueueStatus::Staging,
                    progress_pct: 30.0 + stage_pct * 0.08,
                    stage_progress_pct: Some(stage_pct),
                    stage_detail: Some(format_copy_detail(copied, total, lang)),
                    staging_location: Some(staging_loc),
                    determined_cq,
                    fps: None,
                    eta_secs,
                });
            },
        )
        .await?;
    ensure_not_cancelled(cancel_rx)?;

    if preprocess::needs_input_remux(&staged_input, probe, settings) {
        preprocess::remux_input_if_needed(
            ffmpeg_bin,
            &staged_input,
            lease,
            probe,
            settings,
            cancel_rx,
        )
        .await
    } else {
        Ok((staged_input, probe.clone()))
    }
}

/// Führt die vollständige Pipeline für einen einzelnen `QueueJob` abbrechbar und mit Live-Updates aus.
///
/// Bricht `ffmpeg` an kaputten Audio-Paketen ab (typisch für alte AVI-Dateien mit mp3/ac3-Ton),
/// folgt automatisch ein zweiter Versuch, bei dem der Ton fehlertolerant repariert wird.
#[allow(clippy::too_many_arguments)]
pub async fn process_single_job_with_control<F>(
    job: &QueueJob,
    db: &Database,
    nas_lock: &NasIoLock,
    staging: &Arc<StagingManager>,
    settings: &AppSettings,
    precomputed_probe: Option<ffprobe::ProbeResult>,
    cancel_rx: &mut watch::Receiver<bool>,
    on_update: F,
) -> Result<JobProcessResult, AppError>
where
    F: Fn(WorkerProgressUpdate) + Send + Sync + Clone + 'static,
{
    let first = process_single_job_attempt(
        job,
        db,
        nas_lock,
        staging,
        settings,
        precomputed_probe.clone(),
        cancel_rx,
        on_update.clone(),
    )
    .await;

    match first {
        Err(err)
            if !settings.repair_audio
                && !*cancel_rx.borrow()
                && preprocess::is_audio_decode_failure(&err.to_string())
                // Ist auch das Bild kaputt, scheitert der zweite Versuch an derselben Stelle.
                && !preprocess::is_video_decode_failure(&err.to_string()) =>
        {
            tracing::warn!(
                "Ton-Dekodierfehler bei '{}', zweiter Versuch mit Ton-Reparatur: {}",
                job.file_name,
                err
            );
            let mut repair_settings = settings.clone();
            repair_settings.repair_audio = true;
            process_single_job_attempt(
                job,
                db,
                nas_lock,
                staging,
                &repair_settings,
                precomputed_probe,
                cancel_rx,
                on_update,
            )
            .await
            .map_err(|retry_err| match retry_err {
                AppError::Cancelled | AppError::SourceProtected(_) => retry_err,
                other => AppError::Internal(format!(
                    "Auch der zweite Versuch mit Ton-Reparatur ist fehlgeschlagen: {other}"
                )),
            })
        }
        other => other,
    }
    .map_err(|err| explain_broken_video(err, settings.language))
}

/// Macht aus einem rohen Bild-Dekodierfehler eine verständliche Meldung; die Technik steht darunter.
fn explain_broken_video(err: AppError, lang: AppLanguage) -> AppError {
    match err {
        AppError::Internal(msg) if preprocess::is_video_decode_failure(&msg) => {
            let hint = match lang {
                AppLanguage::De => {
                    "Die Bilddaten sind beschädigt. Meist hilft nur, die Datei neu zu laden."
                }
                AppLanguage::En => {
                    "The video data is damaged. Usually only downloading the file again helps."
                }
            };
            AppError::CorruptMedia(format!("{hint}\n\n{msg}"))
        }
        other => other,
    }
}

/// Bricht vor der Analyse ab, wenn der Datei große Stücke fehlen (`media::holes`).
async fn ensure_no_missing_data(
    source_path: &Path,
    probe: &ffprobe::ProbeResult,
    nas_lock: &NasIoLock,
    lang: AppLanguage,
) -> Result<(), AppError> {
    let path = source_path.to_path_buf();
    let codec = probe.video_codec.clone();
    let checked = {
        let _guard = nas_lock.acquire().await;
        tokio::task::spawn_blocking(move || holes::missing_data_pct(&path, &codec)).await
    };
    let pct = match checked {
        Ok(Ok(Some(pct))) => pct,
        Ok(Ok(None)) => return Ok(()),
        // Nur eine Vorprüfung: Lesefehler meldet der normale Ablauf.
        Ok(Err(err)) => {
            tracing::warn!("Vollständigkeit von '{}' nicht prüfbar: {err}", source_path.display());
            return Ok(());
        }
        Err(err) => {
            tracing::warn!("Vollständigkeit von '{}' nicht prüfbar: {err}", source_path.display());
            return Ok(());
        }
    };
    Err(AppError::CorruptMedia(match lang {
        AppLanguage::De => format!(
            "Die Datei ist unvollständig, etwa {pct:.0} % der Daten fehlen (nur Nullbytes). \
             Vermutlich ein abgebrochener Download. Bitte neu laden."
        ),
        AppLanguage::En => format!(
            "The file is incomplete, about {pct:.0}% of its data is missing (only zero bytes). \
             Probably an interrupted download. Please download it again."
        ),
    }))
}

/// Dolby Vision geht beim Neukodieren verloren, und Profil 5 zeigt danach falsche Farben
/// (grün/lila). Solche Videos bleiben unangetastet und kommen auf die Merkliste.
fn skip_dolby_vision(
    job: &QueueJob,
    db: &Database,
    settings: &AppSettings,
    probe: &ffprobe::ProbeResult,
    profile: i32,
    started: Instant,
) -> Result<JobProcessResult, AppError> {
    let reason = match settings.language {
        AppLanguage::De => format!(
            "Übersprungen: Dolby Vision (Profil {profile}) ginge beim Kodieren verloren"
        ),
        AppLanguage::En => {
            format!("Skipped: Dolby Vision (profile {profile}) would be lost when encoding")
        }
    };
    let now = Utc::now().to_rfc3339();
    db.add_skip_entry(&SkipListEntry {
        source_path: job.source_path.clone(),
        file_name: job.file_name.clone(),
        file_size_bytes: probe.file_size_bytes as i64,
        file_mtime: None,
        reason: SkipReason::DolbyVision,
        predicted_savings_pct: None,
        details: Some(reason.clone()),
        created_at: now.clone(),
    })?;
    db.record_job_history(&JobHistoryEntry {
        id: Uuid::new_v4().to_string(),
        source_path: job.source_path.clone(),
        output_path: None,
        file_name: job.file_name.clone(),
        old_size_bytes: probe.file_size_bytes as i64,
        new_size_bytes: None,
        savings_bytes: 0,
        savings_pct: None,
        determined_cq: None,
        quality_metric: Some(settings.quality_metric.as_str().to_string()),
        quality_score: None,
        encoder_profile: Some(settings.encoder_profile.as_str().to_string()),
        duration_secs: started.elapsed().as_secs_f64(),
        status: HistoryStatus::Skipped,
        error_log: Some(reason.clone()),
        finished_at: now,
    })?;
    let _ = db.complete_and_remove_queue_job(&job.id)?;
    Ok(JobProcessResult::SkippedLowSavings {
        predicted_savings_pct: None,
        reason,
    })
}

#[allow(clippy::too_many_arguments)]
async fn process_single_job_attempt<F>(
    job: &QueueJob,
    db: &Database,
    nas_lock: &NasIoLock,
    staging: &Arc<StagingManager>,
    settings: &AppSettings,
    precomputed_probe: Option<ffprobe::ProbeResult>,
    cancel_rx: &mut watch::Receiver<bool>,
    on_update: F,
) -> Result<JobProcessResult, AppError>
where
    F: Fn(WorkerProgressUpdate) + Send + Sync + Clone + 'static,
{
    ensure_not_cancelled(cancel_rx)?;

    let started = Instant::now();
    let tools = tools::resolve_tools(settings)?;
    let resolved_encoder = encoders::resolve_active_encoder(&tools.ffmpeg, settings).await?;
    let source_path = Path::new(&job.source_path);

    if safe_replace::recover_interrupted_replace(source_path, &job.id)? {
        tracing::warn!(
            "Original nach unterbrochenem Ersetzen wiederhergestellt: {}",
            source_path.display()
        );
    }
    if !source_path.exists() {
        return Err(AppError::NotFound(format!(
            "Quelldatei '{}' nicht gefunden",
            source_path.display()
        )));
    }
    safe_replace::ensure_source_dir_writable(source_path, settings)?;
    safe_replace::ensure_no_name_conflict(source_path, settings)?;
    let source_before = safe_replace::SourceFingerprint::read(source_path)?;

    let lang = settings.language;

    // Basis-Probe sicherstellen, falls der Job noch nicht Just-in-Time geprüft wurde.
    let probe = match precomputed_probe {
        Some(p) => p,
        None => {
            on_update(WorkerProgressUpdate {
                step: QueueStatus::Staging,
                progress_pct: 1.0,
                stage_progress_pct: Some(0.0),
                stage_detail: Some(match lang {
                    AppLanguage::De => "Lese Video-Metadaten (ffprobe)...".to_string(),
                    AppLanguage::En => "Reading video metadata (ffprobe)...".to_string(),
                }),
                staging_location: None,
                determined_cq: None,
                fps: None,
                eta_secs: None,
            });
            let _guard = nas_lock.acquire().await;
            ffprobe::probe_file(&tools.ffprobe, source_path).await?
        }
    };
    ensure_not_cancelled(cancel_rx)?;

    if probe.file_size_bytes != source_before.size {
        return Err(AppError::SourceProtected(format!(
            "'{}' wird gerade von einem anderen Programm geändert. Später erneut versuchen.",
            source_path.display()
        )));
    }

    if let Some(profile) = probe.dolby_vision_profile {
        return skip_dolby_vision(job, db, settings, &probe, profile, started);
    }

    ensure_no_missing_data(source_path, &probe, nas_lock, lang).await?;
    ensure_not_cancelled(cancel_rx)?;

    // Einmaliger DB-Status-Write beim Start (reicht für Crash-Recovery via `reset_interrupted_jobs`;
    // alle weiteren Phasenwechsel bleiben zur SSD-Schonung rein im RAM über `on_update`).
    db.update_job_status(&job.id, QueueStatus::Analyzing, 2.0, None, None)?;

    // 1. „Sample-First“-Qualitätsmessung im Rust-RAM (0 Bytes SSD-Schreiblast, kein Vorab-Download!)
    let mut ram_analysis: Option<(ab_av1::CrfSearchOutcome, idet::IdetResult)> = None;
    let free_ram_for_analysis = ram_crf::query_available_ram_bytes();
    if ram_crf::can_use_ram_sample_search(&probe, free_ram_for_analysis) {
        on_update(WorkerProgressUpdate {
            step: QueueStatus::Analyzing,
            progress_pct: 4.0,
            stage_progress_pct: Some(5.0),
            stage_detail: Some(match lang {
                AppLanguage::De => "Ziehe kurze Stichproben in den RAM...".to_string(),
                AppLanguage::En => "Extracting short samples into RAM...".to_string(),
            }),
            staging_location: Some(StagingLocation::Ram),
            determined_cq: None,
            fps: None,
            eta_secs: None,
        });

        match ram_crf::extract_samples_to_ram(
            &tools.ffmpeg,
            source_path,
            &probe,
            settings,
            nas_lock,
            cancel_rx,
        )
        .await
        {
            Ok(sample_set) => {
                ensure_not_cancelled(cancel_rx)?;

                on_update(WorkerProgressUpdate {
                    step: QueueStatus::Analyzing,
                    progress_pct: 8.0,
                    stage_progress_pct: Some(12.0),
                    stage_detail: Some(match lang {
                        AppLanguage::De => "Halbbild-Prüfung (idet) im RAM...".to_string(),
                        AppLanguage::En => "Running interlace detection (idet) in RAM...".to_string(),
                    }),
                    staging_location: Some(StagingLocation::Ram),
                    determined_cq: None,
                    fps: None,
                    eta_secs: None,
                });

                let idet_attempt = ram_crf::detect_interlacing_from_ram(
                    &tools.ffmpeg,
                    &sample_set,
                    probe.width,
                    probe.height,
                    cancel_rx,
                )
                .await;

                match idet_attempt {
                    Ok(idet_res) => {
                        ensure_not_cancelled(cancel_rx)?;
                        on_update(WorkerProgressUpdate {
                            step: QueueStatus::Analyzing,
                            progress_pct: 10.0,
                            stage_progress_pct: Some(18.0),
                            stage_detail: Some(match lang {
                                AppLanguage::De => {
                                    "Ermittle optimale Qualität im RAM (0 SSD-Writes)...".to_string()
                                }
                                AppLanguage::En => {
                                    "Finding optimal quality in RAM (0 SSD writes)...".to_string()
                                }
                            }),
                            staging_location: Some(StagingLocation::Ram),
                            determined_cq: None,
                            fps: None,
                            eta_secs: None,
                        });

                        let on_ram_progress = on_update.clone();
                        let settings_for_ram = settings.clone();
                        let ram_analyze_started = Instant::now();
                        match ram_crf::run_ram_crf_search(
                            &tools.ffmpeg,
                            &sample_set,
                            resolved_encoder,
                            settings,
                            idet_res.interlaced,
                            &probe,
                            cancel_rx,
                            move |prog| {
                                let search_pct = ab_av1::estimate_crf_search_progress_pct(
                                    prog.completed_samples,
                                    prog.sample_pct,
                                );
                                let stage_pct = (18.0 + search_pct * 0.82).clamp(18.0, 98.0);
                                let overall_pct = 10.0 + (stage_pct * 0.20);
                                let elapsed = ram_analyze_started.elapsed().as_secs_f64();
                                let eta_secs = if search_pct >= 5.0 && elapsed >= 3.0 {
                                    ab_av1::estimate_eta_secs(
                                        Some(search_pct),
                                        elapsed,
                                        None,
                                        None,
                                        0.0,
                                    )
                                } else {
                                    None
                                };
                                on_ram_progress(WorkerProgressUpdate {
                                    step: QueueStatus::Analyzing,
                                    progress_pct: overall_pct,
                                    stage_progress_pct: Some(stage_pct),
                                    stage_detail: Some(format_crf_search_detail(
                                        &prog,
                                        &settings_for_ram,
                                    )),
                                    staging_location: Some(StagingLocation::Ram),
                                    determined_cq: prog
                                        .latest_sample
                                        .as_ref()
                                        .map(|s| s.crf),
                                    fps: prog.fps,
                                    eta_secs,
                                });
                            },
                        )
                        .await
                        {
                            Ok(outcome) => {
                                ram_analysis = Some((outcome, idet_res));
                            }
                            Err(AppError::Cancelled) => return Err(AppError::Cancelled),
                            Err(err) => {
                                tracing::warn!(
                                    "RAM-Qualitätsmessung für '{}' fehlgeschlagen, weiche auf Standard-Pipeline aus: {}",
                                    job.file_name,
                                    err
                                );
                            }
                        }
                    }
                    Err(AppError::Cancelled) => return Err(AppError::Cancelled),
                    Err(err) => {
                        tracing::warn!(
                            "RAM-idet für '{}' fehlgeschlagen, weiche auf Standard-Pipeline aus: {}",
                            job.file_name,
                            err
                        );
                    }
                }
                // `sample_set` wird hier sofort gedroppt (RAM sofort wieder frei).
            }
            Err(AppError::Cancelled) => return Err(AppError::Cancelled),
            Err(err) => {
                tracing::warn!(
                    "RAM-Sample-Schnitt für '{}' nicht möglich, weiche auf Standard-Pipeline aus: {}",
                    job.file_name,
                    err
                );
            }
        }
    }

    // Ergebnis aus RAM-Voranalyse sofort auswerten: Bei zu geringer Ersparnis abbrechen,
    // OHNE dass die große Quelldatei jemals kopiert oder auf die SSD geschrieben wurde!
    let (best, idet_res, mut pre_staged_disk): (
        ab_av1::CrfSearchResult,
        idet::IdetResult,
        Option<(staging::StagingLease, std::path::PathBuf, ffprobe::ProbeResult)>,
    ) = if let Some((search, idet_res)) = ram_analysis {
        match search {
            CrfSearchOutcome::Found(found) => (found, idet_res, None),
            CrfSearchOutcome::InsufficientSavings { attempts, .. } => {
                let (predicted_savings_pct, determined_cq, quality_score, reason_message) =
                    match ab_av1::diagnose_failed_crf_search(&attempts, settings) {
                        ab_av1::CrfSearchSkipDiagnosis::InsufficientSavings {
                            predicted_savings_pct,
                            ..
                        } => (
                            predicted_savings_pct,
                            None,
                            None,
                            format_insufficient_savings_reason(settings, predicted_savings_pct),
                        ),
                        ab_av1::CrfSearchSkipDiagnosis::QualityTargetUnreachable {
                            best_attempt,
                            best_score,
                        } => {
                            let best_cq = best_attempt.crf;
                            (
                                None,
                                Some(best_cq),
                                Some(best_score),
                                format_unreachable_quality_reason(settings, best_cq, best_score),
                            )
                        }
                    };

                let now = Utc::now().to_rfc3339();
                db.add_skip_entry(&SkipListEntry {
                    source_path: job.source_path.clone(),
                    file_name: job.file_name.clone(),
                    file_size_bytes: probe.file_size_bytes as i64,
                    file_mtime: None,
                    reason: SkipReason::LowSavings,
                    predicted_savings_pct,
                    details: Some(reason_message.clone()),
                    created_at: now.clone(),
                })?;
                db.record_job_history(&JobHistoryEntry {
                    id: Uuid::new_v4().to_string(),
                    source_path: job.source_path.clone(),
                    output_path: None,
                    file_name: job.file_name.clone(),
                    old_size_bytes: probe.file_size_bytes as i64,
                    new_size_bytes: None,
                    savings_bytes: 0,
                    savings_pct: predicted_savings_pct,
                    determined_cq,
                    quality_metric: Some(settings.quality_metric.as_str().to_string()),
                    quality_score,
                    encoder_profile: Some(settings.encoder_profile.as_str().to_string()),
                    duration_secs: started.elapsed().as_secs_f64(),
                    status: HistoryStatus::Skipped,
                    error_log: Some(reason_message.clone()),
                    finished_at: now,
                })?;
                let _ = db.complete_and_remove_queue_job(&job.id)?;

                return Ok(JobProcessResult::SkippedLowSavings {
                    predicted_savings_pct,
                    reason: reason_message,
                });
            }
        }
    } else {
        // Fallback-Pfad (kurze Clips < 30 s, wenig freier RAM oder nicht-streamfähiger Container):
        // Datei in Arbeitsordner holen (mit Single-Pass-Remux ohne Doppelkopie) & ab-av1 crf-search nutzen.
        let estimated_out = (probe.file_size_bytes as f64 * 0.75) as u64;
        let lease =
            staging.allocate_job_dir(&job.id, probe.file_size_bytes, estimated_out, settings)?;
        let staging_loc = lease.location();

        on_update(WorkerProgressUpdate {
            step: QueueStatus::Staging,
            progress_pct: 3.0,
            stage_progress_pct: Some(0.0),
            stage_detail: Some(match lang {
                AppLanguage::De => "Warte auf Lesezugriff...".to_string(),
                AppLanguage::En => "Waiting for storage read...".to_string(),
            }),
            staging_location: Some(staging_loc),
            determined_cq: None,
            fps: None,
            eta_secs: None,
        });

        let (working_input, effective_probe) = if preprocess::needs_input_remux(
            source_path,
            &probe,
            settings,
        ) {
            on_update(WorkerProgressUpdate {
                step: QueueStatus::Staging,
                progress_pct: 6.0,
                stage_progress_pct: Some(50.0),
                stage_detail: Some(match lang {
                    AppLanguage::De => "Bereinige Container & Streams direkt...".to_string(),
                    AppLanguage::En => "Cleaning container & streams directly...".to_string(),
                }),
                staging_location: Some(staging_loc),
                determined_cq: None,
                fps: None,
                eta_secs: None,
            });
            let direct_res = {
                let _guard = nas_lock.acquire().await;
                preprocess::remux_direct_from_source(
                    &tools.ffmpeg,
                    source_path,
                    &lease,
                    &probe,
                    settings,
                    cancel_rx,
                )
                .await?
            };
            if let Some(pair) = direct_res {
                pair
            } else {
                let staged_input = lease.staged_input_path(&job.file_name);
                let stage_started = Instant::now();
                let on_stage_progress = on_update.clone();
                nas_lock
                    .copy_from_nas_with_progress(
                        source_path.to_path_buf(),
                        staged_input.clone(),
                        move |copied, total| {
                            let stage_pct = if total > 0 {
                                ((copied as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
                            } else {
                                0.0
                            };
                            let eta_secs = estimate_transfer_eta_secs(
                                copied,
                                total,
                                stage_started.elapsed().as_secs_f64(),
                            );
                            on_stage_progress(WorkerProgressUpdate {
                                step: QueueStatus::Staging,
                                progress_pct: 3.0 + stage_pct * 0.12,
                                stage_progress_pct: Some(stage_pct),
                                stage_detail: Some(format_copy_detail(copied, total, lang)),
                                staging_location: Some(staging_loc),
                                determined_cq: None,
                                fps: None,
                                eta_secs,
                            });
                        },
                    )
                    .await?;
                preprocess::remux_input_if_needed(
                    &tools.ffmpeg,
                    &staged_input,
                    &lease,
                    &probe,
                    settings,
                    cancel_rx,
                )
                .await?
            }
        } else {
            let staged_input = lease.staged_input_path(&job.file_name);
            let stage_started = Instant::now();
            let on_stage_progress = on_update.clone();
            nas_lock
                .copy_from_nas_with_progress(
                    source_path.to_path_buf(),
                    staged_input.clone(),
                    move |copied, total| {
                        let stage_pct = if total > 0 {
                            ((copied as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
                        } else {
                            0.0
                        };
                        let eta_secs = estimate_transfer_eta_secs(
                            copied,
                            total,
                            stage_started.elapsed().as_secs_f64(),
                        );
                        on_stage_progress(WorkerProgressUpdate {
                            step: QueueStatus::Staging,
                            progress_pct: 3.0 + stage_pct * 0.12,
                            stage_progress_pct: Some(stage_pct),
                            stage_detail: Some(format_copy_detail(copied, total, lang)),
                            staging_location: Some(staging_loc),
                            determined_cq: None,
                            fps: None,
                            eta_secs,
                        });
                    },
                )
                .await?;
            (staged_input, probe.clone())
        };
        ensure_not_cancelled(cancel_rx)?;

        on_update(WorkerProgressUpdate {
            step: QueueStatus::Analyzing,
            progress_pct: 16.0,
            stage_progress_pct: Some(4.0),
            stage_detail: Some(match lang {
                AppLanguage::De => "Halbbild-Prüfung (idet) läuft...".to_string(),
                AppLanguage::En => "Running interlace detection (idet)...".to_string(),
            }),
            staging_location: Some(staging_loc),
            determined_cq: None,
            fps: None,
            eta_secs: None,
        });

        let idet_res = idet::detect_interlacing_cancellable(
            &tools.ffmpeg,
            &working_input,
            probe.width,
            probe.height,
            probe.duration_secs,
            cancel_rx,
        )
        .await?;
        ensure_not_cancelled(cancel_rx)?;

        on_update(WorkerProgressUpdate {
            step: QueueStatus::Analyzing,
            progress_pct: 18.0,
            stage_progress_pct: Some(10.0),
            stage_detail: Some(match lang {
                AppLanguage::De => "Ermittle optimale Qualitätseinstellungen...".to_string(),
                AppLanguage::En => "Finding optimal quality settings...".to_string(),
            }),
            staging_location: Some(staging_loc),
            determined_cq: None,
            fps: None,
            eta_secs: None,
        });

        let sample_dir = lease.ab_av1_temp_dir();
        std::fs::create_dir_all(&sample_dir)?;

        let on_analyze_progress = on_update.clone();
        let settings_for_analyze = settings.clone();
        let analyze_started = Instant::now();
        let search = ab_av1::run_crf_search_cancellable_with_progress(
            &tools.ab_av1,
            &working_input,
            &sample_dir,
            resolved_encoder,
            settings,
            idet_res.interlaced,
            Some(&effective_probe),
            cancel_rx,
            move |prog| {
                let search_pct = ab_av1::estimate_crf_search_progress_pct(
                    prog.completed_samples,
                    prog.sample_pct,
                );
                let stage_pct = (10.0 + search_pct * 0.90).clamp(10.0, 98.0);
                let overall_pct = 18.0 + (stage_pct * 0.20);
                let analyze_elapsed = analyze_started.elapsed().as_secs_f64();
                let eta_secs = if search_pct >= 5.0 && analyze_elapsed >= 3.0 {
                    ab_av1::estimate_eta_secs(Some(search_pct), analyze_elapsed, None, None, 0.0)
                } else {
                    None
                };
                on_analyze_progress(WorkerProgressUpdate {
                    step: QueueStatus::Analyzing,
                    progress_pct: overall_pct,
                    stage_progress_pct: Some(stage_pct),
                    stage_detail: Some(format_crf_search_detail(&prog, &settings_for_analyze)),
                    staging_location: Some(staging_loc),
                    determined_cq: prog.latest_sample.as_ref().map(|s| s.crf),
                    fps: prog.fps,
                    eta_secs,
                });
            },
        )
        .await?;

        match search {
            CrfSearchOutcome::Found(found) => {
                (found, idet_res, Some((lease, working_input, effective_probe)))
            }
            CrfSearchOutcome::InsufficientSavings { attempts, .. } => {
                lease.remove_staged_input(&working_input);
                let _ = lease.cleanup();

                let (predicted_savings_pct, determined_cq, quality_score, reason_message) =
                    match ab_av1::diagnose_failed_crf_search(&attempts, settings) {
                        ab_av1::CrfSearchSkipDiagnosis::InsufficientSavings {
                            predicted_savings_pct,
                            ..
                        } => (
                            predicted_savings_pct,
                            None,
                            None,
                            format_insufficient_savings_reason(settings, predicted_savings_pct),
                        ),
                        ab_av1::CrfSearchSkipDiagnosis::QualityTargetUnreachable {
                            best_attempt,
                            best_score,
                        } => {
                            let best_cq = best_attempt.crf;
                            (
                                None,
                                Some(best_cq),
                                Some(best_score),
                                format_unreachable_quality_reason(settings, best_cq, best_score),
                            )
                        }
                    };

                let now = Utc::now().to_rfc3339();
                db.add_skip_entry(&SkipListEntry {
                    source_path: job.source_path.clone(),
                    file_name: job.file_name.clone(),
                    file_size_bytes: probe.file_size_bytes as i64,
                    file_mtime: None,
                    reason: SkipReason::LowSavings,
                    predicted_savings_pct,
                    details: Some(reason_message.clone()),
                    created_at: now.clone(),
                })?;
                db.record_job_history(&JobHistoryEntry {
                    id: Uuid::new_v4().to_string(),
                    source_path: job.source_path.clone(),
                    output_path: None,
                    file_name: job.file_name.clone(),
                    old_size_bytes: probe.file_size_bytes as i64,
                    new_size_bytes: None,
                    savings_bytes: 0,
                    savings_pct: predicted_savings_pct,
                    determined_cq,
                    quality_metric: Some(settings.quality_metric.as_str().to_string()),
                    quality_score,
                    encoder_profile: Some(settings.encoder_profile.as_str().to_string()),
                    duration_secs: started.elapsed().as_secs_f64(),
                    status: HistoryStatus::Skipped,
                    error_log: Some(reason_message.clone()),
                    finished_at: now,
                })?;
                let _ = db.complete_and_remove_queue_job(&job.id)?;

                return Ok(JobProcessResult::SkippedLowSavings {
                    predicted_savings_pct,
                    reason: reason_message,
                });
            }
        }
    };

    let cq = best.best.crf;
    let quality_score = best.best.vmaf.or(best.best.xpsnr);

    // 2. Finales Encoding (erst JETZT, nachdem das Video die Qualitätsprüfung bestanden hat!)
    //    Bevorzugt direkt aus dem dynamischen Rust-RAM-Quellpuffer (0 SSD-Writes für die Quelle).
    let codec_label = resolved_encoder.codec.display_label();
    let bit_label = if resolved_encoder.codec.supports_10bit() {
        "10-Bit"
    } else {
        "8-Bit"
    };
    let backend_label = resolved_encoder.backend.display_label();
    let encode_detail = format!("{codec_label} {bit_label} ({backend_label} · CQ {})", format_cq(cq, lang));
    let initial_eta = (best.best.predicted_encode_seconds > 0.5)
        .then(|| best.best.predicted_encode_seconds.round() as i64);

    let stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");

    let (lease, staged_output, staging_loc) = if let Some((lease, working_input, effective_probe)) =
        pre_staged_disk.take()
    {
        let staging_loc = lease.location();
        on_update(WorkerProgressUpdate {
            step: QueueStatus::Encoding,
            progress_pct: 38.0,
            stage_progress_pct: Some(0.0),
            stage_detail: Some(encode_detail.clone()),
            staging_location: Some(staging_loc),
            determined_cq: Some(cq),
            fps: None,
            eta_secs: initial_eta,
        });

        let staged_output =
            lease.staged_output_path(stem, resolved_encoder.codec, settings.output_format);
        let encode_started = Instant::now();
        let video_fps = probe.fps;
        let total_duration = probe.duration_secs;
        let on_encode_progress = on_update.clone();

        ab_av1::run_encode_cancellable(
            &tools.ab_av1,
            &working_input,
            &staged_output,
            best.best.crf,
            probe.duration_secs,
            resolved_encoder,
            settings,
            idet_res.interlaced,
            Some(&effective_probe),
            cancel_rx,
            move |prog| {
                let stage_pct = prog.progress_pct.map(|p| p.clamp(0.0, 100.0));
                let mapped_pct = stage_pct.map(|p| 38.0 + (p * 0.48)).unwrap_or(42.0);
                let eta_secs = prog
                    .eta_secs
                    .or_else(|| {
                        ab_av1::estimate_eta_secs(
                            stage_pct,
                            encode_started.elapsed().as_secs_f64(),
                            prog.fps,
                            video_fps,
                            total_duration,
                        )
                    })
                    .or(initial_eta);
                on_encode_progress(WorkerProgressUpdate {
                    step: QueueStatus::Encoding,
                    progress_pct: mapped_pct,
                    stage_progress_pct: stage_pct,
                    stage_detail: Some(encode_detail.clone()),
                    staging_location: Some(staging_loc),
                    determined_cq: Some(cq),
                    fps: prog.fps,
                    eta_secs,
                });
            },
        )
        .await?;

        lease.remove_staged_input(&working_input);
        (lease, staged_output, staging_loc)
    } else {
        // RAM-Voranalyse hat bestanden -> prüfen, ob auch die Quelldatei in den freien System-RAM passt!
        let free_ram_now = ram_crf::query_available_ram_bytes();
        let estimated_out = best
            .best
            .predicted_encode_size
            .max((probe.file_size_bytes as f64 * 0.65) as u64);

        if ram_encode::can_buffer_source_in_ram(source_path, &probe, settings, free_ram_now) {
            // Nur Platz für die fertige, geschrumpfte Ausgabedatei reservieren (Quelle bleibt im RAM!)
            let lease = staging.allocate_job_dir(&job.id, 0, estimated_out, settings)?;
            let staged_output =
                lease.staged_output_path(stem, resolved_encoder.codec, settings.output_format);

            on_update(WorkerProgressUpdate {
                step: QueueStatus::Staging,
                progress_pct: 30.0,
                stage_progress_pct: Some(0.0),
                stage_detail: Some(match lang {
                    AppLanguage::De => "Lade Quelle in den Arbeitsspeicher (RAM)...".to_string(),
                    AppLanguage::En => "Loading source into system memory (RAM)...".to_string(),
                }),
                staging_location: Some(StagingLocation::Ram),
                determined_cq: Some(cq),
                fps: None,
                eta_secs: None,
            });

            let ram_load_started = Instant::now();
            let on_ram_load = on_update.clone();
            match ram_encode::load_source_to_ram_with_progress(
                &tools.ffmpeg,
                source_path,
                &probe,
                settings,
                nas_lock,
                cancel_rx,
                move |copied, total| {
                    let stage_pct = if total > 0 {
                        ((copied as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
                    } else {
                        0.0
                    };
                    let eta_secs = estimate_transfer_eta_secs(
                        copied,
                        total,
                        ram_load_started.elapsed().as_secs_f64(),
                    );
                    on_ram_load(WorkerProgressUpdate {
                        step: QueueStatus::Staging,
                        progress_pct: 30.0 + stage_pct * 0.08,
                        stage_progress_pct: Some(stage_pct),
                        stage_detail: Some(format_copy_detail(copied, total, lang)),
                        staging_location: Some(StagingLocation::Ram),
                        determined_cq: Some(cq),
                        fps: None,
                        eta_secs,
                    });
                },
            )
            .await
            {
                Ok((ram_source, is_mkv, effective_probe)) => {
                    ensure_not_cancelled(cancel_rx)?;
                    on_update(WorkerProgressUpdate {
                        step: QueueStatus::Encoding,
                        progress_pct: 38.0,
                        stage_progress_pct: Some(0.0),
                        stage_detail: Some(encode_detail.clone()),
                        staging_location: Some(StagingLocation::Ram),
                        determined_cq: Some(cq),
                        fps: None,
                        eta_secs: initial_eta,
                    });

                    let encode_started = Instant::now();
                    let video_fps = probe.fps;
                    let total_duration = probe.duration_secs;
                    let on_encode_progress = on_update.clone();

                    ram_encode::run_encode_from_ram_cancellable(
                        &tools.ffmpeg,
                        ram_source,
                        is_mkv,
                        &staged_output,
                        best.best.crf,
                        resolved_encoder,
                        settings,
                        idet_res.interlaced,
                        &effective_probe,
                        cancel_rx,
                        move |prog| {
                            let stage_pct = prog.progress_pct.map(|p| p.clamp(0.0, 100.0));
                            let mapped_pct = stage_pct.map(|p| 38.0 + (p * 0.48)).unwrap_or(42.0);
                            let eta_secs = prog
                                .eta_secs
                                .or_else(|| {
                                    ab_av1::estimate_eta_secs(
                                        stage_pct,
                                        encode_started.elapsed().as_secs_f64(),
                                        prog.fps,
                                        video_fps,
                                        total_duration,
                                    )
                                })
                                .or(initial_eta);
                            on_encode_progress(WorkerProgressUpdate {
                                step: QueueStatus::Encoding,
                                progress_pct: mapped_pct,
                                stage_progress_pct: stage_pct,
                                stage_detail: Some(encode_detail.clone()),
                                staging_location: Some(StagingLocation::Ram),
                                determined_cq: Some(cq),
                                fps: prog.fps,
                                eta_secs,
                            });
                        },
                    )
                    .await?;

                    (lease, staged_output, StagingLocation::Ram)
                }
                Err(AppError::Cancelled) => return Err(AppError::Cancelled),
                Err(err) => {
                    tracing::warn!(
                        "RAM-Quellpuffer für '{}' fehlgeschlagen, weiche auf SSD-Staging aus: {}",
                        job.file_name,
                        err
                    );
                    let _ = lease.cleanup();
                    let disk_lease = staging.allocate_job_dir(
                        &job.id,
                        probe.file_size_bytes,
                        estimated_out,
                        settings,
                    )?;
                    let staging_loc = disk_lease.location();
                    let (working_input, effective_probe) =
                        stage_source_to_disk_single_pass(
                            &tools.ffmpeg,
                            source_path,
                            &job.file_name,
                            &disk_lease,
                            &probe,
                            settings,
                            nas_lock,
                            cancel_rx,
                            on_update.clone(),
                            Some(cq),
                        )
                        .await?;
                    let staged_output = disk_lease.staged_output_path(
                        stem,
                        resolved_encoder.codec,
                        settings.output_format,
                    );
                    let encode_started = Instant::now();
                    let video_fps = probe.fps;
                    let total_duration = probe.duration_secs;
                    let on_encode_progress = on_update.clone();

                    ab_av1::run_encode_cancellable(
                        &tools.ab_av1,
                        &working_input,
                        &staged_output,
                        best.best.crf,
                        probe.duration_secs,
                        resolved_encoder,
                        settings,
                        idet_res.interlaced,
                        Some(&effective_probe),
                        cancel_rx,
                        move |prog| {
                            let stage_pct = prog.progress_pct.map(|p| p.clamp(0.0, 100.0));
                            let mapped_pct = stage_pct.map(|p| 38.0 + (p * 0.48)).unwrap_or(42.0);
                            let eta_secs = prog
                                .eta_secs
                                .or_else(|| {
                                    ab_av1::estimate_eta_secs(
                                        stage_pct,
                                        encode_started.elapsed().as_secs_f64(),
                                        prog.fps,
                                        video_fps,
                                        total_duration,
                                    )
                                })
                                .or(initial_eta);
                            on_encode_progress(WorkerProgressUpdate {
                                step: QueueStatus::Encoding,
                                progress_pct: mapped_pct,
                                stage_progress_pct: stage_pct,
                                stage_detail: Some(encode_detail.clone()),
                                staging_location: Some(staging_loc),
                                determined_cq: Some(cq),
                                fps: prog.fps,
                                eta_secs,
                            });
                        },
                    )
                    .await?;
                    disk_lease.remove_staged_input(&working_input);
                    (disk_lease, staged_output, staging_loc)
                }
            }
        } else {
            // Übergroße Datei oder MP4 mit Untertiteln -> SSD-Staging mit Single-Pass-Remux
            let disk_lease = staging.allocate_job_dir(
                &job.id,
                probe.file_size_bytes,
                estimated_out,
                settings,
            )?;
            let staging_loc = disk_lease.location();
            let (working_input, effective_probe) = stage_source_to_disk_single_pass(
                &tools.ffmpeg,
                source_path,
                &job.file_name,
                &disk_lease,
                &probe,
                settings,
                nas_lock,
                cancel_rx,
                on_update.clone(),
                Some(cq),
            )
            .await?;

            on_update(WorkerProgressUpdate {
                step: QueueStatus::Encoding,
                progress_pct: 38.0,
                stage_progress_pct: Some(0.0),
                stage_detail: Some(encode_detail.clone()),
                staging_location: Some(staging_loc),
                determined_cq: Some(cq),
                fps: None,
                eta_secs: initial_eta,
            });

            let staged_output = disk_lease.staged_output_path(
                stem,
                resolved_encoder.codec,
                settings.output_format,
            );
            let encode_started = Instant::now();
            let video_fps = probe.fps;
            let total_duration = probe.duration_secs;
            let on_encode_progress = on_update.clone();

            ab_av1::run_encode_cancellable(
                &tools.ab_av1,
                &working_input,
                &staged_output,
                best.best.crf,
                probe.duration_secs,
                resolved_encoder,
                settings,
                idet_res.interlaced,
                Some(&effective_probe),
                cancel_rx,
                move |prog| {
                    let stage_pct = prog.progress_pct.map(|p| p.clamp(0.0, 100.0));
                    let mapped_pct = stage_pct.map(|p| 38.0 + (p * 0.48)).unwrap_or(42.0);
                    let eta_secs = prog
                        .eta_secs
                        .or_else(|| {
                            ab_av1::estimate_eta_secs(
                                stage_pct,
                                encode_started.elapsed().as_secs_f64(),
                                prog.fps,
                                video_fps,
                                total_duration,
                            )
                        })
                        .or(initial_eta);
                    on_encode_progress(WorkerProgressUpdate {
                        step: QueueStatus::Encoding,
                        progress_pct: mapped_pct,
                        stage_progress_pct: stage_pct,
                        stage_detail: Some(encode_detail.clone()),
                        staging_location: Some(staging_loc),
                        determined_cq: Some(cq),
                        fps: prog.fps,
                        eta_secs,
                    });
                },
            )
            .await?;
            disk_lease.remove_staged_input(&working_input);
            (disk_lease, staged_output, staging_loc)
        }
    };
    ensure_not_cancelled(cancel_rx)?;

    // 3b. Filmkorn wiederherstellen (optional, best effort): vor der Größenprüfung, damit die
    // Ersparnis inklusive Korn-Beschreibung gemessen wird.
    match film_grain::grain_applicable(settings, resolved_encoder.codec, &probe, idet_res.interlaced) {
        Ok(()) => {
            on_update(WorkerProgressUpdate {
                step: QueueStatus::Verifying,
                progress_pct: 86.0,
                stage_progress_pct: None,
                stage_detail: Some(match lang {
                    AppLanguage::De => "Messe Filmkorn & trage es ein...".to_string(),
                    AppLanguage::En => "Measuring & restoring film grain...".to_string(),
                }),
                staging_location: Some(staging_loc),
                determined_cq: Some(cq),
                fps: None,
                eta_secs: None,
            });
            match film_grain::restore_film_grain(
                &tools.ffmpeg,
                &tools.ffprobe,
                source_path,
                &staged_output,
                &probe,
            )
            .await
            {
                Ok(film_grain::GrainOutcome::Applied { luma_strength }) => tracing::info!(
                    "Filmkorn eingetragen (Stärke {luma_strength:.1}): {}",
                    job.file_name
                ),
                Ok(film_grain::GrainOutcome::Skipped(why)) => {
                    tracing::info!("Filmkorn übersprungen ({why}): {}", job.file_name)
                }
                Err(err) => tracing::warn!(
                    "Filmkorn fehlgeschlagen, Encode bleibt ohne Korn ({err}): {}",
                    job.file_name
                ),
            }
            ensure_not_cancelled(cancel_rx)?;
        }
        Err(why) if settings.restore_film_grain => {
            tracing::info!("Filmkorn nicht angewendet ({why}): {}", job.file_name)
        }
        Err(_) => {}
    }

    // 4. Verifizierung (Laufzeit & Größenschutz, 86% -> 91%)
    on_update(WorkerProgressUpdate {
        step: QueueStatus::Verifying,
        progress_pct: 86.0,
        stage_progress_pct: None,
        stage_detail: Some(match lang {
            AppLanguage::De => {
                format!("Prüfe {codec_label}-Stream, Laufzeit & Dateigröße...")
            }
            AppLanguage::En => {
                format!("Verifying {codec_label} stream, duration & size...")
            }
        }),
        staging_location: Some(staging_loc),
        determined_cq: Some(cq),
        fps: None,
        eta_secs: None,
    });

    let verify_report = match safe_replace::verify_encoded_file(
        &tools.ffmpeg,
        &tools.ffprobe,
        source_path,
        &probe,
        &staged_output,
        resolved_encoder.codec,
        settings,
        nas_lock,
    )
    .await
    {
        Ok(report) => report,
        Err(AppError::InsufficientSavings {
            actual_savings_pct, ..
        }) => {
            let _ = lease.cleanup();
            let reason_message =
                format_post_encode_size_guard_reason(settings, actual_savings_pct);
            let now = Utc::now().to_rfc3339();
            db.add_skip_entry(&SkipListEntry {
                source_path: job.source_path.clone(),
                file_name: job.file_name.clone(),
                file_size_bytes: probe.file_size_bytes as i64,
                file_mtime: None,
                reason: SkipReason::LowSavings,
                predicted_savings_pct: Some(actual_savings_pct),
                details: Some(reason_message.clone()),
                created_at: now.clone(),
            })?;
            db.record_job_history(&JobHistoryEntry {
                id: Uuid::new_v4().to_string(),
                source_path: job.source_path.clone(),
                output_path: None,
                file_name: job.file_name.clone(),
                old_size_bytes: probe.file_size_bytes as i64,
                new_size_bytes: None,
                savings_bytes: 0,
                savings_pct: Some(actual_savings_pct),
                determined_cq: Some(cq),
                quality_metric: Some(settings.quality_metric.as_str().to_string()),
                quality_score,
                encoder_profile: Some(settings.encoder_profile.as_str().to_string()),
                duration_secs: started.elapsed().as_secs_f64(),
                status: HistoryStatus::Skipped,
                error_log: Some(reason_message.clone()),
                finished_at: now,
            })?;
            let _ = db.complete_and_remove_queue_job(&job.id)?;
            return Ok(JobProcessResult::SkippedLowSavings {
                predicted_savings_pct: Some(actual_savings_pct),
                reason: reason_message,
            });
        }
        Err(err) => return Err(err),
    };
    ensure_not_cancelled(cancel_rx)?;

    // 5. NAS-Kopie & Dry-Run / Safe-Replace (91% -> 100%)
    on_update(WorkerProgressUpdate {
        step: QueueStatus::CopyingBack,
        progress_pct: 91.0,
        stage_progress_pct: Some(0.0),
        stage_detail: Some(match lang {
            AppLanguage::De => "Warte auf Schreibzugriff...".to_string(),
            AppLanguage::En => "Waiting for storage write...".to_string(),
        }),
        staging_location: Some(staging_loc),
        determined_cq: Some(cq),
        fps: None,
        eta_secs: None,
    });

    let copy_back_started = Instant::now();
    let on_copy_back = on_update.clone();
    let finalized = safe_replace::finalize_output_with_progress(
        nas_lock,
        source_path,
        &staged_output,
        source_before,
        &job.id,
        settings,
        move |copied, total| {
            let stage_pct = if total > 0 {
                ((copied as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
            } else {
                0.0
            };
            let eta_secs =
                estimate_transfer_eta_secs(copied, total, copy_back_started.elapsed().as_secs_f64());
            on_copy_back(WorkerProgressUpdate {
                step: QueueStatus::CopyingBack,
                progress_pct: 91.0 + stage_pct * 0.08,
                stage_progress_pct: Some(stage_pct),
                stage_detail: Some(format_copy_detail(copied, total, lang)),
                staging_location: Some(staging_loc),
                determined_cq: Some(cq),
                fps: None,
                eta_secs,
            });
        },
    )
    .await?;

    let _ = lease.cleanup();

    let elapsed = started.elapsed().as_secs_f64();
    let final_path_str = finalized.final_path.to_string_lossy().into_owned();
    let now = Utc::now().to_rfc3339();

    db.record_job_history(&JobHistoryEntry {
        id: Uuid::new_v4().to_string(),
        source_path: job.source_path.clone(),
        output_path: Some(final_path_str.clone()),
        file_name: job.file_name.clone(),
        old_size_bytes: probe.file_size_bytes as i64,
        new_size_bytes: Some(verify_report.output_size_bytes as i64),
        savings_bytes: finalized.savings_bytes,
        savings_pct: Some(finalized.savings_pct),
        determined_cq: Some(cq),
        quality_metric: Some(settings.quality_metric.as_str().to_string()),
        quality_score,
        encoder_profile: Some(settings.encoder_profile.as_str().to_string()),
        duration_secs: elapsed,
        status: finalized.status,
        error_log: None,
        finished_at: now,
    })?;
    let _ = db.complete_and_remove_queue_job(&job.id)?;

    Ok(JobProcessResult::Completed {
        final_path: final_path_str,
        savings_bytes: finalized.savings_bytes,
        savings_pct: finalized.savings_pct,
        cq,
        quality_score,
    })
}

/// Bequemer Wrapper für Einzelausführung ohne externen Abbruchkanal.
pub async fn process_single_job(
    job: &QueueJob,
    db: &Database,
    nas_lock: &NasIoLock,
    staging: &Arc<StagingManager>,
    settings: &AppSettings,
) -> Result<JobProcessResult, AppError> {
    let (_tx, mut rx) = watch::channel(false);
    process_single_job_with_control(job, db, nas_lock, staging, settings, None, &mut rx, |_| {}).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_negative_savings_as_friendly_german_protection_message() {
        let mut settings = AppSettings::default();
        settings.quality_metric = QualityMetric::Vmaf;
        settings.vmaf_target = 95.5;
        settings.min_savings_percent = 12.0;

        let msg = format_insufficient_savings_reason(&settings, Some(-4.83));
        assert!(msg.starts_with("Kein Fehler – Video wurde zum Schutz übersprungen:"));
        assert!(msg.contains("VMAF 95,5"));
        assert!(msg.contains("ca. 4,8 % größer als das Original"));
    }

    #[test]
    fn formats_positive_below_minimum_savings_in_german() {
        let mut settings = AppSettings::default();
        settings.quality_metric = QualityMetric::Vmaf;
        settings.vmaf_target = 95.5;
        settings.min_savings_percent = 12.0;

        let msg = format_insufficient_savings_reason(&settings, Some(3.41));
        assert!(msg.contains("nur ca. 3,4 % Platzersparnis möglich"));
        assert!(msg.contains("Minimum: 12 %"));
    }

    #[test]
    fn formats_unknown_savings_with_xpsnr_target_in_german() {
        let mut settings = AppSettings::default();
        settings.quality_metric = QualityMetric::Xpsnr;
        settings.xpsnr_target = 42.0;
        settings.min_savings_percent = 15.0;

        let msg = format_insufficient_savings_reason(&settings, None);
        assert!(msg.contains("XPSNR 42,0"));
        assert!(msg.contains("mindestens 15 % Platzersparnis"));
    }

    #[test]
    fn formats_insufficient_savings_reason_in_english() {
        let mut settings = AppSettings::default();
        settings.language = AppLanguage::En;
        settings.quality_metric = QualityMetric::Vmaf;
        settings.vmaf_target = 95.5;
        settings.min_savings_percent = 12.0;

        let msg_neg = format_insufficient_savings_reason(&settings, Some(-4.83));
        assert!(msg_neg.starts_with("Not an error – video skipped to protect the original:"));
        assert!(msg_neg.contains("VMAF 95.5"));
        assert!(msg_neg.contains("approx. 4.8% larger"));

        let msg_pos = format_insufficient_savings_reason(&settings, Some(3.41));
        assert!(msg_pos.contains("only approx. 3.4% savings"));
        assert!(msg_pos.contains("minimum: 12%"));
    }

    #[test]
    fn formats_friendly_crf_search_detail_in_de_and_en() {
        let mut settings = AppSettings::default();
        settings.quality_metric = QualityMetric::Vmaf;

        let initial_de = format_crf_search_detail(
            &ab_av1::CrfSearchProgress {
                completed_samples: 0,
                latest_sample: None,
                sample_pct: Some(42.0),
                fps: None,
            },
            &settings,
        );
        assert_eq!(initial_de, "Ermittle optimale Einstellungen – Test 1 (42 %)...");

        let with_sample_de = format_crf_search_detail(
            &ab_av1::CrfSearchProgress {
                completed_samples: 2,
                latest_sample: Some(ab_av1::SampleAttempt {
                    crf: 23.0,
                    from_cache: false,
                    predicted_encode_percent: 38.0,
                    predicted_encode_seconds: 120.0,
                    predicted_encode_size: 1_000_000,
                    vmaf: Some(90.3),
                    xpsnr: None,
                }),
                sample_pct: None,
                fps: None,
            },
            &settings,
        );
        assert_eq!(
            with_sample_de,
            "Ermittle optimale Qualität (Test 2 · CQ 23 · VMAF 90,3 · ca. 62 % kleiner)"
        );

        settings.language = AppLanguage::En;
        let with_sample_en = format_crf_search_detail(
            &ab_av1::CrfSearchProgress {
                completed_samples: 2,
                latest_sample: Some(ab_av1::SampleAttempt {
                    crf: 23.0,
                    from_cache: false,
                    predicted_encode_percent: 38.0,
                    predicted_encode_seconds: 120.0,
                    predicted_encode_size: 1_000_000,
                    vmaf: Some(90.3),
                    xpsnr: None,
                }),
                sample_pct: None,
                fps: None,
            },
            &settings,
        );
        assert_eq!(
            with_sample_en,
            "Finding optimal quality (Test 2 · CQ 23 · VMAF 90.3 · ~62% smaller)"
        );
    }

    #[test]
    fn formats_post_encode_size_guard_reason_in_de_and_en() {
        let mut settings = AppSettings::default();
        settings.min_savings_percent = 12.0;

        let de_below = format_post_encode_size_guard_reason(&settings, 11.47);
        assert!(de_below.starts_with("Kein Fehler – Original nach Kodierung geschützt:"));
        assert!(de_below.contains("11,5 %"));
        assert!(de_below.contains("Minimum: 12 %"));

        let de_larger = format_post_encode_size_guard_reason(&settings, -3.2);
        assert!(de_larger.contains("3,2 % größer"));

        settings.language = AppLanguage::En;
        let en_below = format_post_encode_size_guard_reason(&settings, 11.47);
        assert!(en_below.starts_with("Not an error – original protected after encoding:"));
        assert!(en_below.contains("11.5%"));
        assert!(en_below.contains("minimum: 12%"));

        let en_larger = format_post_encode_size_guard_reason(&settings, -3.2);
        assert!(en_larger.contains("3.2% larger"));
    }

    #[test]
    fn formats_unreachable_quality_reason_in_de_and_en() {
        let mut settings = AppSettings::default();
        settings.quality_metric = QualityMetric::Vmaf;
        settings.vmaf_target = 95.5;

        let de = format_unreachable_quality_reason(&settings, 18.0, 94.32);
        assert!(de.starts_with("Kein Fehler – Video wurde zum Schutz übersprungen:"));
        assert!(de.contains("VMAF 95,5"));
        assert!(de.contains("CQ 18: VMAF 94,3"));

        settings.language = AppLanguage::En;
        let en = format_unreachable_quality_reason(&settings, 18.0, 94.32);
        assert!(en.starts_with("Not an error – video skipped to protect the original:"));
        assert!(en.contains("VMAF 95.5"));
        assert!(en.contains("CQ 18: VMAF 94.3"));
    }

    /// Ganze Pipeline mit echten Werkzeugen: Ersetzen, Schriften, Namenskonflikt, Absturz-Rest.
    #[tokio::test]
    #[ignore = "braucht ffmpeg, ffprobe, ab-av1 im PATH und einen AV1-Encoder"]
    async fn full_job_replaces_safely() {
        let ffmpeg = tools::resolve_binary("", "ffmpeg").expect("ffmpeg");
        let dir = tempfile::tempdir().unwrap();
        let nas_dir = dir.path().join("nas");
        std::fs::create_dir_all(&nas_dir).unwrap();
        let font = dir.path().join("a.ttf");
        std::fs::write(&font, vec![7_u8; 20_000]).unwrap();

        let settings = AppSettings {
            dry_run: false,
            replace_originals: true,
            min_savings_percent: 1.0,
            ssd_fallback_path: dir.path().join("tmp").to_string_lossy().into_owned(),
            ..AppSettings::default()
        };
        std::fs::create_dir_all(&settings.ssd_fallback_path).unwrap();
        let make = |name: &str, size: &str| {
            let path = nas_dir.join(name);
            let mut cmd = std::process::Command::new(&ffmpeg);
            cmd.args(["-v", "error", "-y", "-f", "lavfi", "-i"])
                .arg(format!("testsrc2=s={size}:r=25:d=40,noise=alls=3:allf=t"))
                .args(["-f", "lavfi", "-i", "sine=d=40", "-c:v", "libx264", "-crf", "8"])
                .args(["-preset", "ultrafast", "-c:a", "aac"]);
            if name.ends_with(".mkv") {
                cmd.arg("-attach").arg(&font).args(["-metadata:s:t", "mimetype=font/ttf"]);
            }
            assert!(cmd.arg(&path).status().unwrap().success());
            path
        };
        let run = async |path: &Path| {
            let db = Database::open_in_memory().unwrap();
            let now = Utc::now().to_rfc3339();
            let job = QueueJob {
                id: "e2e-job-1".to_string(),
                source_path: path.to_string_lossy().into_owned(),
                file_name: path.file_name().unwrap().to_string_lossy().into_owned(),
                folder_group: String::new(),
                source_size_bytes: 1,
                priority: 0,
                sort_order: 0,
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
            let (_tx, mut rx) = watch::channel(false);
            process_single_job_with_control(
                &job,
                &db,
                &NasIoLock::new(),
                &Arc::new(StagingManager::new()),
                &settings,
                None,
                &mut rx,
                |_| {},
            )
            .await
        };
        let names = || {
            let mut v: Vec<String> = std::fs::read_dir(&nas_dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            v.sort();
            v
        };

        // 1. MKV mit Schrift, hochkant; das Original liegt noch unter dem Zwischennamen.
        let source = make("hoch.mkv", "720x1280");
        std::fs::rename(&source, nas_dir.join("hoch_tmp_e2ejob1_orig.mkv")).unwrap();
        let done = run(&source).await.unwrap();
        println!("{done:?}");
        assert!(matches!(done, JobProcessResult::Completed { .. }), "{done:?}");
        assert_eq!(names(), ["hoch.mkv"]);
        let probe = ffprobe::probe_file(&tools::resolve_binary("", "ffprobe").unwrap(), &source)
            .await
            .unwrap();
        assert_eq!(probe.video_codec, "av1");
        assert!(probe.has_attachments, "Schrift fehlt");
        std::fs::remove_file(&source).unwrap();

        // 2. MP4, dessen Zielname schon vergeben ist: nichts anfassen.
        let source = make("film.mp4", "1280x720");
        let size = std::fs::metadata(&source).unwrap().len();
        std::fs::write(nas_dir.join("film.mkv"), b"anderer Film").unwrap();
        assert!(matches!(run(&source).await, Err(AppError::SourceProtected(_))));
        assert_eq!(std::fs::metadata(&source).unwrap().len(), size);
        assert_eq!(std::fs::read(nas_dir.join("film.mkv")).unwrap(), b"anderer Film");

        // 3. Ohne Konflikt wird aus der MP4 eine MKV.
        std::fs::remove_file(nas_dir.join("film.mkv")).unwrap();
        let done = run(&source).await.unwrap();
        println!("{done:?}");
        assert!(matches!(done, JobProcessResult::Completed { .. }), "{done:?}");
        assert_eq!(names(), ["film.mkv"]);
    }

    #[test]
    fn shows_cq_without_trailing_zeros() {
        assert_eq!(format_cq(29.0, AppLanguage::De), "29");
        assert_eq!(format_cq(29.5, AppLanguage::De), "29,5");
        assert_eq!(format_cq(29.25, AppLanguage::En), "29.25");
        assert_eq!(format_cq(30.0, AppLanguage::En), "30");
    }
}
