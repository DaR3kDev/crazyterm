//! Sección Equipo: todas las piezas, cómo está cada una y qué hacer si algo va mal.

use crossterm::event::KeyCode;
use ratatui::{prelude::*, widgets::*};

use crate::{
    settings::theme::Look,
    system::hardware::health::{Component, Group, Life, State},
    ui::widgets::{self, Column, ListState, window},
};

/// Lo último que se supo. `None` mientras se hace la primera lectura.
pub type Report = Option<Result<Vec<Group>, String>>;

#[derive(Default)]
pub struct HealthView {
    list: ListState,
    len: usize,
    /// Si ya se enseñó algo: la primera vez se empieza por el peor componente.
    shown: bool,
}

impl HealthView {
    pub fn on_key(&mut self, code: KeyCode) {
        self.list.navigate(code, self.len);
    }

    pub fn draw(&mut self, frame: &mut Frame, area: Rect, look: &Look, report: &Report) {
        let theme = &look.theme;
        // Cada pieza con el nombre de su grupo, que solo se escribe en la primera.
        let parts: Vec<(&str, &Component)> = report
            .iter()
            .flatten()
            .flatten()
            .flat_map(|group| {
                let names = std::iter::once(group.name).chain(std::iter::repeat(""));
                names.zip(&group.components)
            })
            .collect();
        self.len = parts.len();
        if !self.shown && report.is_some() {
            self.shown = true;
            let worst = (0..parts.len()).min_by_key(|&index| parts[index].1.state);
            self.list.selected = worst.unwrap_or(0);
        }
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

        let problems = parts.iter().filter(|(_, c)| c.state.is_problem()).count();
        let count = match problems {
            _ if report.is_none() => "Revisando los componentes… ".fg(theme.muted),
            0 if parts.iter().any(|(_, c)| c.state == State::Unknown) => {
                "sin problemas en lo que se pudo leer ".fg(theme.muted)
            }
            0 => "sin problemas detectados ".fg(theme.green),
            1 => "1 necesita atención ".fg(theme.yellow),
            _ => format!("{problems} necesitan atención ").fg(theme.yellow),
        };
        let count = match report {
            Some(Err(error)) => format!("{error} ").fg(theme.red),
            _ => count,
        };
        let title = Line::from(vec![" Equipo ".bold(), count]);
        let footer = Line::from(" se revisa cada 5 minutos ".fg(theme.muted));
        let inner = window(frame, list, look, title, footer, true);
        let height = usize::from(inner.height.saturating_sub(1));
        let range = self.list.window(parts.len(), height);
        let selected = self.list.selected - range.start;
        let rows = parts[range]
            .iter()
            .map(|(group, component)| {
                let color = color(look, component.state);
                vec![
                    (*group).fg(theme.muted),
                    component.state.symbol().fg(color).bold(),
                    component.name.as_str().into(),
                    match component.life {
                        Some(Life::Left(left)) => format!("{left:.0}%").fg(life_color(look, left)),
                        Some(Life::NeedsAdmin) => "admin".fg(theme.muted),
                        _ => "-".fg(theme.muted),
                    },
                    component.summary.as_str().into(),
                ]
            })
            .collect();
        let columns = [
            Column::left("Tipo", Constraint::Length(10)),
            Column::left("", Constraint::Length(1)),
            Column::left("Componente", Constraint::Fill(1)),
            Column::right("Vida", 5),
            Column::left("Resumen", Constraint::Fill(1)),
        ];
        widgets::table(frame, inner, look, &columns, rows, selected, "Sin datos");

        let title = Line::from(" Detalle ").bold();
        let inner = window(frame, detail, look, title, Line::default(), false);
        let Some(component) = parts
            .get(self.list.selected)
            .map(|(_, component)| component)
        else {
            return;
        };
        let color = color(look, component.state);
        let mut lines = vec![
            Line::from(component.name.as_str().bold()),
            Line::from(vec![
                component.state.label().fg(color).bold(),
                format!(" · {}", component.summary).into(),
            ]),
            Line::default(),
            Line::from(component.advice.as_str()),
            Line::default(),
        ];
        if let Some(life) = component.life {
            let mut line = Line::from(format!("{:<18}", "Vida útil").fg(theme.muted));
            match life {
                Life::Left(left) => line.extend(life_bar(look, left)),
                Life::NeedsAdmin => line.push_span("requiere administrador"),
                Life::NotMeasured => line.push_span("ningún sensor la mide"),
            }
            lines.push(line);
        }
        if !component.replace.is_empty() {
            lines.push(Line::from(vec![
                format!("{:<18}", "Cuándo cambiarlo").fg(theme.muted),
                component.replace.into(),
            ]));
        }
        lines.extend(component.facts.iter().map(|(name, value)| {
            Line::from(vec![
                format!("{name:<18}").fg(theme.muted),
                value.as_str().into(),
            ])
        }));
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
    }
}

/// Al revés que en una carga: aquí lo malo es que quede poco.
pub fn life_color(look: &Look, left: f32) -> Color {
    match left {
        ..=10.0 => look.theme.red,
        ..=30.0 => look.theme.yellow,
        _ => look.theme.green,
    }
}

pub fn life_bar(look: &Look, left: f32) -> Vec<Span<'static>> {
    const WIDTH: usize = 20;
    let filled = (left / 100.0 * WIDTH as f32).round() as usize;
    vec![
        "━".repeat(filled).fg(life_color(look, left)),
        "━".repeat(WIDTH - filled.min(WIDTH)).fg(look.theme.border),
        format!(" {left:.0}%").into(),
    ]
}

pub fn color(look: &Look, state: State) -> Color {
    match state {
        State::Bad => look.theme.red,
        State::Watch => look.theme.yellow,
        State::Tip => look.theme.accent2,
        State::Good => look.theme.green,
        State::Unknown => look.theme.muted,
    }
}
