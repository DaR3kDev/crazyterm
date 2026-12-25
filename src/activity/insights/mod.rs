//! Reglas que convierten las muestras en frases: qué pasó, cuándo y quién lo causó.

use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    fs, mem,
    path::PathBuf,
};

use chrono::{DateTime, Local, TimeDelta};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::system::{
    format::{format_bytes, percent},
    model::{AppUsage, Snapshot, usage_by_app},
};

const MAX_EVENTS: usize = 300;
const MB: u64 = 1024 * 1024;

/// Muestras de contexto antes de poder decir que algo es un pico.
const MIN_BASELINE: usize = 12;
/// Subir esto sobre lo habitual ya es un pico, si además pasa de `NOTICEABLE_CPU`.
const CPU_JUMP: f32 = 25.0;
const NOTICEABLE_CPU: f32 = 35.0;
/// Desde aquí siempre es un pico, sea cual sea lo habitual.
const HIGH_CPU: f32 = 80.0;

const MEMORY_FULL: f32 = 90.0;
const MEMORY_RELIEVED: f32 = 87.0;

/// Minutos seguidos subiendo para avisar de una posible fuga.
const GROWTH_MINUTES: usize = 5;
const GROWTH_BYTES: u64 = 100 * MB;

const RESTARTS: usize = 5;
const RESTART_WINDOW: TimeDelta = TimeDelta::minutes(2);

/// Cerrar una app que ocupaba menos que esto no es noticia.
const BIG_APP: u64 = 300 * MB;

/// Tiempo observando antes de avisar de programas nuevos.
pub const LEARNING_SECONDS: i64 = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Cpu,
    MemoryFull,
    MemoryGrowth,
    Restarts,
    NewProgram,
    Closed,
}

impl Kind {
    /// Si conviene llamar la atención del usuario.
    pub fn is_warning(self) -> bool {
        matches!(self, Self::MemoryFull | Self::MemoryGrowth | Self::Restarts)
    }

    pub fn about_memory(self) -> bool {
        matches!(self, Self::MemoryFull | Self::MemoryGrowth | Self::Closed)
    }
}

#[derive(Debug, Clone)]
pub struct Event {
    pub id: u64,
    pub kind: Kind,
    pub start: DateTime<Local>,
    /// `None` mientras sigue ocurriendo.
    pub end: Option<DateTime<Local>>,
    /// El momento que mejor lo muestra.
    pub peak: DateTime<Local>,
    pub text: String,
    /// Explicación más larga.
    pub detail: String,
}

struct CpuPeak {
    event: u64,
    /// Al bajar de aquí se da por terminado.
    release: f32,
    peak: f32,
    samples: f32,
    total: f32,
    by_app: HashMap<String, f32>,
}

#[derive(Default)]
struct App {
    memory: u64,
    since: Option<DateTime<Local>>,
    /// Mínimo de memoria en cada minuto: ignora los vaivenes normales.
    minutes: VecDeque<(i64, u64)>,
    growth: Option<u64>,
    instances: HashSet<(u32, u64)>,
    starts: VecDeque<DateTime<Local>>,
    restarts: Option<u64>,
}

#[derive(Default)]
pub struct Insights {
    events: VecDeque<Event>,
    next_id: u64,
    last: Option<DateTime<Local>>,
    recent: VecDeque<(DateTime<Local>, f32)>,
    baseline: VecDeque<f32>,
    cpu: Option<CpuPeak>,
    memory: Option<(u64, f32)>,
    apps: HashMap<String, App>,
    programs: Programs,
}

impl Insights {
    /// `path` guarda qué programas se han visto ya; sin él, nada se recuerda entre sesiones.
    pub fn new(path: Option<PathBuf>) -> Self {
        let mut insights = Self::default();
        insights.programs = Programs::load(path);
        insights
    }

    /// Del más antiguo al más reciente.
    pub fn events(&self) -> &VecDeque<Event> {
        &self.events
    }

    /// Segundos que faltan para empezar a avisar de programas nuevos.
    pub fn learning_left(&self) -> i64 {
        (LEARNING_SECONDS - self.programs.saved.learned_seconds).max(0)
    }

    pub fn observe(&mut self, at: DateTime<Local>, snapshot: &Snapshot) {
        let apps = usage_by_app(&snapshot.processes);
        self.watch_cpu(at, snapshot, &apps);
        self.watch_memory(at, snapshot, &apps);
        self.watch_apps(at, snapshot, &apps);
        self.watch_programs(at, snapshot);
        self.last = Some(at);
    }

