//! Cuándo se hizo por última vez cada tarea de mantenimiento y cuándo vuelve a tocar.

use std::{collections::BTreeMap, fs, path::PathBuf, thread};

use chrono::{Local, Months, NaiveDate};

use crate::system::{
    care::optimize::{self, Fix},
    hardware::health::{Component, Group, Life, State},
};

/// Lo que puede hacer la propia aplicación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Job {
    Clean,
    Updates,
    Disks,
    Windows,
    /// Arregla lo que encontró `Windows`. No forma parte del mantenimiento completo.
    Repair,
}

impl Job {
    /// Lo que se le dice al usuario antes de empezar.
    pub fn plan(self) -> &'static str {
        match self {
            Self::Clean => "Borrar para siempre los temporales de hace más de 7 días",
            Self::Updates => "Buscar actualizaciones de Windows, sin instalarlas",
            Self::Disks => "Buscar errores en todas las unidades, sin reparar nada",
            Self::Windows => "Comprobar que los archivos de Windows están bien",
            Self::Repair => "Reparar los archivos de Windows con copias sanas de Microsoft",
        }
    }

    /// Tarea en la que se ve el resultado.
    pub fn shown_as(self) -> Self {
        match self {
            Self::Repair => Self::Windows,
            job => job,
        }
    }

    pub fn needs_admin(self) -> bool {
        matches!(self, Self::Disks | Self::Windows | Self::Repair)
    }
}

/// Lo que se encontró. Si no está bien, la tarea sigue pendiente.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub fine: bool,
    pub text: String,
}

pub struct Task {
    /// Nombre con el que se guarda. No debe cambiar entre versiones.
    id: &'static str,
    pub name: &'static str,
    /// Cada cuántos meses conviene repetirla.
    months: u32,
    steps: &'static str,
    /// `None` si hay que hacerla a mano.
    pub job: Option<Job>,
}

/// En el orden en que conviene hacerlas si se hacen todas juntas.
pub const TASKS: [Task; 7] = [
    Task {
        id: "backup",
        name: "Copia de seguridad",
        months: 1,
        steps: "Copia lo importante a un disco externo o a la nube, y abre algún archivo de la \
                copia para comprobar que funciona. Hazlo antes de tocar nada más.",
        job: None,
    },
    Task {
        id: "clean",
        name: "Archivos temporales",
        months: 1,
        steps: "Borra de tu carpeta temporal lo que las apps dejaron hace más de 7 días. Lo que \
                esté en uso se queda.",
        job: Some(Job::Clean),
    },
    Task {
        id: "updates",
        name: "Actualizaciones",
        months: 1,
        steps: "Pregunta a Windows Update si falta algo. Instalarlo lo decides tú. El controlador \
                de la gráfica conviene actualizarlo desde la web de su fabricante.",
        job: Some(Job::Updates),
    },
    Task {
        id: "disks",
        name: "Revisión de discos",
        months: 6,
        steps: "Busca errores en los archivos de todas las unidades. Solo analiza, y puedes seguir \
                trabajando. Windows pide permiso de administrador.",
        job: Some(Job::Disks),
    },
    Task {
        id: "windows",
        name: "Archivos de Windows",
        months: 3,
        steps: "Comprueba que los archivos del sistema no están dañados. Solo analiza, y puede \
                tardar varios minutos. Windows pide permiso de administrador.",
        job: Some(Job::Windows),
    },
    Task {
        id: "dust",
        name: "Polvo y ventiladores",
        months: 6,
        steps: "Apaga y desenchufa el equipo. Quita el polvo de filtros, ventiladores y disipadores \
                con aire comprimido, sujetando las aspas para que no giren. No abras la fuente de \
                alimentación.",
        job: None,
    },
    Task {
        id: "paste",
        name: "Pasta térmica",
        months: 36,
        steps: "Con el equipo desenchufado, retira el disipador del procesador, limpia la pasta vieja \
                con alcohol isopropílico, pon una gota del tamaño de un guisante y vuelve a montarlo \
                apretando en cruz. En un portátil es mejor llevarlo a un técnico.",
        job: None,
    },
];

