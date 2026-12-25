//! Lo que se sabe del equipo en un instante.

use std::collections::HashMap;

use super::{hardware::gpu::GpuInfo, programs::priority::Priority};

/// Datos de un proceso en un instante dado.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProcessInfo {
    pub pid: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub user: Option<String>,
    /// Porcentaje sobre el total de la máquina (0-100), igual que el Administrador de tareas.
    pub cpu: f32,
    /// Porcentaje del motor de la gráfica que más usa.
    pub gpu: f32,
    pub priority: Priority,
    pub memory: u64,
    /// Bytes por segundo. En Windows incluye toda la E/S del proceso, no solo la de disco.
    pub read_rate: f64,
    pub write_rate: f64,
    pub start_time: u64,
    pub run_time: u64,
    pub exe: Option<String>,
    pub cmd: String,
}

impl ProcessInfo {
    /// Sin permisos, Windows no da ni la hora de inicio ni el consumo del proceso.
    pub fn is_readable(&self) -> bool {
        self.start_time != 0
    }

    pub fn io_rate(&self) -> f64 {
        self.read_rate + self.write_rate
    }
}

#[derive(Debug, Clone, Default)]
pub struct DiskInfo {
    pub mount: String,
    pub name: String,
    pub file_system: String,
    pub total: u64,
    pub available: u64,
    pub read_rate: f64,
    pub write_rate: f64,
}

#[derive(Debug, Clone, Default)]
pub struct NetworkInfo {
    pub name: String,
    pub down_rate: f64,
    pub up_rate: f64,
    pub total_down: u64,
    pub total_up: u64,
    /// Bits por segundo.
    pub link_speed: Option<u64>,
}

/// Datos del equipo que no cambian mientras el programa está abierto.
#[derive(Debug, Clone, Default)]
pub struct HostInfo {
    pub name: String,
    pub os: String,
    pub kernel: String,
    pub cpu: String,
    pub frequency_mhz: u64,
    pub physical_cores: Option<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub processes: Vec<ProcessInfo>,
    pub cpu: f32,
    pub cores: Vec<f32>,
    pub memory_used: u64,
    pub memory_total: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    pub disks: Vec<DiskInfo>,
    pub networks: Vec<NetworkInfo>,
    pub gpus: Vec<GpuInfo>,
    pub uptime: u64,
}

/// Consumo sumado de los procesos que se llaman igual.
#[derive(Debug, Clone, Default)]
pub struct AppUsage {
    pub name: String,
    pub processes: usize,
    pub cpu: f32,
    pub memory: u64,
}

pub fn usage_by_app(processes: &[ProcessInfo]) -> Vec<AppUsage> {
    let mut apps: HashMap<&str, AppUsage> = HashMap::new();
    for process in processes.iter().filter(|process| process.is_readable()) {
        let app = apps.entry(&process.name).or_default();
        app.processes += 1;
        app.cpu += process.cpu;
        app.memory += process.memory;
    }
    apps.into_iter()
        .map(|(name, usage)| AppUsage {
            name: name.to_owned(),
            ..usage
        })
        .collect()
}
