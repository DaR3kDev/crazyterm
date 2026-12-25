//! Lo que se puede mostrar y ordenar: secciones y columnas.

use super::Item;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Processes,
    Performance,
    Startup,
    Optimize,
    Care,
    Network,
    Storage,
    Story,
    Health,
    Archive,
    Services,
    System,
    Users,
}

impl Item for Section {
    const ALL: &'static [Self] = &[
        Self::Processes,
        Self::Performance,
        Self::Startup,
        Self::Optimize,
        Self::Care,
        Self::Network,
        Self::Storage,
        Self::Story,
        Self::Health,
        Self::Archive,
        Self::Services,
        Self::System,
        Self::Users,
    ];

    fn id(self) -> &'static str {
        match self {
            Self::Processes => "processes",
            Self::Performance => "performance",
            Self::Startup => "startup",
            Self::Optimize => "optimize",
            Self::Care => "maintenance",
            Self::Network => "network",
            Self::Storage => "storage",
            Self::Users => "users",
            Self::Services => "services",
            Self::System => "system",
            Self::Story => "story",
            Self::Archive => "history",
            Self::Health => "hardware",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Processes => "Procesos",
            Self::Performance => "Rendimiento",
            Self::Startup => "Inicio",
            Self::Optimize => "Optimizar",
            Self::Care => "Mantenimiento",
            Self::Network => "Red",
            Self::Storage => "Almacenamiento",
            Self::Users => "Usuarios",
            Self::Services => "Servicios",
            Self::System => "Sistema",
            Self::Story => "Qué pasó",
            Self::Archive => "Historial",
            Self::Health => "Equipo",
        }
    }

    /// Las teclas llegan hasta el 9: se esconde la que menos dice en un equipo personal.
    fn visible_by_default(self) -> bool {
        self != Self::Users
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessColumn {
    Pid,
    Name,
    User,
    Cpu,
    Memory,
    Gpu,
    Io,
    Read,
    Write,
    Uptime,
    Path,
}

impl Item for ProcessColumn {
    const ALL: &'static [Self] = &[
        Self::Pid,
        Self::Name,
        Self::User,
        Self::Cpu,
        Self::Memory,
        Self::Gpu,
        Self::Io,
        Self::Read,
        Self::Write,
        Self::Uptime,
        Self::Path,
    ];

    fn id(self) -> &'static str {
        match self {
            Self::Pid => "pid",
            Self::Name => "name",
            Self::User => "user",
            Self::Cpu => "cpu",
            Self::Memory => "memory",
            Self::Gpu => "gpu",
            Self::Io => "io",
            Self::Read => "read",
            Self::Write => "write",
            Self::Uptime => "uptime",
            Self::Path => "path",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Pid => "PID",
            Self::Name => "Nombre",
            Self::User => "Usuario",
            Self::Cpu => "CPU",
            Self::Memory => "Memoria",
            Self::Gpu => "Gráfica",
            Self::Io => "E/S",
            Self::Read => "Lectura",
            Self::Write => "Escritura",
            Self::Uptime => "Activo",
            Self::Path => "Ruta",
        }
    }

    fn visible_by_default(self) -> bool {
        !matches!(self, Self::Read | Self::Write | Self::Uptime | Self::Path)
    }

    fn required(self) -> bool {
        self == Self::Name
    }
}
