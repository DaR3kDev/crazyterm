//! Lo que se le pide al equipo, con su confirmación.

use super::{Home, Input, Tone};
use crate::{
    settings::customize::Section,
    system::{
        care::{maintenance::Job, optimize::Fix},
        model::ProcessInfo,
        monitor::{Command, KillOutcome, Target},
        programs::{priority::Priority, services::ServiceAction},
    },
    ui::sections::{care::Progress, processes::SortBy},
};

/// Terminar cualquiera de estos procesos cierra la sesión o provoca un pantallazo azul.
const CRITICAL: [&str; 8] = [
    "system",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
];

impl Home {
    /// Los procesos de una app, en el momento que se esté viendo.
    pub(super) fn show_app(&mut self, name: String) {
        self.section = Section::Processes;
        self.processes.filter = name;
        self.processes.rebuild(&self.snapshot);
    }

    /// Baja la prioridad del proceso elegido y su grupo o, si ya está baja, se la devuelve.
    pub(super) fn change_priority(&mut self) {
        if self.moment.is_some() {
            let text = "Estás viendo el pasado. Pulsa 0 para volver a ahora";
            self.status = Some((text.into(), Tone::Warning));
            return;
        }
        let group = self.processes.group(&self.snapshot);
        let Some(process) = group.first() else {
            return;
        };
        if group.iter().any(|process| is_critical(&process.name)) {
            let text = "Es de Windows: cambiar su prioridad puede dejar lento todo el equipo";
            self.status = Some((text.into(), Tone::Warning));
            return;
        }
        let command = Command::Priority {
            name: process.name.clone(),
            targets: targets(&group),
            lower: process.priority > Priority::Low,
        };
        self.send(command);
    }

    pub(super) fn ask_kill(&mut self) {
        let group = self.processes.group(&self.snapshot);
        let Some(process) = group.first() else {
            return;
        };
        let warning = if group.iter().any(|process| is_critical(&process.name)) {
            Some("Incluye un proceso de Windows: puede cerrar o colgar el equipo.")
        } else if group.iter().any(|p| p.pid == std::process::id()) {
            Some("Incluye esta misma terminal: crazyterm también se cerrará.")
        } else {
            None
        };
        self.input = Input::ConfirmKill {
            name: process.name.clone(),
            targets: targets(&group),
            warning,
        };
    }

    pub(super) fn ask_service(&mut self, action: ServiceAction) {
        let Some(service) = self.services_view.current_service(&self.services) else {
            return;
        };
        let (name, description) = (service.name.clone(), service.description.clone());
        if action == ServiceAction::Start {
            // Iniciar no interrumpe nada, así que no pide confirmación.
            self.control_service(name, action);
        } else {
            self.input = Input::ConfirmService {
                name,
                description,
                action,
            };
        }
    }

    pub(super) fn control_service(&mut self, name: String, action: ServiceAction) {
        let doing = match action {
            ServiceAction::Start => "Iniciando",
            ServiceAction::Stop => "Deteniendo",
            ServiceAction::Restart => "Reiniciando",
        };
        self.status = Some((format!("{doing} {name}…"), Tone::Warning));
        self.send(Command::Service { name, action });
    }

    pub(super) fn toggle_startup(&mut self) {
        if let Some(item) = self.startup_view.current_startup(&self.startup) {
            self.send(Command::ToggleStartup(item.clone()));
        }
    }

    pub(super) fn ask_fix(&mut self) {
        let Some(fix) = self.optimize_view.current_fix(&self.checks()) else {
            let text = "Esto no se puede cambiar desde aquí: sigue los pasos";
            self.status = Some((text.into(), Tone::Warning));
            return;
        };
        match fix {
            Fix::ShowStartup => self.section = Section::Startup,
            Fix::ShowMemory | Fix::ShowCpu => {
                self.show(None);
                self.section = Section::Processes;
                let sort = if fix == Fix::ShowMemory {
                    SortBy::Memory
                } else {
                    SortBy::Cpu
                };
                self.processes.show_top(sort, &self.snapshot);
            }
            fix if fix.warning().is_some() => self.input = Input::ConfirmFix(fix),
            fix => self.send(Command::Apply(fix)),
        }
    }

    pub(super) fn ask_care(&mut self, mut jobs: Vec<Job>) {
        jobs.retain(|job| self.jobs.get(&job.shown_as()) != Some(&Progress::Running));
        if jobs.is_empty() {
            self.status = Some(("Ya está en marcha".into(), Tone::Warning));
        } else {
            self.input = Input::ConfirmCare(jobs);
        }
    }

    pub(super) fn start_care(&mut self, jobs: Vec<Job>) {
        self.jobs
            .extend(jobs.iter().map(|job| (job.shown_as(), Progress::Running)));
        self.send(Command::Maintain(jobs));
    }
}

fn is_critical(name: &str) -> bool {
    CRITICAL.contains(&name.to_lowercase().as_str())
}

fn targets(processes: &[&ProcessInfo]) -> Vec<Target> {
    let targets = processes.iter().map(|process| Target {
        pid: process.pid,
        start_time: process.start_time,
    });
    targets.collect()
}

pub(super) fn kill_status(outcomes: &[(u32, KillOutcome)]) -> (String, Tone) {
    if let [(pid, outcome)] = outcomes {
        return match outcome {
            KillOutcome::Killed => (format!("PID {pid} finalizado"), Tone::Good),
            KillOutcome::Gone => (format!("El PID {pid} ya había terminado"), Tone::Warning),
            KillOutcome::Failed => (
                format!(
                    "No se pudo finalizar el PID {pid}. Prueba a abrir la terminal como administrador"
                ),
                Tone::Bad,
            ),
        };
    }
    let failed = outcomes
        .iter()
        .filter(|(_, outcome)| *outcome == KillOutcome::Failed)
        .count();
    let total = outcomes.len();
    if failed == 0 {
        // Los que ya no estaban cayeron junto con su padre.
        (format!("Grupo finalizado: {total} procesos"), Tone::Good)
    } else {
        (
            format!(
                "No se pudieron finalizar {failed} de {total} procesos. Prueba a abrir la terminal como administrador"
            ),
            Tone::Bad,
        )
    }
}
