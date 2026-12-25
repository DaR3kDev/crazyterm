//! Programas que arrancan con la sesión, y cuánto la frenan. Fuera de Windows no hay ninguno.

mod impact;
#[cfg(windows)]
mod win32;

pub use impact::{Impact, Level, delay, impact, impacts};
#[cfg(windows)]
pub use win32::{items, set_enabled};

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

#[cfg(not(windows))]
pub fn items() -> Vec<StartupItem> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn set_enabled(_approval: &Approval, _enabled: bool) -> Result<(), String> {
    Err("solo disponible en Windows".into())
}