/// Todo lo que se puede hacer de una vez.
pub fn all_jobs() -> Vec<Job> {
    TASKS.iter().filter_map(|task| task.job).collect()
}

/// Hace `jobs` y va contando el resultado de cada uno. Lo que necesita permiso se pide junto, al
/// principio, para que solo haya que aceptarlo una vez.
pub fn run(jobs: &[Job], report: impl Fn(Job, Result<Finding, String>) + Sync) {
    let (elevated, own): (Vec<Job>, Vec<Job>) = jobs.iter().partition(|job| job.needs_admin());
    thread::scope(|scope| {
        if !elevated.is_empty() {
            scope.spawn(|| {
                let code = imp::scan(&elevated);
                for job in &elevated {
                    report(
                        job.shown_as(),
                        code.clone().and_then(|code| explain(*job, code)),
                    );
                }
            });
        }
        for job in own {
            let result = match job {
                Job::Clean => {
                    optimize::apply(Fix::CleanTemporary).map(|text| Finding { fine: true, text })
                }
                _ => imp::pending_updates().map(|count| Finding {
                    fine: count == 0,
                    text: match count {
                        0 => "Windows está al día".into(),
                        1 => "Hay 1 actualización pendiente".into(),
                        _ => format!("Hay {count} actualizaciones pendientes"),
                    },
                }),
            };
            report(job, result);
        }
    });
}

