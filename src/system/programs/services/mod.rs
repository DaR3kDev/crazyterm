//! Servicios de Windows. En otros sistemas la lista queda vacía.

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceState {
    Running,
    Stopped,
    Paused,
    /// Arrancando, deteniéndose, etc.
    Changing,
}

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub name: String,
    pub description: String,
    pub state: ServiceState,
    pub pid: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceAction {
    Start,
    Stop,
    Restart,
}

#[cfg(not(windows))]
pub fn list() -> Vec<Service> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn control(_name: &str, _action: ServiceAction) -> Result<(), String> {
    Err("solo disponible en Windows".into())
}

#[cfg(windows)]
pub use win32::{control, list};

#[cfg(windows)]
mod win32;