    fn add(&mut self, kind: Kind, start: DateTime<Local>, text: String, detail: String) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.events.push_back(Event {
            id,
            kind,
            start,
            end: None,
            peak: start,
            text,
            detail,
        });
        if self.events.len() > MAX_EVENTS {
            self.events.pop_front();
        }
        id
    }

    fn update(&mut self, id: u64, change: impl FnOnce(&mut Event)) {
        if let Some(event) = self.events.iter_mut().find(|event| event.id == id) {
            change(event);
        }
    }

    fn watch_cpu(&mut self, at: DateTime<Local>, snapshot: &Snapshot, apps: &[AppUsage]) {
        self.recent.push_back((at, snapshot.cpu));
        if self.recent.len() > 3 {
            let (_, old) = self.recent.pop_front().unwrap_or_default();
            // Lo que ocurre durante un pico no cuenta como habitual.
            if self.cpu.is_none() {
                self.baseline.push_back(old);
                if self.baseline.len() > 60 {
                    self.baseline.pop_front();
                }
            }
        }
        // La media de tres muestras descarta los picos de un instante.
        let average =
            self.recent.iter().map(|(_, cpu)| cpu).sum::<f32>() / self.recent.len() as f32;

        if self.cpu.is_none() {
            if self.baseline.len() < MIN_BASELINE {
                return;
            }
            let mut sorted: Vec<f32> = self.baseline.iter().copied().collect();
            sorted.sort_by(f32::total_cmp);
            let usual = sorted[sorted.len() / 2];
            let trigger = (usual + CPU_JUMP).clamp(NOTICEABLE_CPU, HIGH_CPU);
            if average < trigger {
                return;
            }
            let start = self.recent.front().map_or(at, |(at, _)| *at);
            let event = self.add(Kind::Cpu, start, String::new(), String::new());
            self.cpu = Some(CpuPeak {
                event,
                release: trigger - 10.0,
                peak: 0.0,
                samples: 0.0,
                total: 0.0,
                by_app: HashMap::new(),
            });
        }

        let Some(mut cpu) = self.cpu.take() else {
            return;
        };
        let new_peak = snapshot.cpu > cpu.peak;
        cpu.peak = cpu.peak.max(snapshot.cpu);
        let over = average < cpu.release;
        // La bajada final no forma parte de la causa.
        if !over {
            cpu.samples += 1.0;
            cpu.total += snapshot.cpu;
            for app in apps {
                *cpu.by_app.entry(app.name.clone()).or_default() += app.cpu;
            }
        }
        let text = format!("La CPU subió al {:.0}%: {}", cpu.peak, cpu_cause(&cpu));
        let detail = cpu_detail(&cpu);
        self.update(cpu.event, |event| {
            event.text = text;
            event.detail = detail;
            if new_peak {
                event.peak = at;
            }
            if over {
                event.end = Some(at);
            }
        });
        if !over {
            self.cpu = Some(cpu);
        }
    }

    fn watch_memory(&mut self, at: DateTime<Local>, snapshot: &Snapshot, apps: &[AppUsage]) {
        let used = percent(snapshot.memory_used, snapshot.memory_total);
        let (event, peak) = match self.memory {
            Some((event, _)) if used < MEMORY_RELIEVED => {
                self.memory = None;
                self.update(event, |event| event.end = Some(at));
                return;
            }
            Some(current) => current,
            None if used >= MEMORY_FULL => {
                let detail = "Con la memoria casi llena, Windows usa el disco y todo va más lento. \
                              Cerrar la app que más ocupa es lo que más ayuda.";
                let event = self.add(Kind::MemoryFull, at, String::new(), detail.into());
                (event, 0.0)
            }
            None => return,
        };
        if used > peak {
            let top = apps.iter().max_by_key(|app| app.memory);
            let cause = top.map_or_else(String::new, |app| {
                format!(
                    ": lo que más ocupa es {}, con {}",
                    app.name,
                    format_bytes(app.memory as f64)
                )
            });
            self.update(event, |event| {
                event.text = format!("La memoria llegó al {used:.0}%{cause}");
                event.peak = at;
            });
        }
        self.memory = Some((event, used.max(peak)));
    }

    fn watch_apps(&mut self, at: DateTime<Local>, snapshot: &Snapshot, apps: &[AppUsage]) {
        let first = self.last.is_none();
        let mut instances: HashMap<&str, HashSet<(u32, u64)>> = HashMap::new();
        for process in snapshot.processes.iter().filter(|p| p.is_readable()) {
            instances
                .entry(&process.name)
                .or_default()
                .insert((process.pid, process.start_time));
        }

        let mut states = mem::take(&mut self.apps);
        for usage in apps {
            let state = states.entry(usage.name.clone()).or_default();
            let current = instances.remove(usage.name.as_str()).unwrap_or_default();
            state.since.get_or_insert_with(|| {
                let start = current.iter().map(|&(_, start)| start).min().unwrap_or(0);
                DateTime::from_timestamp(start as i64, 0).map_or(at, Into::into)
            });
            state.memory = usage.memory;
            self.watch_growth(at, usage, state);
            self.watch_restarts(at, &usage.name, state, current, first);
        }

        states.retain(|name, state| {
            if apps.iter().any(|usage| usage.name == *name) {
                return true;
            }
            if let Some(since) = state.since.take() {
                if state.memory >= BIG_APP {
                    let text = format!(
                        "Se cerró {name} y dejó libres unos {}",
                        format_bytes(state.memory as f64)
                    );
                    let detail = format!("Llevaba abierta {}.", describe_span(at - since));
                    // Justo antes de cerrarse es cuando todavía se puede ver.
                    let before = self.last.unwrap_or(at);
                    let id = self.add(Kind::Closed, at, text, detail);
                    self.update(id, |event| {
                        event.peak = before;
                        event.end = Some(at);
                    });
                }
                if let Some(id) = state.growth.take() {
                    self.update(id, |event| event.end = Some(at));
                }
                state.minutes.clear();
                state.instances.clear();
            }
            // Una app que se cierra y se abre en bucle también pasa ratos sin existir.
            state.starts.retain(|start| at - *start <= RESTART_WINDOW);
            if state.starts.is_empty() {
                if let Some(id) = state.restarts.take() {
                    self.update(id, |event| event.end = Some(at));
                }
                return false;
            }
            true
        });
        self.apps = states;
    }

    fn watch_growth(&mut self, at: DateTime<Local>, usage: &AppUsage, state: &mut App) {
        let minute = at.timestamp().div_euclid(60);
        match state.minutes.back_mut() {
            Some((last, memory)) if *last == minute => {
                *memory = usage.memory.min(*memory);
                return;
            }
            Some((last, _)) if *last + 1 != minute => state.minutes.clear(),
            _ => {}
        }
        // Empieza un minuto: los que hay ya están completos.
        let mut from = state.minutes.len().saturating_sub(1);
        while from > 0 {
            let (before, after) = (state.minutes[from - 1].1, state.minutes[from].1);
            if (after as f64) < before as f64 * 1.005 {
                break;
            }
            from -= 1;
        }
        let steps = state.minutes.len().saturating_sub(1) - from.min(state.minutes.len());
        let (low, high) = match (state.minutes.get(from), state.minutes.back()) {
            (Some(low), Some(high)) => (low.1, high.1),
            _ => (0, 0),
        };
        let growing = steps >= GROWTH_MINUTES
            && high - low >= GROWTH_BYTES
            && high as f64 >= low as f64 * 1.15;
        state.minutes.push_back((minute, usage.memory));
        if state.minutes.len() > 60 {
            state.minutes.pop_front();
        }

        if !growing {
            if let Some(id) = state.growth.take() {
                self.update(id, |event| event.end = Some(at));
            }
            return;
        }
        let text = format!(
            "{} lleva {steps} minutos subiendo de memoria: de {} a {}",
            usage.name,
            format_bytes(low as f64),
            format_bytes(high as f64)
        );
        let id = *state.growth.get_or_insert_with(|| {
            let detail = "Puede ser trabajo normal, como cargar algo grande. Si no para nunca, \
                          suele ser un fallo de la app, y reiniciarla libera esa memoria.";
            let start = at - TimeDelta::minutes(steps as i64);
            self.add(Kind::MemoryGrowth, start, String::new(), detail.into())
        });
        self.update(id, |event| {
            event.text = text;
            event.peak = at;
        });
    }

    fn watch_restarts(
        &mut self,
        at: DateTime<Local>,
        name: &str,
        state: &mut App,
        current: HashSet<(u32, u64)>,
        first: bool,
    ) {
        let started = current
            .iter()
            .filter(|instance| !state.instances.contains(*instance))
            .count();
        let survivors = current.len() - started;
        if current.len() > 1 {
            // Varias copias a la vez es lo normal en compiladores y navegadores, no un bucle.
            state.starts.clear();
        } else if started == 1 && survivors == 0 && !first {
            state.starts.push_back(at);
        }
        state.instances = current;
        state.starts.retain(|start| at - *start <= RESTART_WINDOW);

        if state.starts.len() >= RESTARTS {
            let count = state.starts.len();
            let start = state.starts.front().copied().unwrap_or(at);
            let id = *state.restarts.get_or_insert_with(|| {
                let detail = "Puede estar fallando al arrancar, o que otro programa la lance una y \
                              otra vez. En los detalles del proceso se ve quién es su padre.";
                self.add(Kind::Restarts, start, String::new(), detail.into())
            });
            if started > 0 {
                self.update(id, |event| {
                    event.text = format!("{name} se abrió y se cerró {count} veces en 2 minutos");
                    event.peak = at;
                });
            }
        } else if let Some(id) = state.restarts.take() {
            self.update(id, |event| event.end = Some(at));
        }
    }

    fn watch_programs(&mut self, at: DateTime<Local>, snapshot: &Snapshot) {
        // Un salto largo es una pausa o el equipo suspendido, no tiempo observando.
        let elapsed = self
            .last
            .map_or(0, |last| (at - last).num_seconds().clamp(0, 60));
        let learning = self.learning_left() > 0;
        if learning && let Some(last) = self.last {
            // Se cuenta por segundos enteros de reloj para no perder las fracciones.
            let ticks = (at.timestamp() - last.timestamp()).clamp(0, elapsed + 1);
            self.programs.saved.learned_seconds += ticks;
        }
        for process in &snapshot.processes {
            let name = process.name.to_lowercase();
            if self.programs.saved.programs.contains(&name) {
                continue;
            }
            self.programs.saved.programs.insert(name);
            self.programs.dirty = true;
            if learning {
                continue;
            }
            let parent = process
                .parent
                .and_then(|pid| snapshot.processes.iter().find(|other| other.pid == pid))
                .map_or_else(String::new, |parent| {
                    format!(", abierto por {}", parent.name)
                });
            let path = process.exe.as_deref().unwrap_or("ruta desconocida");
            let id = self.add(
                Kind::NewProgram,
                at,
                format!("Primera vez que se ve {}{parent}", process.name),
                format!(
                    "Está en {path}. Nuevo no significa peligroso, solo que no lo habías usado."
                ),
            );
            self.update(id, |event| event.end = Some(at));
        }
        self.programs.save_if_due(at);
    }
}

