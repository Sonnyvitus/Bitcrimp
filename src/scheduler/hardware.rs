use std::path::Path;
use std::sync::Mutex;

use nvml_wrapper::Nvml;
use nvml_wrapper::enum_wrappers::device::TemperatureSensor;
use sysinfo::System;

use crate::media::staging::query_disk_space;
use crate::models::HardwareSnapshot;

struct MonitorInner {
    nvml: Option<Nvml>,
    sys: Option<System>,
}

/// Erfasst Live-Hardware-Metriken über NVML (GPU, Encode %, VRAM, Temp), `sysinfo` (CPU, RAM)
/// sowie den freien/belegten Speicher der konfigurierten RAM-Disk.
pub struct HardwareMonitor {
    inner: Mutex<MonitorInner>,
}

impl Default for HardwareMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl HardwareMonitor {
    pub fn new() -> Self {
        let nvml = Nvml::init().ok();
        let sys = System::new().ok().map(|mut s| {
            s.refresh_cpu_usage();
            s.refresh_memory();
            s
        });

        Self {
            inner: Mutex::new(MonitorInner { nvml, sys }),
        }
    }

    pub fn sample(&self, ramdisk_path: &str) -> HardwareSnapshot {
        let mut snap = HardwareSnapshot::default();

        if let Ok(mut guard) = self.inner.lock() {
            if let Some(ref mut sys) = guard.sys {
                sys.refresh_cpu_usage();
                sys.refresh_memory();
                snap.cpu_usage_pct = f64::from(sys.global_cpu_usage());
                snap.ram_total_bytes = sys.total_memory();
                snap.ram_used_bytes = sys.used_memory();
            }

            if let Some(ref nvml) = guard.nvml
                && let Ok(device) = nvml.device_by_index(0)
            {
                snap.gpu_name = device.name().ok();
                snap.gpu_encode_pct = device
                    .encoder_utilization()
                    .ok()
                    .map(|u| f64::from(u.utilization));
                if let Ok(mem) = device.memory_info() {
                    snap.vram_total_bytes = Some(mem.total);
                    snap.vram_used_bytes = Some(mem.total.saturating_sub(mem.free));
                }
                snap.gpu_temp_c = device.temperature(TemperatureSensor::Gpu).ok();
            }
        }

        let trimmed_ramdisk = ramdisk_path.trim();
        if !trimmed_ramdisk.is_empty()
            && let Ok(space) = query_disk_space(Path::new(trimmed_ramdisk))
        {
            snap.ramdisk_total_bytes = Some(space.total_bytes);
            snap.ramdisk_used_bytes = Some(space.total_bytes.saturating_sub(space.available_bytes));
        }

        snap
    }

    pub fn free_vram_bytes(snapshot: &HardwareSnapshot) -> Option<u64> {
        match (snapshot.vram_total_bytes, snapshot.vram_used_bytes) {
            (Some(total), Some(used)) => Some(total.saturating_sub(used)),
            _ => None,
        }
    }

    pub fn free_ram_bytes(snapshot: &HardwareSnapshot) -> Option<u64> {
        if snapshot.ram_total_bytes > 0 {
            Some(snapshot.ram_total_bytes.saturating_sub(snapshot.ram_used_bytes))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_system_hardware_safely() {
        let monitor = HardwareMonitor::new();
        let snap = monitor.sample("");
        assert!(snap.ram_total_bytes > 0);
        assert!(snap.cpu_usage_pct >= 0.0);
    }
}
