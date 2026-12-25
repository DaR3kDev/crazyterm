//! Columnas de la tabla y por cuál se ordena.

use std::cmp::Ordering;

use crossterm::event::KeyCode;

use super::tree::Totals;
use crate::{settings::customize::ProcessColumn, system::model::ProcessInfo};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Pid,
    Name,
    User,
    Cpu,
    Memory,
    Gpu,
    Io,
}

impl SortBy {
    pub(super) fn from_key(code: KeyCode) -> Option<Self> {
        Some(match code {
            KeyCode::Char('c') => Self::Cpu,
            KeyCode::Char('m') => Self::Memory,
            KeyCode::Char('g') => Self::Gpu,
            KeyCode::Char('e') => Self::Io,
            KeyCode::Char('n') => Self::Name,
            KeyCode::Char('u') => Self::User,
            KeyCode::Char('p') => Self::Pid,
            _ => return None,
        })
    }

    pub(super) fn key(self) -> char {
        match self {
            Self::Cpu => 'c',
            Self::Memory => 'm',
            Self::Gpu => 'g',
            Self::Io => 'e',
            Self::Name => 'n',
            Self::User => 'u',
            Self::Pid => 'p',
        }
    }

    /// Los números interesan de mayor a menor; los textos y el PID, al revés.
    pub(super) fn descending_by_default(self) -> bool {
        matches!(self, Self::Cpu | Self::Memory | Self::Gpu | Self::Io)
    }

    pub(super) fn compare(
        self,
        a: (&ProcessInfo, &Totals),
        b: (&ProcessInfo, &Totals),
    ) -> Ordering {
        match self {
            Self::Pid => a.0.pid.cmp(&b.0.pid),
            Self::Name => a.0.name.to_lowercase().cmp(&b.0.name.to_lowercase()),
            Self::User => a.0.user.cmp(&b.0.user),
            Self::Cpu => a.1.cpu.total_cmp(&b.1.cpu),
            Self::Memory => a.1.memory.cmp(&b.1.memory),
            Self::Gpu => a.1.gpu.total_cmp(&b.1.gpu),
            Self::Io => a.1.io().total_cmp(&b.1.io()),
        }
    }
}

impl ProcessColumn {
    /// Las que antes se quitan si no caben. El nombre, la CPU y la memoria siempre se quedan.
    const EXPENDABLE: [Self; 8] = [
        Self::Path,
        Self::Uptime,
        Self::Write,
        Self::Read,
        Self::User,
        Self::Gpu,
        Self::Io,
        Self::Pid,
    ];

    pub(super) fn width(self) -> u16 {
        match self {
            Self::Pid => 7,
            Self::Name => 24,
            Self::User => 16,
            Self::Cpu => 6,
            Self::Gpu => 9,
            Self::Memory => 9,
            Self::Io | Self::Read | Self::Write | Self::Uptime => 11,
            Self::Path => 30,
        }
    }

    pub(super) fn sort(self) -> Option<SortBy> {
        Some(match self {
            Self::Pid => SortBy::Pid,
            Self::Name => SortBy::Name,
            Self::User => SortBy::User,
            Self::Cpu => SortBy::Cpu,
            Self::Memory => SortBy::Memory,
            Self::Gpu => SortBy::Gpu,
            Self::Io => SortBy::Io,
            Self::Read | Self::Write | Self::Uptime | Self::Path => return None,
        })
    }

    /// Las elegidas que caben, en su orden.
    pub(super) fn fitting(chosen: &[Self], width: u16) -> Vec<Self> {
        let mut columns = chosen.to_vec();
        for extra in Self::EXPENDABLE {
            // Dos espacios entre columnas y otros dos para la marca de la fila elegida.
            let needed: u16 = columns.iter().map(|column| column.width() + 2).sum();
            if needed <= width {
                break;
            }
            columns.retain(|column| *column != extra);
        }
        columns
    }
}
