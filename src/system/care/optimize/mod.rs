//! Qué puede estar frenando el equipo y qué se puede hacer. Nada se cambia sin confirmación, y lo
//! que solo se arregla fuera de Windows se explica.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use crate::system::{
    format::{format_bytes, percent},
    hardware::health::{Group, State},
    model::{Snapshot, usage_by_app},
    programs::startup::StartupItem,
};

/// Un temporal más reciente podría seguir en uso.
const OLD: Duration = Duration::from_secs(7 * 24 * 3600);
const WORTH_CLEANING: u64 = 500 * 1024 * 1024;
const MANY_STARTUP: usize = 8;

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    Saver,
    Balanced,
    High,
    /// Otro plan, creado por el usuario o por el fabricante.
    Other,
}

impl Plan {
    pub fn label(self) -> &'static str {
        match self {
            Self::Saver => "Economizador",
            Self::Balanced => "Equilibrado",
            Self::High => "Alto rendimiento",
            Self::Other => "uno personalizado",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Leftovers {
    pub files: usize,
    pub bytes: u64,
}

/// Ajustes de Windows que influyen en el rendimiento. `None` si no se pudo leer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    pub plan: Option<Plan>,
    /// Si existe el plan de alto rendimiento: muchos portátiles no lo ofrecen.
    pub high_available: bool,
    /// Hercios actuales de la pantalla principal y los máximos con esa resolución.
    pub refresh: Option<(u32, u32)>,
    pub game_mode: Option<bool>,
    pub leftovers: Option<Leftovers>,
}

/// Lo que se puede hacer desde aquí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fix {
    SetPlan(Plan),
    CleanTemporary,
    EnableGameMode,
    /// Abre una página de la Configuración de Windows.
    OpenSettings(&'static str),
    ShowStartup,
    ShowMemory,
    ShowCpu,
}

impl Fix {
    pub fn label(self) -> String {
        match self {
            Self::SetPlan(plan) => format!("cambiar al plan {}", plan.label()),
            Self::CleanTemporary => "borrar los temporales antiguos".into(),
            Self::EnableGameMode => "activar el modo de juego".into(),
            Self::OpenSettings(_) => "abrir la Configuración de Windows".into(),
            Self::ShowStartup => "elegir qué arranca con Windows".into(),
            Self::ShowMemory => "ver los procesos por memoria".into(),
            Self::ShowCpu => "ver los procesos por CPU".into(),
        }
    }