/// Traduce el código de salida de `care.ps1`.
fn explain(job: Job, code: u32) -> Result<Finding, String> {
    let digits = code.checked_sub(100).filter(|digits| *digits < 100);
    let digits = digits.ok_or("La revisión se interrumpió")?;
    let (result, fine, wrong) = if job == Job::Disks {
        (
            digits / 10,
            "Sin errores en ninguna unidad",
            "Hay errores: haz una copia y ejecuta chkdsk /f en cada unidad, como administrador",
        )
    } else {
        (
            digits % 10,
            "Los archivos de Windows están bien",
            if job == Job::Repair {
                "Windows no pudo reparar todos los archivos"
            } else {
                "Hay archivos dañados: pulsa Enter para repararlos"
            },
        )
    };
    if (job, result) == (Job::Repair, 0) {
        return Ok(Finding {
            fine: true,
            text: "Windows quedó reparado: reinicia el equipo".into(),
        });
    }
    match result {
        0 | 1 => Ok(Finding {
            fine: result == 0,
            text: if result == 0 { fine } else { wrong }.into(),
        }),
        3 => Ok(Finding {
            fine: false,
            text: "Copias reparadas, pero quedan archivos en uso dañados: reinicia y repite".into(),
        }),
        _ if job == Job::Repair => {
            Err("No se pudo reparar: comprueba que tienes internet y repite".into())
        }
        _ => Err("Windows no pudo hacer la revisión".into()),
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Job;

    pub fn scan(_jobs: &[Job]) -> Result<u32, String> {
        Err("Solo disponible en Windows".into())
    }

    pub fn pending_updates() -> Result<usize, String> {
        Err("Solo disponible en Windows".into())
    }
}

#[cfg(windows)]
mod win32;
#[cfg(windows)]
use win32 as imp;

pub const GROUP: &str = "Mantenimiento";

/// Con las fechas de las tareas se guarda también cuándo se vieron daños en Windows.
const DAMAGED: &str = "windows-damaged";

#[derive(Default)]
pub struct Log {
    path: Option<PathBuf>,
    done: BTreeMap<String, NaiveDate>,
}

impl Log {
    pub fn load(path: PathBuf) -> Self {
        let done = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self {
            path: Some(path),
            done,
        }
    }

    fn save(&self) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        serde_json::to_string_pretty(&self.done)
            .map_err(|error| error.to_string())
            .and_then(|text| fs::write(path, text).map_err(|error| error.to_string()))
            .map_err(|error| format!("No se pudo guardar la fecha: {error}"))
    }

    /// Recuerda si Windows tiene archivos dañados, para ofrecer repararlos otro día.
    pub fn set_damaged(&mut self, damaged: bool) -> Result<(), String> {
        if damaged == self.is_damaged() {
            return Ok(());
        }
        if damaged {
            self.done.insert(DAMAGED.into(), today());
        } else {
            self.done.remove(DAMAGED);
        }
        self.save()
    }

    pub fn is_damaged(&self) -> bool {
        self.done.contains_key(DAMAGED)
    }

    pub fn mark(&mut self, task: &Task, date: NaiveDate) -> Result<(), String> {
        self.done.insert(task.id.into(), date);
        self.save()
    }

    pub fn forget(&mut self, task: &Task) -> Result<(), String> {
        self.done.remove(task.id);
        self.save()
    }

    /// Mueve la fecha un mes, para anotar algo que se hizo antes. Nunca llega al futuro.
    pub fn shift(&mut self, task: &Task, later: bool, today: NaiveDate) -> Result<(), String> {
        let current = self.done.get(task.id).copied().unwrap_or(today);
        let moved = if later {
            current.checked_add_months(Months::new(1))
        } else {
            current.checked_sub_months(Months::new(1))
        };
        self.mark(task, moved.unwrap_or(current).min(today))
    }

    /// `shutdowns`: si el equipo se ha apagado de golpe, algo que el calor puede causar.
    pub fn group(&self, today: NaiveDate, shutdowns: bool) -> Group {
        let tasks = TASKS.iter();
        Group {
            name: GROUP,
            components: tasks
                .map(|task| self.describe(task, today, shutdowns))
                .collect(),
        }
    }

    fn describe(&self, task: &Task, today: NaiveDate, shutdowns: bool) -> Component {
        let every = match task.months {
            1 => "cada mes".into(),
            months @ 24.. => format!("cada {} años, aproximadamente", months / 12),
            months => format!("cada {months} meses"),
        };
        let mut facts = vec![("Conviene", every)];
        let done = self.done.get(task.id).copied();
        let due = done.and_then(|done| done.checked_add_months(Months::new(task.months)));
        let (state, summary, life) = match done.zip(due) {
            None => (State::Tip, "Sin fecha anotada".to_owned(), None),
            Some((done, due)) => {
                facts.push(("Última vez", done.format("%d/%m/%Y").to_string()));
                facts.push(("Vuelve a tocar", due.format("%d/%m/%Y").to_string()));
                let left = (due - today).num_days();
                let total = (due - done).num_days().max(1);
                let percent = (left as f32 / total as f32 * 100.0).clamp(0.0, 100.0);
                if left > 0 {
                    let summary = format!("Al día, toca en {}", days(left));
                    (State::Good, summary, Some(Life::Left(percent)))
                } else {
                    let summary = match left {
                        0 => "Toca hoy".into(),
                        _ => format!("Tocaba hace {}", days(-left)),
                    };
                    (State::Watch, summary, Some(Life::Left(0.0)))
                }
            }
        };
        let (state, summary, life) = if task.job == Some(Job::Windows) && self.is_damaged() {
            (State::Watch, "Hay archivos dañados".to_owned(), None)
        } else {
            (state, summary, life)
        };
        let heat = shutdowns && matches!(task.id, "dust" | "paste") && state != State::Good;
        let advice = if heat {
            format!(
                "El equipo se ha apagado de golpe, y el calor es una de las causas posibles: \
                 empieza por aquí. {}",
                task.steps
            )
        } else {
            task.steps.into()
        };
        Component {
            name: task.name.into(),
            state,
            summary,
            facts,
            advice,
            life,
            replace: "",
        }
    }
}

fn days(count: i64) -> String {
    match count {
        1 => "1 día".into(),
        ..60 => format!("{count} días"),
        _ => format!("{} meses", count / 30),
    }
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

#[cfg(test)]
mod tests;
