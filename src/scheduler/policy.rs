use crate::models::{AppSettings, EncoderBackend, EncoderProfile};

/// Auflösungs-Klasse für den VRAM-Schutz im Scheduler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionTier {
    Uhd4k,
    HdOrSmaller,
}

impl ResolutionTier {
    pub fn from_dimensions(width: Option<i32>, height: Option<i32>) -> Self {
        match (width, height) {
            (Some(w), _) if w >= 3840 => Self::Uhd4k,
            (_, Some(h)) if h >= 2160 => Self::Uhd4k,
            _ => Self::HdOrSmaller,
        }
    }
}

/// Kompakter Steckbrief eines aktuell laufenden Workers für die Dispatch-Entscheidung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveWorkerSummary {
    pub tier: ResolutionTier,
}

/// VRAM-Sicherheitsreserve (1,5 GiB), die frei bleiben muss, bevor ein weiterer Worker startet.
pub const VRAM_SAFETY_HEADROOM_BYTES: u64 = 1_536 * 1024 * 1024;

/// System-RAM-Sicherheitsreserve (2,0 GiB), die frei bleiben muss, bevor ein weiterer Worker startet.
pub const RAM_SAFETY_HEADROOM_BYTES: u64 = 2_048 * 1024 * 1024;

/// Geschätzter VRAM-Bedarf pro Encode-Worker je nach Auflösung und Encoder-Profil.
pub fn estimated_vram_bytes(tier: ResolutionTier, profile: EncoderProfile) -> u64 {
    const MIB: u64 = 1024 * 1024;
    match (tier, profile) {
        (ResolutionTier::Uhd4k, EncoderProfile::Uhq) => 5_500 * MIB,
        (ResolutionTier::Uhd4k, EncoderProfile::Hq) => 4_000 * MIB,
        (ResolutionTier::HdOrSmaller, EncoderProfile::Uhq) => 2_500 * MIB,
        (ResolutionTier::HdOrSmaller, EncoderProfile::Hq) => 1_800 * MIB,
    }
}

/// Geschätzter System-RAM-Bedarf pro Encode-Worker je nach Auflösung und Encoder-Backend.
pub fn estimated_ram_bytes(tier: ResolutionTier, backend: EncoderBackend) -> u64 {
    const MIB: u64 = 1024 * 1024;
    match (tier, backend) {
        (ResolutionTier::Uhd4k, EncoderBackend::Cpu) => 3_000 * MIB,
        (ResolutionTier::Uhd4k, _) => 2_000 * MIB,
        (ResolutionTier::HdOrSmaller, EncoderBackend::Cpu) => 1_500 * MIB,
        (ResolutionTier::HdOrSmaller, _) => 1_000 * MIB,
    }
}

