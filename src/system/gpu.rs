//! Uso y sensores de las gráficas AMD, Intel y NVIDIA, por la misma vía que el Administrador de
//! tareas. Fuera de Windows no hay ninguna.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

/// Lo que mide la gráfica, si su controlador lo publica.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sensors {
    pub temperature: Option<f32>,
    pub fan_rpm: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GpuInfo {
    /// Distingue dos tarjetas iguales.
    pub id: u64,
    pub name: String,
    /// Porcentaje del motor más ocupado (3D, vídeo, copia…), como en el Administrador de tareas.
    pub usage: f32,
    /// Memoria propia de la tarjeta. Las integradas apenas tienen.
    pub memory_used: u64,
    pub memory_total: u64,
    /// Memoria RAM que usa la gráfica.
    pub shared_used: u64,
    pub shared_total: u64,
    pub sensors: Sensors,
}

/// Contadores de una gráfica en un instante.
#[cfg_attr(not(windows), allow(dead_code))]
struct Reading {
    /// `usage` queda a 0: solo se sabe comparando dos lecturas.
    info: GpuInfo,
    /// Tiempo total que ha trabajado cada motor, en unidades de 100 ns.
    engines: Vec<i64>,
}

/// Convierte los contadores acumulados en porcentajes.
#[derive(Default)]
pub struct Meter {
    last: HashMap<u64, (Instant, Vec<i64>)>,
    /// Lo mismo de cada proceso, con los motores de todas las gráficas seguidos.
    processes: HashMap<u32, (Instant, Vec<i64>)>,
}

impl Meter {
    pub fn read(&mut self) -> Vec<GpuInfo> {
        let readings = imp::read();
        self.measure(Instant::now(), readings)
    }

    /// Porcentaje del motor que más usa cada proceso. Se llama después de `read`.
    pub fn processes(&mut self, pids: impl Iterator<Item = u32>) -> HashMap<u32, f32> {
        let mut gpus: Vec<_> = self
            .last
            .iter()
            .map(|(id, (_, engines))| (*id, engines.len()))
            .collect();
        gpus.sort_unstable();
        let mut last = HashMap::new();
        let mut usage = HashMap::new();
        for pid in pids {
            let engines = imp::process_engines(pid, &gpus);
            if engines.is_empty() {
                continue;
            }
            let now = Instant::now();
            if let Some((at, before)) = self.processes.get(&pid) {
                usage.insert(pid, busiest(now - *at, &engines, before));
            }
            last.insert(pid, (now, engines));
        }
        self.processes = last;
        usage
    }

    fn measure(&mut self, now: Instant, readings: Vec<Reading>) -> Vec<GpuInfo> {
        let mut last = HashMap::new();
        let gpus = readings
            .into_iter()
            .map(|Reading { mut info, engines }| {
                if let Some((at, before)) = self.last.get(&info.id) {
                    info.usage = busiest(now.duration_since(*at), &engines, before);
                }
                last.insert(info.id, (now, engines));
                info
            })
            .collect();
        self.last = last;
        gpus
    }
}

/// Porcentaje de uso del motor que más trabajó entre dos lecturas.
fn busiest(elapsed: Duration, now: &[i64], before: &[i64]) -> f32 {
    let worked = now.iter().zip(before).map(|(now, before)| now - before);
    let elapsed = elapsed.as_secs_f64() * 1e7;
    if elapsed <= 0.0 {
        return 0.0;
    }
    // Las lecturas no son simultáneas: puede pasarse un poco de 100.
    (worked.max().unwrap_or(0) as f64 / elapsed * 100.0).clamp(0.0, 100.0) as f32
}

/// Nombre y sensores de cada gráfica.
pub fn sensors() -> Vec<(String, Sensors)> {
    let readings = imp::read().into_iter();
    readings
        .map(|gpu| (gpu.info.name, gpu.info.sensors))
        .collect()
}

#[cfg(not(windows))]
mod imp {
    pub fn read() -> Vec<super::Reading> {
        Vec::new()
    }

    pub fn process_engines(_pid: u32, _gpus: &[(u64, usize)]) -> Vec<i64> {
        Vec::new()
    }
}

#[cfg(windows)]
mod win32;
#[cfg(windows)]
use win32 as imp;

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use pretty_assertions::assert_eq;

    use super::*;

    fn reading(id: u64, engines: &[i64]) -> Reading {
        Reading {
            info: GpuInfo {
                id,
                ..GpuInfo::default()
            },
            engines: engines.to_vec(),
        }
    }

    #[test]
    fn usage_is_that_of_the_busiest_engine() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let first = meter.measure(start, vec![reading(1, &[500, 900])]);
        // Con una sola lectura todavía no se sabe.
        assert_eq!(first[0].usage, 0.0);

        // En un segundo hay 10 millones de unidades de 100 ns.
        let engines = [500 + 2_500_000, 900 + 6_000_000];
        let second = meter.measure(start + Duration::from_secs(1), vec![reading(1, &engines)]);
        assert_eq!(second[0].usage, 60.0);
    }

    #[test]
    fn odd_counters_stay_within_range() {
        let mut meter = Meter::default();
        let start = Instant::now();
        meter.measure(start, vec![reading(1, &[9_000_000]), reading(2, &[0])]);
        let later = start + Duration::from_secs(1);
        // La primera se reinició y la segunda se pasa; la tercera acaba de conectarse.
        let now = vec![
            reading(1, &[0]),
            reading(2, &[11_000_000]),
            reading(3, &[5]),
        ];
        let usage: Vec<_> = meter
            .measure(later, now)
            .iter()
            .map(|gpu| gpu.usage)
            .collect();
        assert_eq!(usage, [0.0, 100.0, 0.0]);
    }
}
