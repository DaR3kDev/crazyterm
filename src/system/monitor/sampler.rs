//! Lee el sistema con cada muestra y actúa sobre los procesos.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use color_eyre::eyre::eyre;
use sysinfo::{
    Disks, Networks, Pid, Process, ProcessRefreshKind, ProcessesToUpdate, System, Uid, UpdateKind,
    Users,
};

use super::{KillOutcome, Target};
use crate::system::{
    hardware::gpu,
    model::{DiskInfo, HostInfo, NetworkInfo, ProcessInfo, Snapshot},
    programs::priority::{self, Priority},
};

pub(super) struct Sampler {
    system: System,
    disks: Disks,
    networks: Networks,
    gpus: gpu::Meter,
    users: Users,
    user_names: HashMap<Uid, Option<String>>,
    last_sample: Option<Instant>,
    /// Prioridad que tenía cada proceso antes de bajársela.
    priorities: HashMap<(u32, u64), Priority>,
}

impl Sampler {
    pub(super) fn new() -> color_eyre::Result<Self> {
        Ok(Self {
            system: System::new().map_err(|e| eyre!("no se pudo leer el sistema: {e:?}"))?,
            disks: Disks::new_with_refreshed_list()
                .map_err(|e| eyre!("no se pudieron leer los discos: {e:?}"))?,
            networks: Networks::new_with_refreshed_list()
                .map_err(|e| eyre!("no se pudo leer la red: {e:?}"))?,
            gpus: gpu::Meter::default(),
            users: Users::new_with_refreshed_list()
                .map_err(|e| eyre!("no se pudieron leer los usuarios: {e:?}"))?,
            user_names: HashMap::new(),
            last_sample: None,
            priorities: HashMap::new(),
        })
    }

    pub(super) fn host(&mut self) -> HostInfo {
        self.system.refresh_cpu_all();
        let cpu = self.system.cpus().first();
        HostInfo {
            name: System::host_name().unwrap_or_default(),
            os: System::long_os_version().unwrap_or_default(),
            kernel: System::kernel_version().unwrap_or_default(),
            cpu: cpu.map_or_else(String::new, |cpu| cpu.brand().trim().to_owned()),
            frequency_mhz: cpu.map_or(0, |cpu| cpu.frequency()),
            physical_cores: System::physical_core_count().ok(),
        }
    }

    pub(super) fn sample(&mut self) -> Snapshot {
        self.disks.refresh(true);
        self.networks.refresh(true);
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .without_tasks()
                .with_cpu()
                .with_memory()
                .with_disk_usage()
                .with_user(UpdateKind::OnlyIfNotSet)
                .with_exe(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::OnlyIfNotSet),
        );

        let now = Instant::now();
        // En la primera muestra los contadores de E/S son el acumulado de toda la vida del proceso.
        let elapsed = self.last_sample.replace(now).map(|last| now - last);
        let core_count = self.system.cpus().len().max(1) as f32;

        let users = &self.users;
        let user_names = &mut self.user_names;
        let gpus = self.gpus.read();
        let pids = self.system.processes().keys();
        let gpu_usage = self.gpus.processes(pids.map(|pid| pid.as_u32()));
        let processes = self
            .system
            .processes()
            .values()
            // El PID 0 de Windows es el tiempo inactivo de la CPU, no un proceso real.
            .filter(|process| process.pid().as_u32() != 0)
            .map(|process| {
                let user = process.user_id().and_then(|uid| {
                    user_names
                        .entry(uid.clone())
                        .or_insert_with(|| {
                            users.get_user_by_id(uid).map(|user| user.name().to_owned())
                        })
                        .clone()
                });
                let pid = process.pid().as_u32();
                ProcessInfo {
                    gpu: gpu_usage.get(&pid).copied().unwrap_or(0.0),
                    priority: priority::read(pid).unwrap_or_default(),
                    ..describe(process, user, core_count, elapsed)
                }
            })
            .collect();

        let mut disks: Vec<_> = self
            .disks
            .iter()
            .map(|disk| {
                let usage = disk.usage();
                DiskInfo {
                    mount: disk.mount_point().display().to_string(),
                    name: disk.name().to_string_lossy().into_owned(),
                    file_system: disk.file_system().to_string_lossy().into_owned(),
                    total: disk.total_space(),
                    available: disk.available_space(),
                    read_rate: rate(usage.read_bytes, elapsed),
                    write_rate: rate(usage.written_bytes, elapsed),
                }
            })
            .collect();
        disks.sort_by(|a, b| a.mount.cmp(&b.mount));