/// Entscheidet, ob ein neuer Job der Klasse `next_tier` neben `active` gestartet werden darf.
///
/// Regeln:
/// - Bei 4K-Material (oder sobald ein 4K-Job aktiv ist) gilt `max_workers_4k` (Standard: 2).
/// - Bei <= 1080p gilt `max_workers_hd` (Standard: 3–4).
/// - Läuft noch kein Worker, darf der erste Job immer starten (garantierter Fortschritt).
/// - Bei weiteren Workern werden zusätzlich freier NVML-VRAM sowie freier System-RAM inkl. Sicherheitsreserve geprüft.
pub fn can_dispatch_job(
    next_tier: ResolutionTier,
    active: &[ActiveWorkerSummary],
    free_vram_bytes: Option<u64>,
    free_ram_bytes: Option<u64>,
    settings: &AppSettings,
) -> bool {
    let any_4k_active = active.iter().any(|w| w.tier == ResolutionTier::Uhd4k);
    let mut max_slots = if next_tier == ResolutionTier::Uhd4k || any_4k_active {
        usize::from(settings.max_workers_4k.max(1))
    } else {
        usize::from(settings.max_workers_hd.max(1))
    };

    if settings.encoder_backend == EncoderBackend::Cpu {
        let cpu_cap = if next_tier == ResolutionTier::Uhd4k || any_4k_active {
            1
        } else {
            2
        };
        max_slots = max_slots.min(cpu_cap);
    }

    if active.len() >= max_slots {
        return false;
    }

    if active.is_empty() {
        return true;
    }

    if let Some(free) = free_vram_bytes {
        let needed =
            estimated_vram_bytes(next_tier, settings.encoder_profile) + VRAM_SAFETY_HEADROOM_BYTES;
        if free < needed {
            return false;
        }
    }

    if let Some(free_ram) = free_ram_bytes {
        let needed_ram =
            estimated_ram_bytes(next_tier, settings.encoder_backend) + RAM_SAFETY_HEADROOM_BYTES;
        if free_ram < needed_ram {
            return false;
        }
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn enforces_4k_worker_cap() {
        let settings = AppSettings::default(); // max_workers_4k = 2
        let active = vec![
            ActiveWorkerSummary {
                tier: ResolutionTier::Uhd4k,
            },
            ActiveWorkerSummary {
                tier: ResolutionTier::Uhd4k,
            },
        ];

        assert!(!can_dispatch_job(
            ResolutionTier::Uhd4k,
            &active,
            Some(12 * GIB),
            Some(16 * GIB),
            &settings
        ));
    }

    #[test]
    fn enforces_hd_worker_cap() {
        let settings = AppSettings::default(); // max_workers_hd = 4
        let active_three = vec![
            ActiveWorkerSummary {
                tier: ResolutionTier::HdOrSmaller,
            };
            3
        ];
        assert!(can_dispatch_job(
            ResolutionTier::HdOrSmaller,
            &active_three,
            Some(10 * GIB),
            Some(16 * GIB),
            &settings
        ));

        let active_four = vec![
            ActiveWorkerSummary {
                tier: ResolutionTier::HdOrSmaller,
            };
            4
        ];
        assert!(!can_dispatch_job(
            ResolutionTier::HdOrSmaller,
            &active_four,
            Some(10 * GIB),
            Some(16 * GIB),
            &settings
        ));
    }

    #[test]
    fn protects_active_4k_from_hd_oversubscription() {
        let settings = AppSettings::default(); // max_workers_4k = 2
        let active = vec![
            ActiveWorkerSummary {
                tier: ResolutionTier::Uhd4k,
            },
            ActiveWorkerSummary {
                tier: ResolutionTier::HdOrSmaller,
            },
        ];
        assert!(!can_dispatch_job(
            ResolutionTier::HdOrSmaller,
            &active,
            Some(12 * GIB),
            Some(16 * GIB),
            &settings
        ));
    }

    #[test]
    fn enforces_vram_headroom_guard() {
        let settings = AppSettings::default();
        // Erster Worker darf immer starten
        assert!(can_dispatch_job(
            ResolutionTier::Uhd4k,
            &[],
            Some(2 * GIB),
            Some(16 * GIB),
            &settings
        ));

        // Zweiter 4K-UHQ-Worker braucht ~5.5 GiB + 1.5 GiB Reserve = ~7.0 GiB
        let one_active = vec![ActiveWorkerSummary {
            tier: ResolutionTier::Uhd4k,
        }];
        assert!(!can_dispatch_job(
            ResolutionTier::Uhd4k,
            &one_active,
            Some(5 * GIB),
            Some(16 * GIB),
            &settings
        ));
        assert!(can_dispatch_job(
            ResolutionTier::Uhd4k,
            &one_active,
            Some(8 * GIB),
            Some(16 * GIB),
            &settings
        ));
    }

    #[test]
    fn enforces_ram_headroom_guard() {
        let mut settings = AppSettings::default();
        // Erster Worker darf auch bei knappem RAM immer starten
        assert!(can_dispatch_job(
            ResolutionTier::Uhd4k,
            &[],
            Some(12 * GIB),
            Some(1 * GIB),
            &settings
        ));

        // Zweiter 4K-Worker (GPU): 2000 MiB + 2048 MiB Reserve = 4048 MiB (~3.95 GiB)
        let one_4k = vec![ActiveWorkerSummary {
            tier: ResolutionTier::Uhd4k,
        }];
        assert!(!can_dispatch_job(
            ResolutionTier::Uhd4k,
            &one_4k,
            Some(12 * GIB),
            Some(3 * GIB),
            &settings
        ));
        assert!(can_dispatch_job(
            ResolutionTier::Uhd4k,
            &one_4k,
            Some(12 * GIB),
            Some(5 * GIB),
            &settings
        ));

        // Zweiter HD-Worker (GPU): 1000 MiB + 2048 MiB Reserve = 3048 MiB (~2.98 GiB)
        let one_hd = vec![ActiveWorkerSummary {
            tier: ResolutionTier::HdOrSmaller,
        }];
        assert!(!can_dispatch_job(
            ResolutionTier::HdOrSmaller,
            &one_hd,
            Some(12 * GIB),
            Some(2 * GIB),
            &settings
        ));
        assert!(can_dispatch_job(
            ResolutionTier::HdOrSmaller,
            &one_hd,
            Some(12 * GIB),
            Some(4 * GIB),
            &settings
        ));

        // Zweiter HD-Worker (CPU): 1500 MiB + 2048 MiB Reserve = 3548 MiB (~3.46 GiB)
        settings.encoder_backend = EncoderBackend::Cpu;
        assert!(!can_dispatch_job(
            ResolutionTier::HdOrSmaller,
            &one_hd,
            None,
            Some(3 * GIB),
            &settings
        ));
        assert!(can_dispatch_job(
            ResolutionTier::HdOrSmaller,
            &one_hd,
            None,
            Some(4 * GIB),
            &settings
        ));
    }

    #[test]
    fn caps_cpu_software_encoding_workers() {
        let mut settings = AppSettings::default();
        settings.encoder_backend = EncoderBackend::Cpu;
        settings.max_workers_4k = 4;
        settings.max_workers_hd = 6;

        // 4K CPU: max 1 Worker
        assert!(!can_dispatch_job(
            ResolutionTier::Uhd4k,
            &[ActiveWorkerSummary {
                tier: ResolutionTier::Uhd4k,
            }],
            None,
            Some(16 * GIB),
            &settings
        ));

        // HD CPU: max 2 Worker
        let one_hd = vec![ActiveWorkerSummary {
            tier: ResolutionTier::HdOrSmaller,
        }];
        let two_hd = vec![
            ActiveWorkerSummary {
                tier: ResolutionTier::HdOrSmaller,
            };
            2
        ];
        assert!(can_dispatch_job(
            ResolutionTier::HdOrSmaller,
            &one_hd,
            None,
            Some(16 * GIB),
            &settings
        ));
        assert!(!can_dispatch_job(
            ResolutionTier::HdOrSmaller,
            &two_hd,
            None,
            Some(16 * GIB),
            &settings
        ));
    }
}
