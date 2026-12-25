//! Qué proceso abrió a cuál, y lo que suma cada rama.

use std::collections::HashMap;

use crate::system::model::ProcessInfo;

/// Consumo de un proceso o, en el árbol, de él y todos sus descendientes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Totals {
    pub(super) processes: usize,
    pub(super) cpu: f32,
    pub(super) gpu: f32,
    pub(super) memory: u64,
    pub(super) read: f64,
    pub(super) write: f64,
    /// Si se pudo leer al menos uno.
    pub(super) readable: bool,
}

impl Totals {
    pub(super) fn of(process: &ProcessInfo) -> Self {
        Self {
            processes: 1,
            cpu: process.cpu,
            gpu: process.gpu,
            memory: process.memory,
            read: process.read_rate,
            write: process.write_rate,
            readable: process.is_readable(),
        }
    }

    pub(super) fn add(&mut self, other: Self) {
        self.processes += other.processes;
        self.cpu += other.cpu;
        // Pueden usar motores distintos, así que la suma podría pasar del total.
        self.gpu = (self.gpu + other.gpu).min(100.0);
        self.memory += other.memory;
        self.read += other.read;
        self.write += other.write;
        self.readable |= other.readable;
    }

    pub(super) fn io(&self) -> f64 {
        self.read + self.write
    }
}

/// Lanzan las aplicaciones de la sesión pero no forman parte de ellas: sus hijos empiezan un
/// grupo propio en vez de colgar todos del mismo sitio.
const LAUNCHERS: [&str; 7] = [
    "explorer.exe",
    "svchost.exe",
    "sihost.exe",
    "winlogon.exe",
    "wininit.exe",
    "userinit.exe",
    "systemd",
];

/// Relaciones entre procesos, por índice en `Snapshot::processes`.
#[derive(Default)]
pub(super) struct Tree {
    pub(super) roots: Vec<usize>,
    pub(super) children: Vec<Vec<usize>>,
}

impl Tree {
    pub(super) fn new(processes: &[ProcessInfo]) -> Self {
        let by_pid: HashMap<u32, usize> = processes
            .iter()
            .enumerate()
            .map(|(index, process)| (process.pid, index))
            .collect();
        let mut parents: Vec<Option<usize>> = processes
            .iter()
            .map(|process| {
                let index = *by_pid.get(&process.parent?)?;
                let parent = &processes[index];
                let launcher = LAUNCHERS.contains(&parent.name.to_lowercase().as_str());
                // Si el padre murió, su PID puede pertenecer ahora a un proceso más nuevo.
                (!launcher && started_before(parent, process)).then_some(index)
            })
            .collect();
        // Sin hora de inicio no se detecta un PID reutilizado, y eso podría cerrar un ciclo.
        for index in 0..parents.len() {
            let mut ancestor = parents[index];
            for _ in 0..parents.len() {
                match ancestor {
                    Some(found) if found == index => {
                        parents[index] = None;
                        break;
                    }
                    Some(found) => ancestor = parents[found],
                    None => break,
                }
            }
        }
        let mut tree = Self {
            roots: Vec::new(),
            children: vec![Vec::new(); processes.len()],
        };
        for (index, parent) in parents.into_iter().enumerate() {
            match parent {
                Some(parent) => tree.children[parent].push(index),
                None => tree.roots.push(index),
            }
        }
        tree
    }

    /// El proceso y todos sus descendientes, empezando por él.
    pub(super) fn group(&self, root: usize) -> Vec<usize> {
        let mut group = vec![root];
        let mut next = 0;
        while let Some(&index) = group.get(next) {
            group.extend(&self.children[index]);
            next += 1;
        }
        group
    }
}

pub(super) fn started_before(parent: &ProcessInfo, child: &ProcessInfo) -> bool {
    !child.is_readable() || parent.start_time <= child.start_time
}
