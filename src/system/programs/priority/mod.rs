//! Prioridad de un proceso: cuánto procesador le da Windows cuando varios lo piden a la vez.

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
pub use imp::{read, set};

#[cfg(windows)]
mod imp {
    use windows::Win32::{
        Foundation::CloseHandle,
        System::Threading::{
            ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetPriorityClass,
            HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, OpenProcess,
            PROCESS_CREATION_FLAGS, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
            REALTIME_PRIORITY_CLASS, SetPriorityClass,
        },
    };

    use super::Priority;

    const CLASSES: [(Priority, PROCESS_CREATION_FLAGS); 6] = [
        (Priority::Idle, IDLE_PRIORITY_CLASS),
        (Priority::Low, BELOW_NORMAL_PRIORITY_CLASS),
        (Priority::Normal, NORMAL_PRIORITY_CLASS),
        (Priority::AboveNormal, ABOVE_NORMAL_PRIORITY_CLASS),
        (Priority::High, HIGH_PRIORITY_CLASS),
        (Priority::Realtime, REALTIME_PRIORITY_CLASS),
    ];

    pub fn read(pid: u32) -> Option<Priority> {
        // SAFETY: el identificador se cierra una sola vez, después de usarlo.
        let class = unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let class = GetPriorityClass(process);
            let _ = CloseHandle(process);
            class
        };
        let mut classes = CLASSES.iter();
        classes
            .find(|(_, other)| other.0 == class)
            .map(|(priority, _)| *priority)
    }

    pub fn set(pid: u32, priority: Priority) -> bool {
        let Some((_, class)) = CLASSES.iter().find(|(other, _)| *other == priority) else {
            return false;
        };
        // SAFETY: el identificador se cierra una sola vez, después de usarlo.
        unsafe {
            let Ok(process) = OpenProcess(PROCESS_SET_INFORMATION, false, pid) else {
                return false;
            };
            let done = SetPriorityClass(process, *class).is_ok();
            let _ = CloseHandle(process);
            done
        }
    }
}
