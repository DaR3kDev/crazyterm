//! Grabación de lo que hizo el equipo, para poder volver a cualquier momento reciente.

use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

use chrono::{DateTime, Local, TimeDelta};

use crate::system::{
    model::{ProcessInfo, Snapshot},
    programs::priority::Priority,
};

const KEEP: TimeDelta = TimeDelta::minutes(30);
/// Tope de memoria si se toman varias muestras por segundo.
const MAX_FRAMES: usize = 3600;

/// Consumo de un proceso en un momento. Lo que no cambia se comparte entre todos los momentos,
/// y así media hora ocupa unas decenas de megas.
struct Sample {
    process: Arc<ProcessInfo>,
    cpu: f32,
    gpu: f32,
    priority: Priority,
    memory: u64,
    read_rate: f32,
    write_rate: f32,
}

pub struct Frame {
    pub at: DateTime<Local>,
    /// Número que lo identifica aunque se borren los más antiguos.
    pub id: u64,
    /// Todo menos los procesos.
    pub system: Snapshot,
    samples: Vec<Sample>,
}

impl Frame {
    pub fn snapshot(&self) -> Snapshot {
        let mut snapshot = summary(&self.system);
        let now = u64::try_from(self.at.timestamp()).unwrap_or(0);
        snapshot.processes = self
            .samples
            .iter()
            .map(|sample| ProcessInfo {
                cpu: sample.cpu,
                gpu: sample.gpu,
                priority: sample.priority,
                memory: sample.memory,
                read_rate: f64::from(sample.read_rate),
                write_rate: f64::from(sample.write_rate),
                run_time: now.saturating_sub(sample.process.start_time),
                ..(*sample.process).clone()
            })
            .collect();
        snapshot
    }
}

fn summary(snapshot: &Snapshot) -> Snapshot {
    Snapshot {
        processes: Vec::new(),
        cpu: snapshot.cpu,
        cores: snapshot.cores.clone(),
        memory_used: snapshot.memory_used,
        memory_total: snapshot.memory_total,
        swap_used: snapshot.swap_used,
        swap_total: snapshot.swap_total,
        disks: snapshot.disks.clone(),
        networks: snapshot.networks.clone(),
        gpus: snapshot.gpus.clone(),
        uptime: snapshot.uptime,
    }
}

#[derive(Default)]
pub struct Timeline {
    frames: VecDeque<Frame>,
    next_id: u64,
    /// Procesos de la última muestra, por PID y hora de inicio.
    known: HashMap<(u32, u64), Arc<ProcessInfo>>,
}

impl Timeline {
    pub fn record(&mut self, at: DateTime<Local>, snapshot: &Snapshot) {
        let mut known = HashMap::with_capacity(snapshot.processes.len());
        let samples = snapshot
            .processes
            .iter()
            .map(|process| {
                let key = (process.pid, process.start_time);
                let shared = self
                    .known
                    .remove(&key)
                    // Sin hora de inicio, un PID reutilizado solo se nota por el nombre.
                    .filter(|shared| shared.name == process.name)
                    .unwrap_or_else(|| Arc::new(process.clone()));
                known.insert(key, Arc::clone(&shared));
                Sample {
                    process: shared,
                    cpu: process.cpu,
                    gpu: process.gpu,
                    priority: process.priority,
                    memory: process.memory,
                    read_rate: process.read_rate as f32,
                    write_rate: process.write_rate as f32,
                }
            })
            .collect();
        self.known = known;
        self.frames.push_back(Frame {
            at,
            id: self.next_id,
            system: summary(snapshot),
            samples,
        });
        self.next_id += 1;
        while self.frames.len() > MAX_FRAMES
            || self
                .frames
                .front()
                .is_some_and(|frame| at - frame.at > KEEP)
        {
            self.frames.pop_front();
        }
    }

    pub fn frames(&self) -> &VecDeque<Frame> {
        &self.frames
    }

    pub fn latest(&self) -> Option<&Frame> {
        self.frames.back()
    }

    /// El momento pedido o, si ya se borró, el más antiguo que queda.
    pub fn frame(&self, id: u64) -> Option<&Frame> {
        let first = self.frames.front()?.id;
        self.frames.get(id.saturating_sub(first) as usize)
    }

    /// El último momento que no es posterior a `at`, o el primero de todos.
    pub fn at(&self, at: DateTime<Local>) -> Option<&Frame> {
        let after = self.frames.partition_point(|frame| frame.at <= at);
        self.frames.get(after.saturating_sub(1))
    }

    /// Desde `id`, avanza o retrocede ese tiempo. `None` si llega al presente.
    pub fn step(&self, id: u64, by: TimeDelta) -> Option<&Frame> {
        let current = self.frame(id)?;
        let mut target = self.at(current.at + by)?;
        // Con muestras espaciadas, un paso corto no saldría del mismo momento.
        if target.id == current.id {
            let id = if by < TimeDelta::zero() {
                current.id.saturating_sub(1)
            } else {
                current.id + 1
            };
            target = self.frame(id)?;
        }
        (target.id != self.latest()?.id).then_some(target)
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn snapshot(cpu: f32) -> Snapshot {
        Snapshot {
            cpu,
            processes: vec![ProcessInfo {
                pid: 7,
                name: "app.exe".into(),
                cpu,
                memory: 1000,
                start_time: 50,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn recorded(seconds: i64) -> (Timeline, DateTime<Local>) {
        let start = DateTime::from_timestamp(100_000, 0).unwrap().into();
        let mut timeline = Timeline::default();
        for second in 0..seconds {
            timeline.record(start + TimeDelta::seconds(second), &snapshot(second as f32));
        }
        (timeline, start)
    }

    #[test]
    fn rebuilds_a_past_moment() {
        let (timeline, start) = recorded(100);
        let frame = timeline.at(start + TimeDelta::seconds(42)).unwrap();
        let past = frame.snapshot();
        assert_eq!((past.cpu, past.processes[0].cpu), (42.0, 42.0));
        assert_eq!(past.processes[0].name, "app.exe");
        assert_eq!(past.processes[0].run_time, 100_042 - 50);
        // Los datos fijos se guardan una sola vez.
        assert_eq!(Arc::strong_count(&frame.samples[0].process), 101);
    }

    #[test]
    fn steps_until_the_edges() {
        let (timeline, _) = recorded(100);
        let step = |id, seconds| {
            timeline
                .step(id, TimeDelta::seconds(seconds))
                .map(|frame| frame.id)
        };
        assert_eq!(step(50, -5), Some(45));
        assert_eq!(step(2, -60), Some(0));
        assert_eq!(step(0, -5), Some(0));
        assert_eq!(step(50, 5), Some(55));
        assert_eq!(step(98, 5), None);
        assert!(Timeline::default().step(0, KEEP).is_none());
    }

    #[test]
    fn forgets_what_is_too_old() {
        let (timeline, _) = recorded(2000);
        assert_eq!(timeline.frames().len(), 1801);
        // Un momento ya borrado lleva al más antiguo.
        assert_eq!(timeline.frame(3).unwrap().id, 199);
    }
}
