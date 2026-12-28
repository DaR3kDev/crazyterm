//! Historial en disco: un archivo por día con el consumo de cada app y los sucesos.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use chrono::{DateTime, Datelike, Days, Local, NaiveDate, TimeDelta, Timelike};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::{
    activity::insights::{Insights, Kind},
    system::model::Snapshot,
};

/// Lo máximo que se pierde si el programa se cierra de golpe.
const SAVE_EVERY: TimeDelta = TimeDelta::seconds(60);
/// Cada cuánto se vuelve a leer el día de hoy cuando lo escribe otra ventana.
const REREAD_EVERY: TimeDelta = TimeDelta::seconds(30);

/// Sumas ponderadas por tiempo: dividir entre los segundos da la media.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct AppHour {
    cpu: f64,
    memory: f64,
    peak: u64,
    open: f64,
    io: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Hour {
    /// Segundos grabados.
    recorded: f64,
    cpu: f64,
    apps: BTreeMap<String, AppHour>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredEvent {
    pub kind: Kind,
    pub start: DateTime<Local>,
    pub end: Option<DateTime<Local>>,
    pub text: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Day {
    hours: BTreeMap<u32, Hour>,
    events: Vec<StoredEvent>,
}

/// Periodo que se consulta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Day(NaiveDate),
    /// Los últimos días, contando hoy.
    Last(u64),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AppTotal {
    pub name: String,
    /// Media durante todo el tiempo grabado.
    pub cpu: f64,
    /// Media mientras estuvo abierta.
    pub memory: f64,
    pub peak: u64,
    /// Segundos abierta.
    pub open: f64,
    /// Bytes leídos y escritos.
    pub io: f64,
}

#[derive(Debug, Clone, Default)]
pub struct Summary {
    /// Segundos grabados.
    pub recorded: f64,
    /// CPU media de cada hora o de cada día. `None` si no se grabó nada.
    pub slots: Vec<(String, Option<f64>)>,
    pub apps: Vec<AppTotal>,
    /// Del más reciente al más antiguo.
    pub events: Vec<StoredEvent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Recording,
    /// Otra ventana de crazyterm ya lo está haciendo: si grabaran las dos, todo contaría doble.
    OtherWindow,
    Disabled,
    Failed,
}

pub struct Archive {
    /// `None` si el historial está desactivado.
    dir: Option<PathBuf>,
    keep_days: u64,
    /// Un salto mayor es una pausa o el equipo suspendido, y no cuenta.
    max_gap: TimeDelta,
    /// Mientras se conserva, ninguna otra ventana graba.
    lock: Option<File>,
    last_try: Option<DateTime<Local>>,
    failed: bool,
    date: NaiveDate,
    today: Day,
    /// Sucesos de hoy que ya estaban en el archivo.
    earlier: Vec<StoredEvent>,
    /// Los de esta sesión, que aún pueden cambiar.
    session: BTreeMap<u64, StoredEvent>,
    /// Primer suceso que corresponde a este día.
    first_event: u64,
    last: Option<DateTime<Local>>,
    last_save: Option<DateTime<Local>>,
    cache: HashMap<NaiveDate, (DateTime<Local>, Day)>,
}

impl Archive {
    pub fn new(dir: Option<PathBuf>, keep_days: u64, interval: Duration) -> Self {
        let interval = TimeDelta::from_std(interval).unwrap_or(TimeDelta::zero());
        Self {
            dir: dir.filter(|_| keep_days > 0),
            keep_days,
            max_gap: interval * 3 + TimeDelta::seconds(5),
            lock: None,
            last_try: None,
            failed: false,
            date: NaiveDate::default(),
            today: Day::default(),
            earlier: Vec::new(),
            session: BTreeMap::new(),
            first_event: 0,
            last: None,
            last_save: None,
            cache: HashMap::new(),
        }
    }

    pub fn status(&self) -> Status {
        if self.dir.is_none() {
            Status::Disabled
        } else if self.failed {
            Status::Failed
        } else if self.lock.is_some() {
            Status::Recording
        } else {
            Status::OtherWindow
        }
    }

    pub fn observe(&mut self, at: DateTime<Local>, snapshot: &Snapshot, insights: &Insights) {
        let next_event = insights.events().back().map_or(0, |event| event.id + 1);
        if self.lock.is_none() {
            if !self.acquire(at) {
                return;
            }
            // Los sucesos anteriores ya los guardó la ventana que grababa entonces.
            if self.last_try != self.last_save {
                self.first_event = next_event;
            }
        }
        if at.date_naive() != self.date {
            self.save();
            self.first_event = next_event;
            self.open_day(at.date_naive());
        }

        let elapsed = self.last.map_or(TimeDelta::zero(), |last| at - last);
        self.last = Some(at);
        if elapsed > TimeDelta::zero() && elapsed <= self.max_gap {
            self.add(at.hour(), elapsed.as_seconds_f64(), snapshot);
        }
        for event in insights.events().range(..).rev() {
            if event.id < self.first_event {
                break;
            }
            self.session.insert(
                event.id,
                StoredEvent {
                    kind: event.kind,
                    start: event.start,
                    end: event.end,
                    text: event.text.clone(),
                    detail: event.detail.clone(),
                },
            );
        }
        if self.last_save.is_none_or(|saved| at - saved >= SAVE_EVERY) {
            self.last_save = Some(at);
            self.save();
        }
    }

    fn add(&mut self, hour: u32, seconds: f64, snapshot: &Snapshot) {
        let mut usage: HashMap<&str, (f64, u64, f64)> = HashMap::new();
        for process in snapshot.processes.iter().filter(|p| p.is_readable()) {
            let app = usage.entry(&process.name).or_default();
            app.0 += f64::from(process.cpu);
            app.1 += process.memory;
            app.2 += process.io_rate();
        }
        let hour = self.today.hours.entry(hour).or_default();
        hour.recorded += seconds;
        hour.cpu += f64::from(snapshot.cpu) * seconds;
        for (name, (cpu, memory, io)) in usage {
            if !hour.apps.contains_key(name) {
                hour.apps.insert(name.to_owned(), AppHour::default());
            }
            if let Some(app) = hour.apps.get_mut(name) {
                app.cpu += cpu * seconds;
                app.memory += memory as f64 * seconds;
                app.peak = app.peak.max(memory);
                app.open += seconds;
                app.io += io * seconds;
            }
        }
    }

    /// Intenta ser la ventana que graba.
    fn acquire(&mut self, at: DateTime<Local>) -> bool {
        let Some(dir) = self.dir.clone() else {
            return false;
        };
        if self.last_try.is_some_and(|last| at - last < SAVE_EVERY) {
            return false;
        }
        let first_try = self.last_try.is_none();
        self.last_try = Some(at);
        let file = fs::create_dir_all(&dir).and_then(|()| File::create(dir.join("lock")));
        let file = match file {
            Ok(file) => file,
            Err(error) => {
                self.fail(&error);
                return false;
            }
        };
        if file.try_lock().is_err() {
            return false;
        }
        self.failed = false;
        self.lock = Some(file);
        // Si se consigue a la primera, todos los sucesos son de esta ventana.
        self.last_save = first_try.then_some(at);
        self.open_day(at.date_naive());
        self.prune(at.date_naive());
        true
    }

    fn fail(&mut self, error: &io::Error) {
        if !self.failed {
            warn!("no se puede guardar el historial: {error}");
        }
        self.failed = true;
    }

    fn open_day(&mut self, date: NaiveDate) {
        self.date = date;
        self.session.clear();
        self.today = Day::default();
        if let Some(path) = self.path(date) {
            match read_day(&path) {
                Ok(day) => self.today = day,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => {
                    // Se aparta en vez de sobrescribirlo, por si se puede recuperar.
                    warn!("historial ilegible en {}: {error}", path.display());
                    let _ = fs::rename(&path, path.with_extension("json.bad"));
                }
            }
        }
        self.earlier = self.today.events.clone();
    }

    fn path(&self, date: NaiveDate) -> Option<PathBuf> {
        let dir = self.dir.as_ref()?;
        Some(dir.join(format!("{}.json", date.format("%Y-%m-%d"))))
    }

    fn save(&mut self) {
        if self.lock.is_none() {
            return;
        }
        let Some(path) = self.path(self.date) else {
            return;
        };
        self.today.events = self.events();
        if self.today == Day::default() {
            return;
        }
        // Se escribe aparte y se cambia de golpe: un corte de luz no deja el archivo a medias.
        let temporary = path.with_extension("json.tmp");
        let result = serde_json::to_vec(&self.today)
            .map_err(io::Error::from)
            .and_then(|bytes| fs::write(&temporary, bytes))
            .and_then(|()| fs::rename(&temporary, &path));
        match result {
            Ok(()) => self.failed = false,
            Err(error) => self.fail(&error),
        }
    }

    fn events(&self) -> Vec<StoredEvent> {
        let session = self.session.values();
        self.earlier.iter().chain(session).cloned().collect()
    }

    /// Días guardados, del más antiguo al más reciente. Ignora cualquier otro archivo.
    fn dates(&self) -> BTreeSet<NaiveDate> {
        let Some(entries) = self.dir.as_ref().and_then(|dir| dir.read_dir().ok()) else {
            return BTreeSet::new();
        };
        entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name();
                let name = name.to_str()?.strip_suffix(".json")?;
                NaiveDate::parse_from_str(name, "%Y-%m-%d").ok()
            })
            .collect()
    }

    fn prune(&self, today: NaiveDate) {
        let Some(oldest) = today.checked_sub_days(Days::new(self.keep_days - 1)) else {
            return;
        };
        for date in self.dates().range(..oldest) {
            if let Some(path) = self.path(*date)
                && let Err(error) = fs::remove_file(&path)
            {
                warn!("no se pudo borrar {}: {error}", path.display());
            }
        }
    }

    /// Hoy, la última semana, el último mes y, detrás, cada día anterior con datos.
    pub fn periods(&self, today: NaiveDate) -> Vec<Period> {
        let days = self.dates().into_iter().rev();
        [Period::Day(today), Period::Last(7), Period::Last(30)]
            .into_iter()
            .chain(days.filter(|date| *date < today).map(Period::Day))
            .collect()
    }

    fn day(&mut self, date: NaiveDate, now: DateTime<Local>) -> Day {
        if self.lock.is_some() && date == self.date {
            return Day {
                events: self.events(),
                ..self.today.clone()
            };
        }
        if let Some((read, day)) = self.cache.get(&date)
            && (date != now.date_naive() || now - *read < REREAD_EVERY)
        {
            return day.clone();
        }
        let day = self
            .path(date)
            .and_then(|path| read_day(&path).ok())
            .unwrap_or_default();
        self.cache.insert(date, (now, day.clone()));
        day
    }

    pub fn summary(&mut self, period: Period, now: DateTime<Local>) -> Summary {
        let mut summary = Summary::default();
        let mut apps: BTreeMap<String, AppHour> = BTreeMap::new();
        let average = |cpu: f64, recorded: f64| (recorded > 0.0).then_some(cpu / recorded);
        let dates: Vec<NaiveDate> = match period {
            Period::Day(date) => vec![date],
            Period::Last(days) => (0..days)
                .rev()
                .filter_map(|back| now.date_naive().checked_sub_days(Days::new(back)))
                .collect(),
        };
        for date in dates {
            let day = self.day(date, now);
            if let Period::Day(_) = period {
                summary.slots = (0..24)
                    .map(|hour| {
                        let value = day.hours.get(&hour);
                        let value = value.and_then(|hour| average(hour.cpu, hour.recorded));
                        (format!("{hour:02}"), value)
                    })
                    .collect();
            } else {
                let cpu = day.hours.values().map(|hour| hour.cpu).sum();
                let recorded = day.hours.values().map(|hour| hour.recorded).sum();
                let label = date.day().to_string();
                summary.slots.push((label, average(cpu, recorded)));
            }
            for hour in day.hours.into_values() {
                summary.recorded += hour.recorded;
                for (name, usage) in hour.apps {
                    let app = apps.entry(name).or_default();
                    app.cpu += usage.cpu;
                    app.memory += usage.memory;
                    app.peak = app.peak.max(usage.peak);
                    app.open += usage.open;
                    app.io += usage.io;
                }
            }
            summary.events.extend(day.events);
        }
        summary
            .events
            .sort_by_key(|event| std::cmp::Reverse(event.start));
        summary.apps = apps
            .into_iter()
            .map(|(name, usage)| AppTotal {
                name,
                cpu: usage.cpu / summary.recorded,
                memory: usage.memory / usage.open,
                peak: usage.peak,
                open: usage.open,
                io: usage.io,
            })
            .collect();
        summary
    }
}

fn read_day(path: &Path) -> io::Result<Day> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

impl Drop for Archive {
    fn drop(&mut self) {
        self.save();
    }
}

#[cfg(test)]
mod tests;
