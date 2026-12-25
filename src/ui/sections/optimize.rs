//! Sección Optimizar: qué frena el equipo, por qué y qué se puede hacer.

use crossterm::event::KeyCode;
use ratatui::{prelude::*, widgets::*};

use super::health::color;
use crate::{
    settings::theme::Look,
    system::{
        care::optimize::{Check, Fix},
        hardware::health::State,
    },
    ui::widgets::{self, Column, ListState, window},
};

#[derive(Default)]
pub struct OptimizeView {
    list: ListState,
    len: usize,
    /// Revisión elegida, por nombre: el orden cambia según lo que pasa. `None`: la primera.
    selected: Option<&'static str>,
    names: Vec<&'static str>,
}

impl OptimizeView {
    pub fn on_key(&mut self, code: KeyCode) {
        if self.list.navigate(code, self.len) {
            self.selected = self.names.get(self.list.selected).copied();
        }
    }

    pub fn current_fix(&self, checks: &[Check]) -> Option<Fix> {
        self.current(checks)?.fix
    }

    fn current<'a>(&self, checks: &'a [Check]) -> Option<&'a Check> {
        let chosen = checks
            .iter()
            .find(|check| Some(check.name) == self.selected);
        chosen.or(checks.first())
    }

    pub fn draw(&mut self, frame: &mut Frame, area: Rect, look: &Look, checks: &[Check]) {
        let theme = &look.theme;
        self.len = checks.len();
        self.names = checks.iter().map(|check| check.name).collect();
        let position = self
            .names
            .iter()
            .position(|name| Some(*name) == self.selected);
        self.list.selected = position.unwrap_or(0);

        let (gap_x, gap_y) = widgets::spacing(look);
        let [list, detail] = if area.width >= 110 {
            Layout::horizontal([Constraint::Fill(3), Constraint::Fill(2)])
                .spacing(gap_x)
                .areas(area)
        } else {
            Layout::vertical([Constraint::Min(4), Constraint::Length(12)])
                .spacing(gap_y)
                .areas(area)
        };

        let count = checks
            .iter()
            .filter(|check| check.state <= State::Tip)
            .count();
        let count = match count {
            0 => "nada que mejorar ".fg(theme.green),
            1 => "1 mejora posible ".fg(theme.accent2),
            _ => format!("{count} mejoras posibles ").fg(theme.accent2),
        };
        let title = Line::from(vec![" Optimizar ".bold(), count]);
        let inner = window(frame, list, look, title, Line::default(), true);
        let range = self
            .list
            .window(checks.len(), usize::from(inner.height.saturating_sub(1)));
        let selected = self.list.selected - range.start;
        let rows = checks[range]
            .iter()
            .map(|check| {
                vec![
                    check.state.symbol().fg(color(look, check.state)).bold(),
                    check.name.into(),
                    check.summary.as_str().into(),
                ]
            })
            .collect();
        let columns = [
            Column::left("", Constraint::Length(1)),
            Column::left("Revisión", Constraint::Length(20)),
            Column::left("Resultado", Constraint::Fill(1)),
        ];
        widgets::table(frame, inner, look, &columns, rows, selected, "Revisando…");

        let title = Line::from(" Qué hacer ").bold();
        let inner = window(frame, detail, look, title, Line::default(), false);
        let Some(check) = self.current(checks) else {
            return;
        };
        let mut lines = vec![
            Line::from(check.name.bold()),
            Line::from(check.summary.as_str().fg(color(look, check.state)).bold()),
            Line::default(),
            Line::from(check.advice.as_str()),
        ];
        if let Some(fix) = check.fix {
            lines.push(Line::default());
            lines.push(Line::from(vec![
                "Enter".fg(theme.accent).bold(),
                format!(" {}", fix.label()).into(),
            ]));
        }
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
    }
}
