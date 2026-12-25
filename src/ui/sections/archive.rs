//! Sección Historial: qué consumió cada app y qué pasó en días anteriores.

use chrono::{DateTime, Datelike, Local, NaiveDate, TimeDelta};
use crossterm::event::KeyCode;
use ratatui::{prelude::*, widgets::*};

use super::story::event_color;
use crate::ui::widgets::list_title;
use crate::{
    activity::{
        archive::{AppTotal, Archive, Period, Status, Summary},
        insights::describe_span,
    },
    settings::theme::Look,
    system::format::format_bytes,
    ui::widgets::{self, Column, ListState, window},
};

const REFRESH: TimeDelta = TimeDelta::seconds(5);
const MONTHS: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum SortBy {
    #[default]
    Cpu,
    Memory,
    Io,
}

#[derive(Default)]
pub struct ArchiveView {
    pub filter: String,
    periods: Vec<Period>,
    period: usize,
    sort: SortBy,
    summary: Summary,
    /// Cuándo se calculó `summary`. `None` si ya no corresponde a lo elegido.
    read: Option<DateTime<Local>>,
    apps: ListState,
    events: ListState,
    /// Filas que pasan el filtro, para saber hasta dónde moverse.
    lengths: (usize, usize),
    on_events: bool,
}

impl ArchiveView {
    pub fn on_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Left | KeyCode::Right if !self.periods.is_empty() => {
                let count = self.periods.len();
                let step = if code == KeyCode::Right { 1 } else { count - 1 };
                self.period = (self.period + step) % count;
                self.read = None;
                self.apps = ListState::default();
                self.events = ListState::default();
            }
            KeyCode::Enter => self.on_events = !self.on_events,
            KeyCode::Char('c') => self.sort_by(SortBy::Cpu),
            KeyCode::Char('m') => self.sort_by(SortBy::Memory),
            KeyCode::Char('e') => self.sort_by(SortBy::Io),
            code if self.on_events => {
                self.events.navigate(code, self.lengths.1);
            }
            code => {
                self.apps.navigate(code, self.lengths.0);
            }
        }
    }

    fn sort_by(&mut self, sort: SortBy) {
        self.sort = sort;
        self.sort_apps();
    }

    fn sort_apps(&mut self) {
        let value = |app: &AppTotal| match self.sort {
            SortBy::Cpu => app.cpu,
            SortBy::Memory => app.memory,
            SortBy::Io => app.io,
        };
        self.summary
            .apps
            .sort_by(|a, b| value(b).total_cmp(&value(a)));
    }

    fn refresh(&mut self, archive: &mut Archive, now: DateTime<Local>) {
        if self.read.is_some_and(|read| now - read < REFRESH) {
            return;
        }
        self.read = Some(now);
        // Los días disponibles pueden cambiar; se conserva el elegido.
        let current = self.periods.get(self.period).copied();
        self.periods = archive.periods(now.date_naive());
        self.period = current
            .and_then(|current| self.periods.iter().position(|period| *period == current))
            .unwrap_or(0);
        self.summary = archive.summary(self.periods[self.period], now);
        self.sort_apps();
    }

    pub fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        look: &Look,
        archive: &mut Archive,
        now: DateTime<Local>,
    ) {
        self.refresh(archive, now);
        let gap = widgets::spacing(look).1;
        let [overview, apps, events] = Layout::vertical([
            Constraint::Length(if area.height >= 24 { 10 } else { 4 }),
            Constraint::Fill(3),
            Constraint::Fill(2),
        ])
        .spacing(gap)
        .areas(area);
        self.draw_overview(frame, overview, look, archive.status(), now.date_naive());
        self.draw_apps(frame, apps, look);
        self.draw_events(frame, events, look);
    }

    fn draw_overview(
        &self,
        frame: &mut Frame,
        area: Rect,
        look: &Look,
        status: Status,
        today: NaiveDate,
    ) {
        let theme = &look.theme;
        let (text, color) = match status {
            Status::Recording => (" guardando ", theme.muted),
            Status::OtherWindow => (" guarda otra ventana de crazyterm ", theme.muted),
            Status::Disabled => (" el historial está desactivado ", theme.yellow),
            Status::Failed => (" no se puede guardar: mira el registro ", theme.red),
        };
        let title = Line::from(" Historial ").bold();
        let inner = window(frame, area, look, title, Line::from(text.fg(color)), false);
        let [tabs, sentence, chart] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .areas(inner);

        let labels: Vec<String> = self
            .periods
            .iter()
            .map(|period| format!(" {} ", period_label(*period, today)))
            .collect();
        // Con muchos días, se ocultan los primeros hasta que quepa el elegido.
        let mut first = 0;
        let width = |from: usize| -> usize {
            let shown = labels.iter().take(self.period + 1).skip(from);
            shown.map(|label| label.chars().count() + 1).sum()
        };
        while first < self.period && width(first) > usize::from(tabs.width) {
            first += 1;
        }
        let line: Line = labels
            .iter()
            .enumerate()
            .skip(first)
            .flat_map(|(index, label)| {
                let label = if index == self.period {
                    label.clone().fg(theme.on_accent).bg(theme.accent).bold()
                } else {
                    label.clone().fg(theme.muted)
                };
                [label, " ".into()]
            })
            .collect();
        frame.render_widget(line, tabs);
        frame.render_widget(Line::from(self.sentence()), sentence);
        draw_bars(frame, chart, look, &self.summary.slots);
    }

    fn sentence(&self) -> String {
        let apps = &self.summary.apps;
        let top_cpu = apps.iter().max_by(|a, b| a.cpu.total_cmp(&b.cpu));
        // Cuenta también cuánto tiempo estuvo ocupándola.
        let weight = |app: &AppTotal| app.memory * app.open;
        let top_memory = apps.iter().max_by(|a, b| weight(a).total_cmp(&weight(b)));
        match (top_cpu, top_memory) {
            (Some(cpu), Some(memory)) => format!(
                "En {} grabados, lo que más CPU usó fue {}, y lo que más memoria, {}.",
                span(self.summary.recorded),
                cpu.name,
                memory.name
            ),
            _ => "Todavía no hay nada grabado en este periodo.".into(),
        }
    }

    fn draw_apps(&mut self, frame: &mut Frame, area: Rect, look: &Look) {
        let needle = self.filter.to_lowercase();
        let apps: Vec<_> = self
            .summary
            .apps
            .iter()
            .filter(|app| app.name.to_lowercase().contains(&needle))
            .collect();
        self.lengths.0 = apps.len();
        let total = self.summary.apps.len();
        let title = list_title(look, "Apps", apps.len(), total, &self.filter);
        let focused = !self.on_events;
        let inner = window(frame, area, look, title, Line::default(), focused);
        let sorted = |column: Column, sort: SortBy| Column {
            sorted: (self.sort == sort).then_some(true),
            ..column
        };
        let mut columns = vec![
            Column::left("App", Constraint::Fill(1)),
            sorted(Column::right("CPU media", 11), SortBy::Cpu),
            sorted(Column::right("Memoria", 10), SortBy::Memory),
        ];
        let wide = inner.width >= 88;
        if wide {
            columns.push(Column::right("Pico", 10));
            columns.push(Column::right("Abierta", 12));
            columns.push(sorted(Column::right("E/S total", 11), SortBy::Io));
        }
        let height = usize::from(inner.height.saturating_sub(1));
        let range = self.apps.window(apps.len(), height);
        let selected = focused.then_some(self.apps.selected - range.start);
        let rows = apps[range]
            .iter()
            .map(|app| {
                let mut cells = vec![
                    app.name.as_str().into(),
                    format!("{:.1}%", app.cpu).into(),
                    format_bytes(app.memory).into(),
                ];
                if wide {
                    cells.push(format_bytes(app.peak as f64).fg(look.theme.muted));
                    cells.push(span(app.open).fg(look.theme.muted));
                    cells.push(format_bytes(app.io).into());
                }
                cells
            })
            .collect();
        widgets::table(frame, inner, look, &columns, rows, selected, "Sin apps");
    }

    fn draw_events(&mut self, frame: &mut Frame, area: Rect, look: &Look) {
        let theme = &look.theme;
        let needle = self.filter.to_lowercase();
        let events: Vec<_> = self
            .summary
            .events
            .iter()
            .filter(|event| event.text.to_lowercase().contains(&needle))
            .collect();
        self.lengths.1 = events.len();
        let total = self.summary.events.len();
        let title = list_title(look, "Sucesos", events.len(), total, &self.filter);
        let inner = window(frame, area, look, title, Line::default(), self.on_events);

        let show_detail = self.on_events && inner.height >= 6 && !events.is_empty();
        let [list, detail] = Layout::vertical([
            Constraint::Min(0),
            Constraint::Length(if show_detail { 3 } else { 0 }),
        ])
        .areas(inner);
        let range = self
            .events
            .window(events.len(), usize::from(list.height.saturating_sub(1)));
        let selected = self.on_events.then_some(self.events.selected - range.start);
        let one_day = matches!(self.periods.get(self.period), Some(Period::Day(_)));
        let rows = events[range]
            .iter()
            .map(|event| {
                let time = event.start.format("%H:%M");
                let when = if one_day {
                    time.to_string()
                } else {
                    format!("{} {time}", short_date(event.start.date_naive()))
                };
                let lasted = match event.end {
                    Some(end) if end > event.start => describe_span(end - event.start),
                    _ => String::new(),
                };
                vec![
                    when.fg(theme.muted),
                    "●".fg(event_color(look, event.kind)),
                    event.text.as_str().into(),
                    lasted.into(),
                ]
            })
            .collect();
        let columns = [
            Column::left("Cuándo", Constraint::Length(if one_day { 6 } else { 12 })),
            Column::left("", Constraint::Length(1)),
            Column::left("Suceso", Constraint::Fill(1)),
            Column::right("Duró", 11),
        ];
        widgets::table(frame, list, look, &columns, rows, selected, "Sin sucesos");
        if show_detail && let Some(event) = events.get(self.events.selected) {
            let text = format!("{}. {}", event.text, event.detail);
            let text = Paragraph::new(text.fg(theme.muted)).wrap(Wrap { trim: true });
            frame.render_widget(text, detail);
        }
    }
}

