use std::collections::HashSet;
use std::path::Path;
use std::process::Command;
use sysinfo::System;

#[derive(Debug, Clone)]
pub struct GpuSnapshot {
    pub name: String,
    pub temp_c: u32,
    pub vram_used_mb: u64,
    pub vram_total_mb: u64,
}

#[derive(Debug, Clone, Default)]
pub struct SystemSnapshot {
    pub cpu_percent: f32,
    pub used_ram_mb: u64,
    pub total_ram_mb: u64,
    pub ntsync_ready: bool,
    pub wine_available: bool,
    pub gpu: Option<GpuSnapshot>,
    pub running_procs: HashSet<String>,
}

pub struct TelemetryMonitor {
    sys: System,
    tick_counter: u32,
    cached_gpu: Option<GpuSnapshot>,
}

impl Default for TelemetryMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryMonitor {
    pub fn new() -> Self {
        let sys = System::new_all();
        let cached_gpu = sample_nvidia_gpu();
        Self {
            sys,
            tick_counter: 0,
            cached_gpu,
        }
    }

    pub fn sample(&mut self) -> SystemSnapshot {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

        // Query nvidia-smi every 5th tick (~10s), skipping when dGPU is runtime-suspended to save battery!
        self.tick_counter = self.tick_counter.wrapping_add(1);
        if self.tick_counter % 5 == 0 {
            if !is_nvidia_gpu_suspended() {
                self.cached_gpu = sample_nvidia_gpu();
            }
        }

        let used_ram_mb = self.sys.used_memory() / (1024 * 1024);
        let total_ram_mb = self.sys.total_memory() / (1024 * 1024);
        let cpu_percent = self.sys.global_cpu_usage();
        let ntsync_ready = Path::new("/dev/ntsync").exists();
        let wine_available = which_exists("wine") || which_exists("wine64");

        let running_procs: HashSet<String> = self
            .sys
            .processes()
            .values()
            .map(|p| p.name().to_string_lossy().to_lowercase())
            .collect();

        SystemSnapshot {
            cpu_percent,
            used_ram_mb,
            total_ram_mb,
            ntsync_ready,
            wine_available,
            gpu: self.cached_gpu.clone(),
            running_procs,
        }
    }
}

fn is_nvidia_gpu_suspended() -> bool {
    let Ok(entries) = std::fs::read_dir("/sys/bus/pci/devices") else {
        return false;
    };
    for ent in entries.flatten() {
        let p = ent.path();
        if let Ok(vendor) = std::fs::read_to_string(p.join("vendor")) {
            // PCI class 0x03 is a display controller. The card's audio and USB functions share the
            // vendor ID and sleep on their own, which made a working GPU look suspended.
            let is_gpu = std::fs::read_to_string(p.join("class"))
                .map(|c| c.trim().starts_with("0x03"))
                .unwrap_or(false);
            if is_gpu && vendor.trim().eq_ignore_ascii_case("0x10de") {
                if let Ok(status) = std::fs::read_to_string(p.join("power/runtime_status")) {
                    if status.trim() == "suspended" {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn sample_nvidia_gpu() -> Option<GpuSnapshot> {
    let out = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,temperature.gpu,memory.used,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .trim()
        .to_string();
    let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
    if parts.len() < 4 {
        return None;
    }
    let short_name = parts[0]
        .replace("NVIDIA GeForce ", "")
        .replace("NVIDIA ", "");
    Some(GpuSnapshot {
        name: short_name,
        temp_c: parts[1].parse().unwrap_or(0),
        vram_used_mb: parts[2].parse().unwrap_or(0),
        vram_total_mb: parts[3].parse().unwrap_or(0),
    })
}

fn which_exists(bin: &str) -> bool {
    if let Ok(path_var) = std::env::var("PATH") {
        let sep = if cfg!(windows) { ';' } else { ':' };
        for dir in path_var.split(sep) {
            let candidate = Path::new(dir).join(bin);
            if candidate.exists() {
                return true;
            }
        }
    }
    false
}

/// Who made the graphics chip that draws the screen, for computers without a running NVIDIA card
pub fn graphics_maker() -> &'static str {
    use std::sync::OnceLock;
    static NAME: OnceLock<&str> = OnceLock::new();
    NAME.get_or_init(|| {
        let ids: Vec<String> = std::fs::read_dir("/sys/class/drm")
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| std::fs::read_to_string(e.path().join("device/vendor")).ok())
            .collect();
        graphics_maker_of(&ids)
    })
}

fn graphics_maker_of(vendor_ids: &[String]) -> &'static str {
    let has = |id: &str| vendor_ids.iter().any(|v| v.trim() == id);
    match () {
        _ if has("0x1002") => "AMD graphics",
        _ if has("0x8086") => "Intel graphics",
        _ if has("0x10de") => "NVIDIA graphics (no readings)",
        _ => "Basic graphics",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphics_are_named_only_when_they_exist() {
        assert_eq!(graphics_maker_of(&["0x1002\n".into(), "0x10de\n".into()]), "AMD graphics");
        assert_eq!(graphics_maker_of(&["0x8086\n".into()]), "Intel graphics");
        assert_eq!(graphics_maker_of(&["0x1234\n".into()]), "Basic graphics");
        assert_eq!(graphics_maker_of(&[]), "Basic graphics");
    }
}
