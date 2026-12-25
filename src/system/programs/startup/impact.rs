//! Cuánto pesa cada programa de inicio en el arranque.

use std::path::Path;

use crate::system::{model::ProcessInfo, programs::startup::StartupItem};

/// Lo que se abre más tarde ya no es parte del arranque: lo abrió el usuario.
const STARTUP_SECONDS: u64 = 300;

/// Lo que Windows midió de un programa en el último arranque.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Impact {
    pub exe: String,
    pub cpu_ms: u64,
    pub disk_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Low,
    Medium,
    High,
}

impl Impact {
    /// Con los mismos límites que el Administrador de tareas.
    pub fn level(&self) -> Level {
        const MB: u64 = 1024 * 1024;
        if self.cpu_ms > 1000 || self.disk_bytes > 3 * MB {
            Level::High
        } else if self.cpu_ms >= 300 || self.disk_bytes >= 300 * 1024 {
            Level::Medium
        } else {
            Level::Low
        }
    }
}

/// Los ejecutables que nombra una orden, en minúsculas: el primero con su ruta.
fn programs(command: &str) -> Vec<String> {
    let command = command.to_lowercase();
    let mut found = Vec::new();
    let mut rest = command.as_str();
    while let Some(end) = rest.find(".exe") {
        let text = &rest[..end + 4];
        // Tras el primero vienen argumentos, donde un espacio sí separa.
        let start = if let Some(quote) = text.rfind('"') {
            quote + 1
        } else if found.is_empty() {
            0
        } else {
            text.rfind([' ', '=']).map_or(0, |index| index + 1)
        };
        found.push(text[start..].trim().to_owned());
        rest = rest[end + 4..].trim_start_matches('"');
    }
    found
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Si ese ejecutable es el del programa de inicio.
fn runs(item: &StartupItem, exe: &str) -> bool {
    let exe = exe.to_lowercase();
    let name = file_name(&exe);
    let programs = programs(&item.command);
    if programs.is_empty() {
        // Un acceso directo no dice qué abre, pero suele llamarse igual.
        let stem = Path::new(name).file_stem().unwrap_or_default();
        return stem.to_string_lossy() == item.name.to_lowercase();
    }
    programs.iter().enumerate().any(|(index, program)| {
        // Las variables como %ProgramFiles% no se resuelven, así que basta con el nombre.
        if index == 0 && program.contains('\\') && !program.contains('%') {
            *program == exe
        } else {
            file_name(program) == name
        }
    })
}

/// Segundos que tardó en abrirse desde que se inició la sesión, si sigue abierto.
pub fn delay(item: &StartupItem, processes: &[ProcessInfo]) -> Option<u64> {
    let me = std::process::id();
    let user = processes.iter().find(|p| p.pid == me)?.user.as_ref()?;
    let mine = || {
        let readable = processes.iter().filter(|process| process.is_readable());
        readable.filter(|process| process.user.as_ref() == Some(user))
    };
    // Son lo primero que abre Windows en cada sesión.
    let session = mine().filter(|process| {
        let name = process.name.to_lowercase();
        name == "sihost.exe" || name == "explorer.exe"
    });
    let login = session.map(|process| process.start_time).min()?;
    let opened = mine().filter(|process| {
        let exe = process.exe.as_deref().unwrap_or(&process.name);
        runs(item, exe)
    });
    let first = opened.map(|process| process.start_time).min()?;
    first
        .checked_sub(login)
        .filter(|seconds| *seconds <= STARTUP_SECONDS)
}

pub fn impact<'a>(item: &StartupItem, impacts: &'a [Impact]) -> Option<&'a Impact> {
    impacts.iter().find(|impact| runs(item, &impact.exe))
}

/// Lee lo que Windows guarda de cada arranque. Requiere administrador: si no, está vacío.
pub fn impacts() -> Vec<Impact> {
    let Some(root) = std::env::var_os("SystemRoot") else {
        return Vec::new();
    };
    let folder = Path::new(&root).join(r"System32\WDI\LogFiles\StartupInfo");
    let newest = folder.read_dir().ok().and_then(|entries| {
        entries
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|kind| kind == "xml"))
            .max_by_key(|entry| entry.metadata().and_then(|data| data.modified()).ok())
    });
    let bytes = newest.and_then(|entry| std::fs::read(entry.path()).ok());
    bytes.map_or_else(Vec::new, |bytes| parse(&decode(&bytes)))
}