        let mut networks: Vec<_> = self
            .networks
            .iter()
            .map(|(name, data)| NetworkInfo {
                name: name.to_string_lossy().into_owned(),
                down_rate: rate(data.received(), elapsed),
                up_rate: rate(data.transmitted(), elapsed),
                total_down: data.total_received(),
                total_up: data.total_transmitted(),
                link_speed: data.receive_link_speed(),
            })
            .collect();
        networks.sort_by(|a, b| a.name.cmp(&b.name));

        Snapshot {
            processes,
            disks,
            networks,
            gpus,
            swap_used: self.system.used_swap(),
            swap_total: self.system.total_swap(),
            cpu: self.system.global_cpu_usage(),
            cores: self.system.cpus().iter().map(|cpu| cpu.usage()).collect(),
            memory_used: self.system.used_memory(),
            memory_total: self.system.total_memory(),
            uptime: System::uptime().unwrap_or_default(),
        }
    }

    /// El proceso, si sigue siendo el mismo.
    fn find(&mut self, target: Target) -> Option<&Process> {
        let pid = Pid::from_u32(target.pid);
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing().without_tasks(),
        );
        let process = self.system.process(pid)?;
        (process.start_time() == target.start_time).then_some(process)
    }

    pub(super) fn kill(&mut self, target: Target) -> KillOutcome {
        match self.find(target) {
            Some(process) if process.kill() => KillOutcome::Killed,
            Some(_) => KillOutcome::Failed,
            None => KillOutcome::Gone,
        }
    }

    pub(super) fn set_priority(
        &mut self,
        name: &str,
        targets: &[Target],
        lower: bool,
    ) -> Result<String, String> {
        let (mut done, mut failed) = (0, 0);
        for &target in targets {
            if self.find(target).is_none() {
                continue;
            }
            let key = (target.pid, target.start_time);
            let current = priority::read(target.pid);
            let wanted = if lower {
                // Los que ya tienen poca se quedan como están.
                match current {
                    Some(current) if current > Priority::Low => Priority::Low,
                    Some(_) => continue,
                    None => {
                        failed += 1;
                        continue;
                    }
                }
            } else {
                match self.priorities.get(&key) {
                    Some(original) => *original,
                    // Se la bajó otra ventana, o una anterior.
                    None if current == Some(Priority::Low) => Priority::Normal,
                    None => continue,
                }
            };
            if !priority::set(target.pid, wanted) {
                failed += 1;
                continue;
            }
            done += 1;
            match current {
                Some(current) if lower => {
                    self.priorities.insert(key, current);
                }
                _ => {
                    self.priorities.remove(&key);
                }
            }
        }
        if failed > 0 {
            return Err(format!(
                "Windows no dejó cambiar la prioridad de {failed} procesos de {name}. Prueba a abrir la terminal como administrador"
            ));
        }
        Ok(match (done, lower) {
            (0, _) => format!("{name} ya estaba así"),
            (_, true) => format!(
                "{name} cede el paso a lo demás. Repite la tecla para devolverle su prioridad"
            ),
            (_, false) => format!("{name} vuelve a su prioridad de antes"),
        })
    }
}

fn rate(bytes: u64, elapsed: Option<Duration>) -> f64 {
    match elapsed {
        Some(elapsed) if !elapsed.is_zero() => bytes as f64 / elapsed.as_secs_f64(),
        _ => 0.0,
    }
}

fn describe(
    process: &Process,
    user: Option<String>,
    core_count: f32,
    elapsed: Option<Duration>,
) -> ProcessInfo {
    let io = process.disk_usage();
    ProcessInfo {
        pid: process.pid().as_u32(),
        parent: process.parent().map(Pid::as_u32),
        name: process.name().to_string_lossy().into_owned(),
        user,
        cpu: process.cpu_usage() / core_count,
        memory: process.memory(),
        read_rate: rate(io.read_bytes, elapsed),
        write_rate: rate(io.written_bytes, elapsed),
        gpu: 0.0,
        priority: Priority::default(),
        start_time: process.start_time(),
        run_time: process.run_time(),
        exe: process
            .exe()
            .map(|path| path.display().to_string())
            .filter(|path| !path.is_empty()),
        cmd: process
            .cmd()
            .iter()
            .map(|arg| arg.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" "),
    }
}
