//! Avisos: cuándo merece la pena interrumpir al usuario y cómo se lo dice Windows.
//!
//! Un aviso repetido se acaba ignorando, así que cada problema se anuncia una vez: los límites, hasta
//! que el valor baja con claridad, y los del equipo, hasta que se arreglan.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::PathBuf,
};

use chrono::{DateTime, Local, NaiveDate, TimeDelta};
use tracing::warn;

use crate::{
    format::{format_bytes, percent},
    system::{
        health::{Component, Group, LOW_SPACE_SUMMARY, VERY_HOT},
        model::{Snapshot, usage_by_app},
        notify::{Alert, Notifier},
    },
};

/// Entre dos avisos del mismo límite.
const COOLDOWN: TimeDelta = TimeDelta::minutes(15);
/// Sin datos durante más tiempo (pausa o suspensión) no se sabe qué pasó en medio.
const MAX_GAP: TimeDelta = TimeDelta::minutes(1);
/// Las unidades pequeñas suelen ser instaladores o particiones que siempre están llenas.
const SMALL_DISK: u64 = 20 << 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    Memory,
    Cpu,
    GpuHeat,
    DiskSpace,
    Hardware,
    Care,
}

impl Rule {
    pub const ALL: [Self; 6] = [
        Self::Memory,
        Self::Cpu,
        Self::GpuHeat,
        Self::DiskSpace,
        Self::Hardware,
        Self::Care,
    ];

    /// Nombre con el que se guarda. No debe cambiar entre versiones.
    fn id(self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Cpu => "cpu",
            Self::GpuHeat => "gpu-heat",
            Self::DiskSpace => "disk-space",
            Self::Hardware => "hardware",
            Self::Care => "care",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Memory => "Memoria llena",
            Self::Cpu => "Procesador al límite",
            Self::GpuHeat => "Gráfica caliente",
            Self::DiskSpace => "Poco espacio libre",
            Self::Hardware => "Fallos del equipo",
            Self::Care => "Mantenimiento",
        }
    }

    /// Límites que se pueden elegir. En los que solo se activan, el número no significa nada.
    fn limits(self) -> &'static [u32] {
        match self {
            Self::Memory => &[80, 85, 90, 95],
            Self::Cpu => &[70, 80, 90, 95],
            Self::GpuHeat => &[75, 80, 85, 90],
            Self::DiskSpace => &[5, 10, 15, 20],
            Self::Hardware | Self::Care => &[1],
        }
    }

    fn default_limit(self) -> u32 {
        match self {
            Self::Memory | Self::Cpu => 90,
            Self::GpuHeat => 85,
            Self::DiskSpace => 10,
            Self::Hardware | Self::Care => 1,
        }
    }
}

/// Lo que el usuario ha elegido.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AlertPrefs {
    /// Solo lo cambiado. `None`: desactivado.
    changed: BTreeMap<&'static str, Option<u32>>,
    pub silenced_until: Option<DateTime<Local>>,
}

impl AlertPrefs {
    pub fn limit(&self, rule: Rule) -> Option<u32> {
        let changed = self.changed.get(rule.id()).copied();
        changed.unwrap_or(Some(rule.default_limit()))
    }

    /// Recorre los límites y, entre el último y el primero, "desactivado".
    pub fn cycle(&mut self, rule: Rule, forward: bool) {
        let limits = rule.limits();
        let count = limits.len() + 1;
        let current = self.limit(rule);
        let index = limits
            .iter()
            .position(|limit| Some(*limit) == current)
            .unwrap_or(limits.len());
        let step = if forward { 1 } else { count - 1 };
        let next = limits.get((index + step) % count).copied();
        self.changed.insert(rule.id(), next);
    }

    pub fn describe(&self, rule: Rule) -> String {
        match (self.limit(rule), rule) {
            (None, _) => "no".into(),
            (Some(_), Rule::Hardware | Rule::Care) => "sí".into(),
            (Some(limit), Rule::GpuHeat) => format!("{limit} °C"),
            (Some(limit), Rule::DiskSpace) => format!("menos del {limit}%"),
            (Some(limit), _) => format!("{limit}%"),
        }
    }

    pub fn is_silenced(&self, now: DateTime<Local>) -> bool {
        self.silenced_until.is_some_and(|until| now < until)
    }

