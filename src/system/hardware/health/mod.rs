//! Salud de los componentes: lee lo que ofrece Windows y lo traduce a un estado con su explicación.
//! Lo que no se puede leer se dice, y nunca se da por bueno.

use std::{sync::mpsc::Sender, thread, time::Duration};

use crate::system::{
    hardware::gpu::{self, Sensors},
    monitor::Message,
};

mod assess;
mod report;

use assess::assess;
pub use assess::{LOW_SPACE_SUMMARY, VERY_HOT};
use report::Report;

/// Leerlo todo cuesta unos segundos, y casi nunca cambia.
const TEMPERATURES_PER_REPORT: u32 = 30;
const TEMPERATURE_INTERVAL: Duration = Duration::from_secs(10);

/// De peor a mejor, para poner primero lo que necesita atención.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Bad,
    Watch,
    /// Funciona, pero podría rendir más.
    Tip,
    Good,
    Unknown,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::Bad => "Mal",
            Self::Watch => "Atención",
            Self::Tip => "Mejorable",
            Self::Good => "Bien",
            Self::Unknown => "No disponible",
        }
    }

    /// Se distingue sin depender del color.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Bad => "✗",
            Self::Watch => "!",
            Self::Tip => "↑",
            Self::Good => "✓",
            Self::Unknown => "?",
        }
    }

    pub fn is_problem(self) -> bool {
        self <= Self::Watch
    }
}

/// Cuánto le queda a una pieza que se gasta.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Life {
    /// Porcentaje que queda.
    Left(f32),
    NeedsAdmin,
    /// Ningún sensor lo mide.
    NotMeasured,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Component {
    /// `None` en lo que no se desgasta, como una unidad o la red.
    pub life: Option<Life>,
    /// Cuándo conviene cambiarla, o vacío.
    pub replace: &'static str,
    pub name: String,
    pub state: State,
    pub summary: String,
    pub facts: Vec<(&'static str, String)>,
    pub advice: String,
}

/// Piezas de un mismo tipo.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: &'static str,
    pub components: Vec<Component>,
}

/// Lee la salud en un hilo aparte mientras haya alguien escuchando.
pub fn watch(messages: Sender<Message>) {
    loop {
        let mut report = match imp::read() {
            Ok(report) => report,
            Err(error) => {
                if messages.send(Message::Health(Err(error))).is_err() {
                    return;
                }
                thread::sleep(TEMPERATURE_INTERVAL * TEMPERATURES_PER_REPORT);
                continue;
            }
        };
        for _ in 0..TEMPERATURES_PER_REPORT {
            for disk in report.disks.iter_mut().flatten() {
                disk.temperature = disk.number.parse().ok().and_then(imp::disk_temperature);
            }
            let sensors = gpu::sensors();
            for gpu in report.gpus.iter_mut().flatten() {
                let mut same = sensors.iter().filter(|(name, _)| *name == gpu.name);
                // Con dos tarjetas iguales no se sabría cuál es cada una.
                gpu.sensors = match (same.next(), same.next()) {
                    (Some((_, sensors)), None) => *sensors,
                    _ => Sensors::default(),
                };
            }
            if messages.send(Message::Health(Ok(assess(&report)))).is_err() {
                return;
            }
            thread::sleep(TEMPERATURE_INTERVAL);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Report;

    pub fn read() -> Result<Report, String> {
        Err("La salud de los componentes solo se puede leer en Windows".into())
    }

    pub fn disk_temperature(_number: u32) -> Option<i16> {
        None
    }
}

#[cfg(windows)]
pub use win32::run_windows_program;

#[cfg(windows)]
mod win32;
#[cfg(windows)]
use win32 as imp;

#[cfg(test)]
pub mod tests;
