//! Toma de muestras del sistema en un hilo aparte, para que la interfaz nunca se bloquee.

use std::{
    collections::HashMap,
    net::IpAddr,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use sysinfo::MINIMUM_CPU_UPDATE_INTERVAL;

use crate::system::{
    care::{
        maintenance::{self, Finding, Job},
        optimize::{self, Fix},
    },
    hardware::{
        health,
        network::{self, Connections},
        storage::{self, Scan},
    },
    model::{HostInfo, Snapshot},
    programs::{
        services,
        services::{Service, ServiceAction},
        startup::{self, Impact, StartupItem},
    },
};

mod sampler;

use sampler::Sampler;

/// Los servicios y el inicio cambian poco: no hace falta leerlos en cada muestra.
const INVENTORY_INTERVAL: Duration = Duration::from_secs(5);
/// Contar los archivos temporales recorre el disco.
const SETTINGS_INTERVAL: Duration = Duration::from_secs(300);

/// `start_time` identifica al proceso junto con el PID, por si Windows reutiliza el PID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub pid: u32,
    pub start_time: u64,
}

#[derive(Debug)]
pub enum Command {
    /// En orden: si el primero es el padre, suele llevarse a los demás y no puede relanzarlos.
    Kill(Vec<Target>),
    Pause(bool),
    Service {
        name: String,
        action: ServiceAction,
    },
    /// Activa o desactiva un programa de inicio: lo contrario de su estado actual.
    ToggleStartup(StartupItem),
    Apply(Fix),
    /// Tareas de mantenimiento, todas a la vez.
    Maintain(Vec<Job>),
    /// Busca los nombres de estas direcciones.
    Resolve(Vec<IpAddr>),
    /// Baja la prioridad de estos procesos, o les devuelve la que tenían.
    Priority {
        name: String,
        targets: Vec<Target>,
        lower: bool,
    },
    /// Suma lo que ocupa cada carpeta de un disco. Se detiene al poner a `true` lo que lleva.
    Scan(String, Arc<AtomicBool>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KillOutcome {
    Killed,
    /// El proceso ya había terminado.
    Gone,
    Failed,
}

#[derive(Debug)]
pub enum Message {
    Snapshot(Snapshot),
    Network(Connections),
    Resolved(IpAddr, Option<String>),
    Inventory {
        services: Vec<Service>,
        startup: Vec<StartupItem>,
    },
    /// Resultado de cada proceso, en el orden en que se pidió.
    Kill(Vec<(u32, KillOutcome)>),
    /// Resultado de una orden sobre un servicio o un programa de inicio.
    Done(Result<String, String>),
    Settings(optimize::Settings),
    Maintained(Job, Result<Finding, String>),
    Health(Result<Vec<health::Group>, String>),
    /// Lo que pesó cada programa en el último arranque.
    Impacts(Vec<Impact>),
    /// Cómo va la lectura de un disco. `None` si se canceló.
    Scanned(String, Option<Scan>),
}

fn inventory() -> Message {
    Message::Inventory {
        services: services::list(),
        startup: startup::items(),
    }
}

/// Ejecuta una orden que puede tardar sin detener las muestras, y relee las listas al acabar.
fn in_background(
    messages: &Sender<Message>,
    work: impl FnOnce() -> Result<String, String> + Send + 'static,
) {
    let messages = messages.clone();
    thread::spawn(move || {
        // Si la aplicación ya se cerró, no queda nadie a quien avisar.
        let _ = messages.send(Message::Done(work()));
        let _ = messages.send(inventory());
        let _ = messages.send(Message::Settings(optimize::read()));
    });
}

pub struct Monitor {
    pub commands: Sender<Command>,
    pub messages: Receiver<Message>,
    pub host: HostInfo,
}

impl Monitor {
    pub fn spawn(interval: Duration) -> color_eyre::Result<Self> {
        let mut sampler = Sampler::new()?;
        let host = sampler.host();
        let (commands, command_rx) = mpsc::channel();
        let (message_tx, messages) = mpsc::channel();
        let settings_tx = message_tx.clone();
        thread::Builder::new()
            .name("settings".into())
            .spawn(move || {
                let _ = settings_tx.send(Message::Impacts(startup::impacts()));
                while settings_tx
                    .send(Message::Settings(optimize::read()))
                    .is_ok()
                {
                    thread::sleep(SETTINGS_INTERVAL);
                }
            })?;
        let health_tx = message_tx.clone();
        thread::Builder::new()
            .name("health".into())
            .spawn(move || health::watch(health_tx))?;
        thread::Builder::new()
            .name("monitor".into())
            .spawn(move || run(sampler, interval, command_rx, message_tx))?;
        Ok(Self {
            commands,
            messages,
            host,
        })
    }
}

fn run(
    mut sampler: Sampler,
    interval: Duration,
    commands: Receiver<Command>,
    messages: Sender<Message>,
) {
    // El uso de CPU es una diferencia entre dos muestras, así que la segunda se toma cuanto antes.
    let soon = MINIMUM_CPU_UPDATE_INTERVAL + Duration::from_millis(50);
    if messages.send(Message::Snapshot(sampler.sample())).is_err() {
        return;
    }
    let mut connections = network::Meter::default();
    let mut paused = false;
    let mut last_inventory: Option<Instant> = None;
    let mut next = Some(Instant::now() + soon);
    loop {
        if !paused && last_inventory.is_none_or(|at| at.elapsed() >= INVENTORY_INTERVAL) {
            last_inventory = Some(Instant::now());
            if messages.send(inventory()).is_err() {
                return;
            }
        }
        let command = match next {
            Some(at) => commands.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => commands.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let message = match command {
            Ok(Command::Kill(targets)) => {
                let outcomes = targets
                    .into_iter()
                    .map(|target| (target.pid, sampler.kill(target)))
                    .collect();
                next = Some(Instant::now() + soon);
                Message::Kill(outcomes)
            }
            Ok(Command::Priority {
                name,
                targets,
                lower,
            }) => {
                next = (!paused).then(|| Instant::now() + soon);
                Message::Done(sampler.set_priority(&name, &targets, lower))
            }
            Ok(Command::Scan(disk, cancel)) => {
                let messages = messages.clone();
                thread::spawn(move || {
                    let result = storage::scan(Path::new(&disk), &cancel, |files, bytes| {
                        let running = Some(Scan::Running { files, bytes });
                        if messages
                            .send(Message::Scanned(disk.clone(), running))
                            .is_err()
                        {
                            cancel.store(true, Ordering::Relaxed);
                        }
                    });
                    let scan = match result {
                        Ok(tree) => tree.map(|tree| Scan::Done(Arc::new(tree))),
                        Err(error) => Some(Scan::Failed(error)),
                    };
                    let _ = messages.send(Message::Scanned(disk, scan));
                });
                continue;
            }
            Ok(Command::Pause(pause)) => {
                paused = pause;
                next = (!paused).then(|| Instant::now() + soon);
                continue;
            }
            Ok(Command::Service { name, action }) => {
                in_background(&messages, move || {
                    let (done, verb) = match action {
                        ServiceAction::Start => ("iniciado", "iniciar"),
                        ServiceAction::Stop => ("detenido", "detener"),
                        ServiceAction::Restart => ("reiniciado", "reiniciar"),
                    };
                    services::control(&name, action)
                        .map(|()| format!("Servicio {name} {done}"))
                        .map_err(|error| format!("No se pudo {verb} {name}: {error}"))
                });
                continue;
            }
            Ok(Command::Resolve(addresses)) => {
                // Las que no responden tardan segundos: se reparten entre unos pocos hilos.
                for part in addresses.chunks(addresses.len().div_ceil(8).max(1)) {
                    let (part, messages) = (part.to_vec(), messages.clone());
                    thread::spawn(move || {
                        for address in part {
                            let name = network::host_name(address);
                            let _ = messages.send(Message::Resolved(address, name));
                        }
                    });
                }
                continue;
            }
            Ok(Command::Maintain(jobs)) => {
                let messages = messages.clone();
                thread::spawn(move || {
                    // Si la aplicación ya se cerró, no queda nadie a quien contárselo.
                    maintenance::run(&jobs, |job, result| {
                        let _ = messages.send(Message::Maintained(job, result));
                    });
                    let _ = messages.send(Message::Settings(optimize::read()));
                });
                continue;
            }
            Ok(Command::Apply(fix)) => {
                in_background(&messages, move || optimize::apply(fix));
                continue;
            }
            Ok(Command::ToggleStartup(item)) => {
                in_background(&messages, move || {
                    let (done, verb) = if item.enabled {
                        ("no arrancará", "desactivar")
                    } else {
                        ("arrancará", "activar")
                    };
                    startup::set_enabled(&item.approval, !item.enabled)
                        .map(|()| format!("{} {done} al iniciar sesión", item.name))
                        .map_err(|error| format!("No se pudo {verb} {}: {error}", item.name))
                });
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {
                let snapshot = sampler.sample();
                let names: HashMap<u32, &str> = snapshot
                    .processes
                    .iter()
                    .map(|process| (process.pid, process.name.as_str()))
                    .collect();
                let connections = connections.read(|pid| names.get(&pid).map(|&name| name.into()));
                if messages.send(Message::Network(connections)).is_err() {
                    return;
                }
                next = (!paused).then(|| Instant::now() + interval);
                Message::Snapshot(snapshot)
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if messages.send(message).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests;