fn decode(bytes: &[u8]) -> String {
    match bytes {
        [0xff, 0xfe, text @ ..] => {
            let (units, _) = text.as_chunks::<2>();
            let units: Vec<_> = units.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
            String::from_utf16_lossy(&units)
        }
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// El formato no está documentado: lo que no se entienda se deja fuera.
fn parse(xml: &str) -> Vec<Impact> {
    let mut impacts: Vec<Impact> = Vec::new();
    for process in xml.split("<Process ").skip(1) {
        let name = process
            .split_once("Name=\"")
            .and_then(|(_, rest)| rest.split_once('"'));
        let number = |tag: &str| -> Option<u64> {
            let (_, rest) = process.split_once(&format!("<{tag}"))?;
            let (_, rest) = rest.split_once('>')?;
            rest.split_once('<')?.0.trim().parse().ok()
        };
        let (Some((exe, _)), Some(cpu)) = (name, number("CpuUsage")) else {
            continue;
        };
        let (exe, disk) = (exe.to_lowercase(), number("DiskUsage").unwrap_or(0));
        match impacts.iter_mut().find(|impact| impact.exe == exe) {
            Some(impact) => {
                impact.cpu_ms += cpu / 1000;
                impact.disk_bytes += disk;
            }
            None => impacts.push(Impact {
                exe,
                cpu_ms: cpu / 1000,
                disk_bytes: disk,
            }),
        }
    }
    impacts
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::system::programs::startup::Approval;

    fn item(name: &str, command: &str) -> StartupItem {
        StartupItem {
            name: name.into(),
            command: command.into(),
            origin: "Usuario",
            enabled: true,
            approval: Approval {
                machine: false,
                list: "Run",
                value: name.into(),
            },
        }
    }

    #[test]
    fn finds_the_program_behind_each_command() {
        let steam = r"C:\Program Files\Steam\steam.exe";
        for (name, command, exe, expected) in [
            (
                "Steam",
                r#""C:\Program Files\Steam\steam.exe" -silent"#,
                steam,
                true,
            ),
            (
                "Steam",
                r"C:\Program Files\Steam\Steam.exe -silent",
                steam,
                true,
            ),
            ("Steam", r"D:\Otro\steam.exe", steam, false),
            (
                "Aviso",
                r"%windir%\system32\Aviso.exe",
                r"C:\Windows\System32\aviso.exe",
                true,
            ),
            (
                "Discord",
                r#""C:\D\Update.exe" --processStart Discord.exe"#,
                r"C:\D\app-1\Discord.exe",
                true,
            ),
            ("Steam", r"C:\Startup\Steam.lnk", steam, true),
        ] {
            assert_eq!(runs(&item(name, command), exe), expected, "{command}");
        }
    }

    #[test]
    fn delay_counts_from_the_login() {
        let process = |pid, name: &str, start_time| ProcessInfo {
            pid,
            name: name.into(),
            user: Some("ana".into()),
            start_time,
            ..Default::default()
        };
        let mut processes = vec![
            process(std::process::id(), "crazyterm.exe", 5000),
            process(2, "explorer.exe", 1000),
            process(3, "steam.exe", 1012),
        ];
        let steam = item("Steam", "steam.exe");
        assert_eq!(delay(&steam, &processes), Some(12));
        // Abierto por el usuario mucho después.
        processes[2].start_time = 4000;
        assert_eq!(delay(&steam, &processes), None);
    }

    #[test]
    fn reads_what_windows_measured() {
        let xml = r#"<StartupData><Process Name="C:\A\a.exe" PID="4"><DiskUsage Units="bytes">
            500000</DiskUsage><CpuUsage Units="us">200000</CpuUsage></Process>
            <Process Name="C:\A\A.exe"><CpuUsage Units="us">900000</CpuUsage></Process>
            <Process Name="C:\roto.exe"></Process></StartupData>"#;
        let mut utf16 = vec![0xff, 0xfe];
        utf16.extend(xml.encode_utf16().flat_map(u16::to_le_bytes));
        let impacts = parse(&decode(&utf16));
        assert_eq!(impacts.len(), 1);
        assert_eq!((impacts[0].cpu_ms, impacts[0].disk_bytes), (1100, 500_000));
        assert_eq!(impacts[0].level(), Level::High);
    }
}
