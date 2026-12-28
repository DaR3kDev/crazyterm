//! Prioridad de un proceso: cuánto procesador le da Windows cuando varios lo piden a la vez.

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Idle,
    Low,
    #[default]
    Normal,
    AboveNormal,
    High,
    Realtime,
}

impl Priority {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "mínima",
            Self::Low => "baja",
            Self::Normal => "normal",
            Self::AboveNormal => "por encima de lo normal",
            Self::High => "alta",
            Self::Realtime => "tiempo real",
        }
    }
}

#[cfg(not(windows))]
pub fn read(_pid: u32) -> Option<Priority> {
    None
}

/// Devuelve `false` si Windows no lo permite.
#[cfg(not(windows))]
pub fn set(_pid: u32, _priority: Priority) -> bool {
    false
}

#[cfg(windows)]
pub use win32::{read, set};

#[cfg(windows)]
mod win32;