fn top_app(cpu: &CpuPeak) -> Option<(&str, f32)> {
    let (name, sum) = cpu.by_app.iter().max_by(|a, b| a.1.total_cmp(b.1))?;
    let share = if cpu.total > 0.0 {
        sum / cpu.total
    } else {
        0.0
    };
    // Con menos de una cuarta parte, señalar a una sola app sería engañoso.
    (share >= 0.25).then_some((name.as_str(), sum / cpu.samples))
}

fn cpu_cause(cpu: &CpuPeak) -> String {
    match top_app(cpu) {
        Some((name, average)) => format!("{name} usó el {average:.0}% de media"),
        None => "ninguna app destaca".into(),
    }
}

fn cpu_detail(cpu: &CpuPeak) -> String {
    let seen: f32 = cpu.by_app.values().sum();
    if cpu.total > 0.0 && seen < cpu.total * 0.5 {
        "Más de la mitad viene de procesos que no se pueden leer sin abrir la terminal como \
         administrador."
            .into()
    } else if top_app(cpu).is_some() {
        "Es la app que más CPU usó mientras duró la subida.".into()
    } else {
        "Fue la suma de varias apps, sin una causa única.".into()
    }
}

/// Duración en palabras: "40 s", "12 min", "2 h 5 min".
pub fn describe_span(span: TimeDelta) -> String {
    let seconds = span.num_seconds().max(0);
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min", seconds / 60),
        _ => format!("{} h {} min", seconds / 3600, seconds / 60 % 60),
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct SavedPrograms {
    learned_seconds: i64,
    programs: BTreeSet<String>,
}

/// Programas vistos alguna vez. Solo nombres, y solo en este equipo.
#[derive(Default)]
struct Programs {
    path: Option<PathBuf>,
    saved: SavedPrograms,
    dirty: bool,
    last_save: Option<DateTime<Local>>,
}

impl Programs {
    fn load(path: Option<PathBuf>) -> Self {
        let saved = path
            .as_ref()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self {
            path,
            saved,
            ..Self::default()
        }
    }

    fn save_if_due(&mut self, at: DateTime<Local>) {
        let due = *self.last_save.get_or_insert(at) + TimeDelta::seconds(30) <= at;
        if due && self.dirty {
            self.last_save = Some(at);
            self.save();
        }
    }

    fn save(&mut self) {
        self.dirty = false;
        let Some(path) = self.path.clone() else {
            return;
        };
        // Otra ventana de crazyterm puede haber guardado mientras tanto.
        let other = Self::load(Some(path.clone())).saved.clone();
        self.saved.programs.extend(other.programs);
        self.saved.learned_seconds = self.saved.learned_seconds.max(other.learned_seconds);
        let result = serde_json::to_string(&self.saved)
            .map_err(std::io::Error::from)
            .and_then(|text| fs::write(&path, text));
        if let Err(error) = result {
            warn!("no se pudieron guardar los programas vistos: {error}");
        }
    }
}

impl Drop for Insights {
    fn drop(&mut self) {
        // El tiempo de aprendizaje también cuenta aunque no haya programas nuevos.
        if self.last.is_some() {
            self.programs.save();
        }
    }
}

#[cfg(test)]
mod tests;
