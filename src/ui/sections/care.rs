//! Sección Mantenimiento: qué toca, qué puede hacer crazyterm y qué hay que hacer a mano.

use std::collections::BTreeMap;

use crossterm::event::KeyCode;
use ratatui::{prelude::*, widgets::*};

use super::health::{color, life_bar, life_color};
use crate::{
    settings::theme::Look,
    system::{
        care::maintenance::{Finding, Job, TASKS, Task},
        hardware::health::{Component, Life, State},
    },
    ui::widgets::{self, Column, ListState, window},
};

#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    Running,
    Done(Result<Finding, String>),
}

pub type Jobs = BTreeMap<Job, Progress>;

/// La primera fila hace todas las tareas automáticas; detrás va una por tarea.
#[derive(Default)]
pub struct CareView {
    list: ListState,
}

impl CareView {
    pub fn on_key(&mut self, code: KeyCode) {
        self.list.navigate(code, TASKS.len() + 1);
    }

    /// `None` en la fila que las hace todas.
    pub fn task(&self) -> Option<&'static Task> {
        TASKS.get(self.list.selected.checked_sub(1)?)
    }

    /// `components`: el estado de cada tarea, en el orden de `TASKS`. `damaged`: si Windows tiene
    /// archivos que reparar.
    pub fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        look: &Look,
        components: &[Component],
        jobs: &Jobs,
        damaged: bool,
    ) {
        let theme = &look.theme;
        let (gap_x, gap_y) = widgets::spacing(look);
        let [list, detail] = if area.width >= 110 {
            Layout::horizontal([Constraint::Fill(3), Constraint::Fill(2)])
                .spacing(gap_x)
                .areas(area)
        } else {
            Layout::vertical([Constraint::Min(4), Constraint::Length(14)])
                .spacing(gap_y)
                .areas(area)
        };

        let good = components.iter().filter(|c| c.state == State::Good).count();
        let count = format!("{good} de {} al día ", components.len());
        let running = jobs
            .values()
            .filter(|job| **job == Progress::Running)
            .count();
        let count = match running {
            0 if good == components.len() => count.fg(theme.green),
            0 => count.fg(theme.accent2),
            1 => "1 tarea en marcha ".fg(theme.accent),
            _ => format!("{running} tareas en marcha ").fg(theme.accent),
        };
        let title = Line::from(vec![" Mantenimiento ".bold(), count]);
        let inner = window(frame, list, look, title, Line::default(), true);
        let range = self
            .list
            .window(TASKS.len() + 1, usize::from(inner.height.saturating_sub(1)));
        let selected = self.list.selected - range.start;
        let row = |index: usize| {
            let Some(index) = index.checked_sub(1) else {
                return vec![
                    "»".fg(theme.accent).bold(),
                    "Hacerlo todo ahora".bold(),
                    "crazyterm".fg(theme.muted),
                    "".into(),
                    "todas las tareas automáticas".into(),
                ];
            };
            let (task, component) = (&TASKS[index], &components[index]);
            let progress = task.job.and_then(|job| jobs.get(&job));
            let (symbol, tint, summary) = describe(look, component, progress);
            vec![
                symbol.fg(tint).bold(),
                task.name.into(),
                if task.job.is_some() {
                    "crazyterm"
                } else {
                    "a mano"
                }
                .fg(theme.muted),
                match component.life {
                    Some(Life::Left(left)) => format!("{left:.0}%").fg(life_color(look, left)),
                    _ => "-".fg(theme.muted),
                },
                summary.to_owned().into(),
            ]
        };
        let columns = [
            Column::left("", Constraint::Length(1)),
            Column::left("Tarea", Constraint::Length(22)),
            Column::left("Quién", Constraint::Length(9)),
            Column::right("Queda", 5),
            Column::left("Estado", Constraint::Fill(1)),
        ];
        let rows = range.map(row).collect();
        widgets::table(frame, inner, look, &columns, rows, selected, "");

        let title = Line::from(" Qué hacer ").bold();
        let inner = window(frame, detail, look, title, Line::default(), false);
        let keys = |keys: &[(&'static str, &'static str)]| -> Line<'static> {
            keys.iter()
                .flat_map(|(key, text)| [key.fg(theme.accent).bold(), text.fg(theme.muted)])
                .collect()
        };
        let mut lines = Vec::new();
        if let Some(task) = self.task() {
            let component = &components[self.list.selected - 1];
            let progress = task.job.and_then(|job| jobs.get(&job));
            let (_, tint, summary) = describe(look, component, progress);
            lines.extend([
                Line::from(task.name.bold()),
                Line::from(summary.to_owned().fg(tint).bold()),
                Line::default(),
                Line::from(component.advice.as_str()),
                Line::default(),
            ]);
            if let Some(Life::Left(left)) = component.life {
                let mut line = Line::from(format!("{:<18}", "Tiempo restante").fg(theme.muted));
                line.extend(life_bar(look, left));
                lines.push(line);
            }
            lines.extend(component.facts.iter().map(|(name, value)| {
                Line::from(vec![
                    format!("{name:<18}").fg(theme.muted),
                    value.as_str().into(),
                ])
            }));
            lines.push(Line::default());
            let enter = match (task.job, progress) {
                (Some(Job::Updates), Some(Progress::Done(Ok(finding)))) if !finding.fine => {
                    " abrir Windows Update"
                }
                (Some(Job::Windows), _) if damaged => " repararlo",
                (Some(_), _) => " hacerlo ahora",
                (None, _) => " ya está hecho",
            };
            lines.push(keys(&[("Enter", enter)]));
            lines.push(keys(&[
                ("- +", " cambiar la fecha un mes   "),
                ("Retroceso", " quitarla"),
            ]));
        } else {
            lines.push(Line::from("Mantenimiento completo".bold()));
            lines.push(Line::from(
                "crazyterm hace esto de una vez:".fg(theme.muted),
            ));
            lines.push(Line::default());
            let (automatic, manual): (Vec<_>, Vec<_>) =
                TASKS.iter().partition(|task| task.job.is_some());
            for task in automatic {
                lines.push(Line::from(vec!["» ".fg(theme.accent), task.name.into()]));
            }
            lines.push(Line::default());
            lines.push(Line::from("Y esto te toca a ti:".fg(theme.muted)));
            lines.push(Line::default());
            for task in manual {
                lines.push(Line::from(vec!["· ".fg(theme.muted), task.name.into()]));
            }
            lines.push(Line::default());
            lines.push(keys(&[("Enter", " empezar")]));
        }
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
    }
}

/// Lo que acaba de encontrar crazyterm dice más que la fecha.
fn describe<'a>(
    look: &Look,
    component: &'a Component,
    progress: Option<&'a Progress>,
) -> (&'static str, Color, &'a str) {
    let as_state = |state: State, text| (state.symbol(), color(look, state), text);
    match progress {
        Some(Progress::Running) => ("»", look.theme.accent, "En marcha…"),
        Some(Progress::Done(Ok(finding))) if finding.fine => {
            as_state(component.state, finding.text.as_str())
        }
        Some(Progress::Done(Ok(finding))) => as_state(State::Watch, finding.text.as_str()),
        Some(Progress::Done(Err(error))) => as_state(State::Unknown, error.as_str()),
        None => as_state(component.state, component.summary.as_str()),
    }
}