    /// Recorre: no, 1 hora, 8 horas.
    pub fn cycle_silence(&mut self, forward: bool, now: DateTime<Local>) {
        let current = match self.silenced_until {
            Some(until) if until > now + TimeDelta::hours(1) => 2,
            Some(until) if until > now => 1,
            _ => 0,
        };
        let next = (current + if forward { 1 } else { 2 }) % 3;
        self.silenced_until = match next {
            0 => None,
            1 => Some(now + TimeDelta::hours(1)),
            _ => Some(now + TimeDelta::hours(8)),
        };
    }

    pub fn save(&self) -> BTreeMap<String, Option<u32>> {
        let changed = self.changed.iter();
        changed.map(|(id, limit)| ((*id).into(), *limit)).collect()
    }

    /// Lo que no se conozca se queda de fábrica.
    pub fn load(
        saved: &BTreeMap<String, Option<u32>>,
        silenced_until: Option<DateTime<Local>>,
    ) -> Self {
        let rules = Rule::ALL.into_iter();
        let known = rules.filter_map(|rule| {
            let limit = *saved.get(rule.id())?;
            let valid = limit.is_none_or(|limit| rule.limits().contains(&limit));
            valid.then_some((rule.id(), limit))
        });
        Self {
            changed: known.collect(),
            silenced_until,
        }
    }
}

/// Seguimiento de un valor respecto a su límite.
#[derive(Default)]
struct Watch {
    since: Option<DateTime<Local>>,
    announced: bool,
    last: Option<DateTime<Local>>,
}

impl Watch {
    /// Si toca avisar. `calm` pide algo más que bajar del límite, para no avisar otra vez si el
    /// valor sube y baja justo en el borde.
    fn step(&mut self, at: DateTime<Local>, over: bool, calm: bool, hold: TimeDelta) -> bool {
        if calm {
            self.announced = false;
        }
        if !over {
            self.since = None;
            return false;
        }
        let since = *self.since.get_or_insert(at);
        let recent = self.last.is_some_and(|last| at - last < COOLDOWN);
        if self.announced || recent || at - since < hold {
            return false;
        }
        self.announced = true;
        self.last = Some(at);
        true
    }
}

#[derive(Default)]
pub struct Alerts {
    watches: HashMap<String, Watch>,
    last_seen: Option<DateTime<Local>>,
    /// Problemas del equipo ya anunciados y el último día que seguían ahí.
    known: BTreeMap<String, NaiveDate>,
    path: Option<PathBuf>,
    notifier: Option<Notifier>,
}

impl Alerts {
    pub fn load(dir: PathBuf) -> Self {
        let path = dir.join("alerts.json");
        let known = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self {
            known,
            path: Some(path),
            notifier: Notifier::spawn(dir.join("alerts.lock")),
            ..Self::default()
        }
    }

    /// Lo enseña Windows, si esta es la ventana de crazyterm que se encarga.
    pub fn show(&self, alert: &Alert) {
        if let Some(notifier) = &self.notifier {
            notifier.show(alert.clone());
        }
    }