fn span(seconds: f64) -> String {
    describe_span(TimeDelta::seconds(seconds.round() as i64))
}

fn short_date(date: NaiveDate) -> String {
    format!("{} {}", date.day(), MONTHS[date.month0() as usize])
}

fn period_label(period: Period, today: NaiveDate) -> String {
    match period {
        Period::Day(date) if date == today => "Hoy".into(),
        Period::Day(date) if Some(date) == today.pred_opt() => "Ayer".into(),
        Period::Day(date) => short_date(date),
        Period::Last(days) => format!("{days} días"),
    }
}

/// CPU media por hora o por día, con su etiqueta debajo.
fn draw_bars(frame: &mut Frame, area: Rect, look: &Look, slots: &[(String, Option<f64>)]) {
    const BARS: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
    let Some(width) = usize::from(area.width).checked_div(slots.len()) else {
        return;
    };
    if width < 3 || area.height < 2 {
        return;
    }
    let height = usize::from(area.height) - 1;
    // Las medias suelen ser bajas: la escala se ajusta, pero sin exagerar lo insignificante.
    let max = slots
        .iter()
        .filter_map(|(_, value)| *value)
        .fold(20.0, f64::max);
    for (index, (label, value)) in slots.iter().enumerate() {
        let x = area.x + (index * width) as u16;
        let label_area = Rect::new(x, area.bottom() - 1, width as u16 - 1, 1);
        let color = if value.is_some() {
            look.theme.text
        } else {
            look.theme.border
        };
        frame.render_widget(Line::from(label.as_str().fg(color)), label_area);
        let Some(value) = value else {
            continue;
        };
        let eighths = ((value / max * (height * 8) as f64).round() as usize).max(1);
        for row in 0..height {
            let fill = eighths.saturating_sub(row * 8).min(8);
            if fill == 0 {
                break;
            }
            let color = look.gradient(1.0 - (row + 1) as f32 / height as f32);
            let bar = BARS[fill - 1].repeat(width - 1);
            let y = area.bottom() - 2 - row as u16;
            frame.render_widget(
                Line::from(bar.fg(color)),
                Rect::new(x, y, width as u16 - 1, 1),
            );
        }
    }
}