    /// Lo que conviene saber antes de aceptar. `None` si no cambia nada y no hay que preguntar.
    pub fn warning(self) -> Option<&'static str> {
        match self {
            Self::SetPlan(Plan::High) => {
                Some("Gastará más y se calentará más. Puedes volver a Equilibrado desde aquí.")
            }
            Self::SetPlan(_) => Some("Puedes cambiarlo otra vez cuando quieras."),
            Self::CleanTemporary => Some(
                "Se borran para siempre los de hace más de 7 días. Los que estén en uso se quedan.",
            ),
            Self::EnableGameMode => Some("Se desactiva en Configuración, Juegos, Modo de juego."),
            Self::OpenSettings(_) | Self::ShowStartup | Self::ShowMemory | Self::ShowCpu => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub name: &'static str,
    pub state: State,
    pub summary: String,
    pub advice: String,
    pub fix: Option<Fix>,
}

fn check(name: &'static str, state: State, summary: impl Into<String>, advice: &str) -> Check {
    Check {
        name,
        state,
        summary: summary.into(),
        advice: advice.into(),
        fix: None,
    }
}

fn unknown(name: &'static str) -> Check {
    let advice = "No significa que haya un problema: simplemente no se puede saber.";
    check(name, State::Unknown, "Windows no entregó este dato", advice)
}

pub fn review(
    snapshot: &Snapshot,
    startup: &[StartupItem],
    hardware: &[Group],
    settings: &Settings,
) -> Vec<Check> {
    let mut checks = vec![
        memory(snapshot),
        processor(snapshot),
        startup_items(startup),
        plan(settings),
        temporary(settings),
        screen(settings),
        game_mode(settings),
        uptime(snapshot),
    ];
    checks.extend(disk_space(snapshot));
    checks.extend(memory_speed(hardware));
    // Lo que más ayuda, primero. El orden anterior se conserva entre los del mismo estado.
    checks.sort_by_key(|check| check.state);
    checks
}

fn memory(snapshot: &Snapshot) -> Check {
    let used = percent(snapshot.memory_used, snapshot.memory_total);
    let mut apps = usage_by_app(&snapshot.processes);
    apps.sort_by_key(|app| std::cmp::Reverse(app.memory));
    let top: Vec<_> = apps
        .iter()
        .take(3)
        .map(|app| format!("{} ({})", app.name, format_bytes(app.memory as f64)))
        .collect();
    let state = match used {
        90.0.. => State::Watch,
        80.0.. => State::Tip,
        _ => State::Good,
    };
    Check {
        advice: format!(
            "Lo que más ocupa ahora: {}. Al llenarse, Windows usa el disco y todo va más lento. \
             Cierra lo que no uses.",
            top.join(", ")
        ),
        fix: Some(Fix::ShowMemory),
        ..check("Memoria", state, format!("{used:.0}% ocupada"), "")
    }
}

fn processor(snapshot: &Snapshot) -> Check {
    let apps = usage_by_app(&snapshot.processes);
    let top = apps.iter().max_by(|a, b| a.cpu.total_cmp(&b.cpu));
    let state = match snapshot.cpu {
        90.0.. => State::Watch,
        70.0.. => State::Tip,
        _ => State::Good,
    };
    let top = top.map_or_else(String::new, |app| {
        format!("Lo que más usa ahora: {} ({:.0}%). ", app.name, app.cpu)
    });
    Check {
        advice: format!(
            "{top}Es normal que suba mientras trabajas; si no baja en reposo, algo la acapara."
        ),
        fix: Some(Fix::ShowCpu),
        ..check(
            "Procesador",
            state,
            format!("{:.0}% en uso", snapshot.cpu),
            "",
        )
    }
}

fn startup_items(items: &[StartupItem]) -> Check {
    let enabled = items.iter().filter(|item| item.enabled).count();
    let state = if enabled > MANY_STARTUP {
        State::Tip
    } else {
        State::Good
    };
    let summary = match enabled {
        1 => "1 programa arranca con Windows".into(),
        count => format!("{count} programas arrancan con Windows"),
    };
    let advice = "Cada uno alarga el encendido y se queda ocupando memoria. Desactiva los que no \
                  necesites siempre: podrás seguir abriéndolos a mano.";
    Check {
        fix: Some(Fix::ShowStartup),
        ..check("Inicio", state, summary, advice)
    }
}

fn plan(settings: &Settings) -> Check {
    let name = "Plan de energía";
    let Some(plan) = settings.plan else {
        return unknown(name);
    };
    let (state, advice, fix) = match plan {
        Plan::Saver => (
            State::Watch,
            "Este plan frena el procesador para gastar menos.",
            Some(Plan::Balanced),
        ),
        Plan::Balanced => (
            State::Good,
            "Es el recomendado: sube la velocidad cuando hace falta. Alto rendimiento apenas gana \
             algo en tareas exigentes, a cambio de más consumo y calor.",
            settings.high_available.then_some(Plan::High),
        ),
        Plan::High | Plan::Other => (
            State::Good,
            "Si notas calor o ruido de más, Equilibrado rinde casi igual.",
            Some(Plan::Balanced),
        ),
    };
    Check {
        fix: fix.map(Fix::SetPlan),
        ..check(name, state, format!("Usa {}", plan.label()), advice)
    }
}

fn temporary(settings: &Settings) -> Check {
    let name = "Archivos temporales";
    let Some(old) = settings.leftovers else {
        return unknown(name);
    };
    let worth = old.bytes >= WORTH_CLEANING;
    let size = format_bytes(old.bytes as f64);
    let advice = "Son restos que las apps dejaron hace más de 7 días en tu carpeta temporal. \
                  Borrarlos recupera espacio, pero no acelera el equipo salvo que el disco esté \
                  casi lleno.";
    Check {
        fix: (old.files > 0).then_some(Fix::CleanTemporary),
        ..check(
            name,
            if worth { State::Tip } else { State::Good },
            format!("{size} antiguos en {} archivos", old.files),
            advice,
        )
    }
}

fn screen(settings: &Settings) -> Check {
    let name = "Pantalla";
    let Some((current, best)) = settings.refresh else {
        return unknown(name);
    };
    // Windows redondea: 59 y 60 son el mismo modo.
    if current + 5 >= best {
        let advice = "Es la máxima que admite con la resolución actual.";
        return check(
            name,
            State::Good,
            format!("Funciona a {current} Hz"),
            advice,
        );
    }
    let advice = "Con más hercios el movimiento se ve más fluido. Se cambia en la configuración \
                  avanzada de pantalla.";
    Check {
        fix: Some(Fix::OpenSettings("ms-settings:display-advanced")),
        ..check(
            name,
            State::Tip,
            format!("Va a {current} Hz y admite {best}"),
            advice,
        )
    }
}

fn game_mode(settings: &Settings) -> Check {
    let name = "Modo de juego";
    let advice = "Windows da prioridad al juego y pospone las actualizaciones mientras juegas.";
    match settings.game_mode {
        None => unknown(name),
        Some(true) => check(name, State::Good, "Activado", advice),
        Some(false) => Check {
            fix: Some(Fix::EnableGameMode),
            ..check(name, State::Tip, "Desactivado", advice)
        },
    }
}

fn uptime(snapshot: &Snapshot) -> Check {
    let days = snapshot.uptime / 86_400;
    let (state, summary) = match days {
        0 => (State::Good, "Encendido desde hace menos de un día".into()),
        1 => (State::Good, "Encendido desde hace 1 día".into()),
        2..=9 => (State::Good, format!("Encendido desde hace {days} días")),
        _ => (State::Tip, format!("Sin reiniciar desde hace {days} días")),
    };
    let advice = "Reiniciar libera memoria y aplica actualizaciones. Usa Reiniciar: Apagar guarda \
                  parte del sistema para encender más rápido.";
    check("Reinicio", state, summary, advice)
}

fn disk_space(snapshot: &Snapshot) -> Option<Check> {
    let disk = snapshot.disks.iter().find(|disk| disk.mount == "C:\\")?;
    let free = percent(disk.available, disk.total);
    let state = match free {
        ..10.0 => State::Watch,
        10.0..15.0 => State::Tip,
        _ => State::Good,
    };
    let advice = "Con poco espacio fallan las actualizaciones, y los SSD escriben más despacio.";
    Some(Check {
        fix: (state != State::Good).then_some(Fix::OpenSettings("ms-settings:storagesense")),
        ..check("Espacio en C:", state, format!("{free:.0}% libre"), advice)
    })
}

/// Solo aparece si la RAM va más lenta de lo que indica su modelo.
fn memory_speed(hardware: &[Group]) -> Option<Check> {
    let components = || hardware.iter().flat_map(|group| &group.components);
    let slow = components().find(|c| c.state == State::Tip && c.name.starts_with("Módulo"))?;
    let unstable = components().any(|c| c.name == "Estabilidad" && c.state.is_problem());
    let first = if unstable {
        "Antes averigua por qué el equipo se apaga solo: cambiar esto podría empeorarlo. "
    } else {
        ""
    };
    let advice = format!(
        "{first}1) Reinicia y pulsa Supr o F2 para entrar en la BIOS. 2) Busca XMP, A-XMP, DOCP o \
         EXPO y activa el perfil. 3) Guarda con F10. Si el equipo no arranca o falla, vuelve a \
         desactivarlo."
    );
    let summary = slow.summary.clone();
    Some(check("Velocidad de la RAM", State::Tip, summary, &advice))
}

pub fn read() -> Settings {
    Settings {
        leftovers: temporary_dir()
            .zip(cutoff())
            .map(|(dir, cutoff)| sweep(&dir, cutoff, false)),
        ..imp::read()
    }
}

pub fn apply(fix: Fix) -> Result<String, String> {
    match fix {
        Fix::SetPlan(plan) => {
            imp::set_plan(plan).map(|()| format!("Ahora usa el plan {}", plan.label()))
        }
        Fix::CleanTemporary => {
            let dir = temporary_dir().ok_or("no se reconoce la carpeta temporal")?;
            let cutoff = cutoff().ok_or("no se sabe cuándo se encendió el equipo")?;
            let freed = sweep(&dir, cutoff, true);
            Ok(format!(
                "Liberados {} al borrar {} archivos",
                format_bytes(freed.bytes as f64),
                freed.files
            ))
        }
        Fix::EnableGameMode => imp::enable_game_mode().map(|()| "Modo de juego activado".into()),
        Fix::OpenSettings(page) => {
            imp::open_settings(page).map(|()| "Configuración de Windows abierta".into())
        }
        Fix::ShowStartup | Fix::ShowMemory | Fix::ShowCpu => Ok(String::new()),
    }
}

/// Carpeta temporal del usuario, solo si de verdad lo parece: la variable TEMP podría apuntar a
/// cualquier sitio, y ahí se borran archivos.
fn temporary_dir() -> Option<PathBuf> {
    let dir = std::env::temp_dir();
    is_temporary(&dir).then_some(dir)
}

fn is_temporary(dir: &Path) -> bool {
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    let expected = name.eq_ignore_ascii_case("temp") || name.eq_ignore_ascii_case("tmp");
    // Unidad, raíz, carpeta y "Temp" como mínimo: nunca una raíz ni C:\Temp.
    expected && dir.is_absolute() && dir.components().count() >= 4
}

/// `None` si no se sabe cuándo se encendió: entonces no se borra nada.
fn cutoff() -> Option<SystemTime> {
    let uptime = sysinfo::System::uptime().ok()?;
    let boot = SystemTime::now() - Duration::from_secs(uptime);
    // Lo anterior al encendido no lo creó ningún programa que siga abierto.
    Some(boot.min(SystemTime::now() - OLD))
}

/// Suma los archivos anteriores a `cutoff` y, si se pide, los borra. No sigue enlaces.
fn sweep(dir: &Path, cutoff: SystemTime, delete: bool) -> Leftovers {
    let mut total = Leftovers::default();
    let mut pending = vec![dir.to_owned()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file()
                && let Ok(data) = entry.metadata()
                && is_older(&data, cutoff).unwrap_or(false)
                // Un archivo abierto no se deja borrar, y se queda donde está.
                && (!delete || fs::remove_file(entry.path()).is_ok())
            {
                total.files += 1;
                total.bytes += data.len();
            }
        }
    }
    total
}

/// Al descomprimir se conserva la fecha original: también cuenta cuándo llegó a esta carpeta.
fn is_older(data: &fs::Metadata, cutoff: SystemTime) -> io::Result<bool> {
    let modified = data.modified()?;
    Ok(modified.max(data.created().unwrap_or(modified)) < cutoff)
}

#[cfg(not(windows))]
mod imp {
    use super::{Plan, Settings};

    const ONLY_WINDOWS: &str = "solo disponible en Windows";

    pub fn read() -> Settings {
        Settings::default()
    }

    pub fn set_plan(_plan: Plan) -> Result<(), String> {
        Err(ONLY_WINDOWS.into())
    }

    pub fn enable_game_mode() -> Result<(), String> {
        Err(ONLY_WINDOWS.into())
    }

    pub fn open_settings(_page: &str) -> Result<(), String> {
        Err(ONLY_WINDOWS.into())
    }
}

#[cfg(windows)]
mod win32;
#[cfg(windows)]
use win32 as imp;

#[cfg(test)]
mod tests;
