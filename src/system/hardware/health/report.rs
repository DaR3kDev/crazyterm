//! Lo que se lee del equipo, sin valorar.

use serde::Deserialize;

use crate::system::hardware::gpu::Sensors;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Report {
    pub(super) cpus: Option<Vec<Cpu>>,
    pub(super) board: Option<Board>,
    pub(super) modules: Option<Vec<Module>>,
    /// Ranuras de memoria de la placa.
    pub(super) slots: usize,
    pub(super) networks: Option<Vec<Network>>,
    pub(super) monitors: Option<Vec<Monitor>>,
    pub(super) sounds: Option<Vec<Sound>>,

    pub(super) disks: Option<Vec<Disk>>,
    pub(super) volumes: Option<Vec<Volume>>,
    pub(super) gpus: Option<Vec<Gpu>>,
    pub(super) devices: Option<Vec<Device>>,
    pub(super) battery: Option<Battery>,
    pub(super) events: Option<Vec<Event>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Cpu {
    pub(super) name: String,
    pub(super) maker: String,
    pub(super) cores: Option<u32>,
    pub(super) threads: Option<u32>,
    pub(super) mhz: Option<u32>,
    /// Caché L3 en KB.
    pub(super) cache: Option<u64>,
    pub(super) socket: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Board {
    pub(super) maker: String,
    pub(super) name: String,
    pub(super) bios: String,
    pub(super) date: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Module {
    pub(super) bank: String,
    pub(super) slot: String,
    pub(super) size: Option<u64>,
    pub(super) maker: String,
    pub(super) part: String,
    pub(super) kind: Option<u32>,
    pub(super) mhz: Option<u32>,
    pub(super) millivolts: Option<u32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Network {
    pub(super) name: String,
    pub(super) maker: String,
    /// Bits por segundo. `None` si no está conectada.
    pub(super) speed: Option<u64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Monitor {
    pub(super) name: String,
    pub(super) maker: String,
    pub(super) year: Option<u32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Sound {
    pub(super) name: String,
    pub(super) maker: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Disk {
    pub(super) firmware: String,
    pub(super) bus: String,

    pub(super) number: String,
    pub(super) name: String,
    pub(super) media: u32,
    pub(super) health: u32,
    pub(super) size: u64,
    pub(super) wear: Option<u32>,
    pub(super) hours: Option<u64>,
    #[serde(skip)]
    pub(super) temperature: Option<i16>,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct Volume {
    pub(super) letter: String,
    pub(super) health: u32,
    pub(super) size: u64,
    pub(super) free: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Gpu {
    pub(super) maker: String,
    pub(super) memory: Option<u64>,
    pub(super) width: Option<u32>,
    pub(super) height: Option<u32>,
    pub(super) hertz: Option<u32>,
    pub(super) name: String,
    pub(super) code: u32,
    pub(super) driver: String,
    #[serde(skip)]
    pub(super) sensors: Sensors,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct Device {
    pub(super) name: String,
    pub(super) code: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Battery {
    pub(super) charge: Option<f32>,
    pub(super) full: Option<u64>,
    pub(super) design: Option<u64>,
}

/// Aviso del registro de Windows de los últimos 30 días.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct Event {
    pub(super) provider: String,
    pub(super) id: u32,
    pub(super) level: u32,
    pub(super) data: String,
    pub(super) time: i64,
}
