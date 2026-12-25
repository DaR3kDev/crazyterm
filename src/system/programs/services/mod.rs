//! Datos que solo existen en Windows: servicios y programas que arrancan con la sesión.
//! En otros sistemas las listas quedan vacías.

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

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupItem {
    pub name: String,
    pub command: String,
    pub origin: &'static str,
    pub enabled: bool,
    pub approval: Approval,
}

/// Dónde guarda Windows si un programa de inicio está activado.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    /// Los programas de todo el equipo requieren permisos de administrador.
    pub machine: bool,
    pub list: &'static str,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceAction {
    Start,
    Stop,
    Restart,
}

#[cfg(not(windows))]
pub fn services() -> Vec<Service> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn startup_items() -> Vec<StartupItem> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn control_service(_name: &str, _action: ServiceAction) -> Result<(), String> {
    Err("solo disponible en Windows".into())
}

#[cfg(not(windows))]
pub fn set_startup(_approval: &Approval, _enabled: bool) -> Result<(), String> {
    Err("solo disponible en Windows".into())
}

#[cfg(windows)]
pub use win32::{control_service, services, set_startup, startup_items};

#[cfg(windows)]
mod win32;