    pub fn observe(
        &mut self,
        at: DateTime<Local>,
        snapshot: &Snapshot,
        prefs: &AlertPrefs,
    ) -> Vec<Alert> {
        if self.last_seen.is_some_and(|last| at - last > MAX_GAP) {
            for watch in self.watches.values_mut() {
                watch.since = None;
            }
        }
        self.last_seen = Some(at);
        // Lo que siga pasando al acabar el silencio se avisará entonces.
        if prefs.is_silenced(at) {
            return Vec::new();
        }
        let mut alerts = Vec::new();
        let mut watch = |key: &str, over, calm, hold| {
            let watch = self.watches.entry(key.to_owned()).or_default();
            watch.step(at, over, calm, hold)
        };

        if let Some(limit) = prefs.limit(Rule::Memory).map(|limit| limit as f32) {
            let used = percent(snapshot.memory_used, snapshot.memory_total);
            let hold = TimeDelta::seconds(30);
            if watch("memory", used >= limit, used < limit - 5.0, hold) {
                let apps = usage_by_app(&snapshot.processes);
                let top = apps.iter().max_by_key(|app| app.memory);
                let body = top.map_or_else(String::new, |app| {
                    let memory = format_bytes(app.memory as f64);
                    format!("Lo que más ocupa: {} ({memory}).", app.name)
                });
                alerts.push(Alert {
                    title: format!("Memoria al {used:.0}%"),
                    body,
                });
            }
        }
        if let Some(limit) = prefs.limit(Rule::Cpu).map(|limit| limit as f32) {
            let used = snapshot.cpu;
            let hold = TimeDelta::minutes(2);
            if watch("cpu", used >= limit, used < limit - 5.0, hold) {
                let apps = usage_by_app(&snapshot.processes);
                let top = apps.iter().max_by(|a, b| a.cpu.total_cmp(&b.cpu));
                let body = top.map_or_else(String::new, |app| {
                    format!("Lo que más usa ahora: {} ({:.0}%).", app.name, app.cpu)
                });
                alerts.push(Alert {
                    title: format!("Procesador al {used:.0}% desde hace 2 minutos"),
                    body,
                });
            }
        }
        if let Some(limit) = prefs.limit(Rule::GpuHeat).map(|limit| limit as f32) {
            for gpu in &snapshot.gpus {
                let Some(degrees) = gpu.sensors.temperature else {
                    continue;
                };
                let key = format!("gpu {}", gpu.id);
                let hold = TimeDelta::seconds(30);
                if watch(&key, degrees >= limit, degrees < limit - 5.0, hold) {
                    alerts.push(Alert {
                        title: format!("Gráfica a {degrees:.0} °C"),
                        body: format!("{}: revisa los ventiladores y el polvo.", gpu.name),
                    });
                }
            }
        }
        if let Some(limit) = prefs.limit(Rule::DiskSpace).map(|limit| limit as f32) {
            for disk in snapshot
                .disks
                .iter()
                .filter(|disk| disk.total >= SMALL_DISK)
            {
                let free = percent(disk.available, disk.total);
                let key = format!("disk {}", disk.mount);
                if watch(&key, free < limit, free > limit + 2.0, TimeDelta::zero()) {
                    let left = format_bytes(disk.available as f64);
                    alerts.push(Alert {
                        title: format!("Queda el {free:.0}% libre en {}", disk.mount),
                        body: format!("Son {left}. Mira en Optimizar qué se puede borrar."),
                    });
                }
            }
        }
        alerts
    }

    /// Anuncia lo que se haya estropeado en `groups`. Un aviso para todo lo que aparezca a la vez.
    pub fn review(
        &mut self,
        at: DateTime<Local>,
        rule: Rule,
        groups: &[Group],
        prefs: &AlertPrefs,
    ) -> Option<Alert> {
        if prefs.is_silenced(at) || prefs.limit(rule).is_none() {
            return None;
        }
        let today = at.date_naive();
        let before = self.known.clone();
        let mut current = Vec::new();
        let mut new: Vec<&Component> = Vec::new();
        for component in groups.iter().flat_map(|group| &group.components) {
            if !component.state.is_problem() || has_own_rule(component) {
                continue;
            }
            // Si empeora, cuenta como otro problema.
            let key = format!(
                "{}/{}/{}",
                rule.id(),
                component.name,
                component.state.label()
            );
            if self.known.insert(key.clone(), today).is_none() {
                new.push(component);
            }
            current.push(key);
        }
        // Se olvida al día siguiente de arreglarse: una temperatura que va y viene avisa una vez.
        self.known.retain(|key, last| {
            let other = key.split('/').next() != Some(rule.id());
            other || current.contains(key) || (today - *last).num_days() <= 1
        });
        if self.known != before {
            self.save();
        }
        match new[..] {
            [] => None,
            [component] => Some(Alert {
                title: component.name.clone(),
                body: format!("{}. {}", component.summary, component.advice),
            }),
            _ => {
                let names: Vec<_> = new.iter().map(|c| c.name.as_str()).collect();
                let count = new.len();
                let (title, place) = match rule {
                    Rule::Care => (
                        format!("Toca hacer {count} tareas de mantenimiento"),
                        "Mantenimiento",
                    ),
                    _ => (format!("{count} componentes necesitan atención"), "Equipo"),
                };
                Some(Alert {
                    title,
                    body: format!("{}. Míralo en {place}.", names.join(", ")),
                })
            }
        }
    }

    fn save(&self) {
        let Some(path) = &self.path else {
            return;
        };
        let saved = serde_json::to_string_pretty(&self.known)
            .map_err(std::io::Error::from)
            .and_then(|text| fs::write(path, text));
        if let Err(error) = saved {
            warn!("no se pudo guardar {}: {error}", path.display());
        }
    }
}

/// El espacio y el calor de la gráfica ya se vigilan con el límite que elige el usuario.
fn has_own_rule(component: &Component) -> bool {
    component.summary == VERY_HOT || component.summary.starts_with(LOW_SPACE_SUMMARY)
}

#[cfg(test)]
mod tests;
