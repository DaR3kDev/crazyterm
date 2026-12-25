//! Sección Qué pasó: la grabación de un vistazo y lo que ocurrió, explicado.

use std::collections::VecDeque;

use chrono::TimeDelta;
use crossterm::event::KeyCode;
use ratatui::{prelude::*, widgets::*};

use crate::{
    activity::{
        insights::{Event, Insights, Kind, describe_span},
        recording::{
            compare::{Comparison, compare},
            timeline::Timeline,
        },
    },
    settings::theme::Look,
    system::{
        format::{format_bytes, percent},
        model::{AppUsage, usage_by_app},
    },
    ui::widgets::{self, Click, Column, ListState, gauge, graph, window},
};

#[derive(Default)]
pub struct StoryView {
    list: ListState,
    /// Sucesos en el orden en que se dibujaron por última vez, del más nuevo al más antiguo.
    ids: Vec<u64>,
    /// Suceso elegido. `None`: siempre el más reciente.
    selected: Option<u64>,
    comparing: Option<Comparing>,
}

/// Comparación abierta: el momento que se ve contra el de unos minutos antes.
struct Comparing {
    minutes: i64,
    list: ListState,
    /// El resultado y los momentos que compara, para no rehacerlo en cada fotograma.
    result: Option<((u64, u64), Comparison)>,
}

impl Comparing {
    fn new() -> Self {
        Self {
            minutes: 10,
            list: ListState::default(),
            result: None,
        }
    }

    fn update(&mut self, timeline: &Timeline, moment: Option<u64>) {
        let after = moment
            .and_then(|id| timeline.frame(id))
            .or(timeline.latest());
        let ids = after.and_then(|after| {
            let before = timeline.at(after.at - TimeDelta::minutes(self.minutes))?;
            Some((before.id, after.id))
        });
        if ids != self.result.as_ref().map(|(ids, _)| *ids) {
            let result = ids.and_then(|(before, after)| {
                Some(((before, after), compare(timeline, before, after)?))
            });
            self.result = result;
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect, look: &Look, now: bool) {
        let theme = &look.theme;
        let Some((_, comparison)) = &self.result else {
            return;
        };
        let (before, after) = (&comparison.before, &comparison.after);
        let title = Line::from(vec![
            " Comparar ".bold(),
            format!("{} ", before.at.format("%H:%M:%S")).fg(theme.accent2),
            "con ".fg(theme.muted),
            if now {
                "ahora ".fg(theme.accent2)
            } else {
                format!("{} ", after.at.format("%H:%M:%S")).fg(theme.accent2)
            },
        ]);
        let footer = format!(" {} apps siguen igual ", comparison.same);
        let footer = Line::from(footer.fg(theme.muted));
        let inner = window(frame, area, look, title, footer, true);
        let [summary, body] =
            Layout::vertical([Constraint::Length(3), Constraint::Min(0)]).areas(inner);
        let memory = after.memory.cast_signed() - before.memory.cast_signed();
        let span = after.at - before.at;
        let mut lines = vec![Line::from(vec![
            "CPU ".fg(theme.muted),
            format!("{:.0}% → {:.0}%", before.cpu, after.cpu).into(),
            "    Memoria ".fg(theme.muted),
            format!(
                "{} → {}",
                format_bytes(before.memory as f64),
                format_bytes(after.memory as f64)
            )
            .into(),
            " (".fg(theme.muted),
            memory_change(look, memory),
            ")".fg(theme.muted),
        ])];
        if span < TimeDelta::minutes(self.minutes) {
            let text = format!("La grabación solo llega a hace {}.", describe_span(span));
            lines.push(Line::from(text.fg(theme.yellow)));
        }
        frame.render_widget(Paragraph::new(lines), summary);

        let changes = &comparison.changes;
        let height = usize::from(body.height.saturating_sub(1));
        let range = self.list.window(changes.len(), height);
        let selected = self.list.selected - range.start;
        let rows = changes[range]
            .iter()
            .map(|change| {
                let cpu = |usage: &Option<AppUsage>| match usage {
                    Some(usage) => format!("{:.1}%", usage.cpu).into(),
                    None => "-".fg(theme.muted),
                };
                let memory = |usage: &Option<AppUsage>| match usage {
                    Some(usage) => format_bytes(usage.memory as f64).into(),
                    None => "-".fg(theme.muted),
                };
                vec![
                    change.name.as_str().into(),
                    match (&change.before, &change.after) {
                        (None, _) => "se abrió".fg(theme.accent),
                        (_, None) => "se cerró".fg(theme.muted),
                        _ => "".into(),
                    },
                    cpu(&change.before),
                    cpu(&change.after),
                    memory(&change.before),
                    memory(&change.after),
                    memory_change(look, change.memory()),
                ]
            })
            .collect();
        let columns = [
            Column::left("Programa", Constraint::Fill(1)),
            Column::left("", Constraint::Length(8)),
            Column::right("CPU antes", 9),
            Column::right("después", 7),
            Column::right("RAM antes", 9),
            Column::right("después", 9),
            Column::right("Cambio", 10),
        ];
        let empty = "Nada ha cambiado entre esos dos momentos";
        widgets::table(frame, body, look, &columns, rows, selected, empty);
    }
}

fn memory_change(look: &Look, change: i64) -> Span<'static> {
    let size = format_bytes(change.unsigned_abs() as f64);
    match change {
        0 => "=".fg(look.theme.muted),
        1.. => format!("+{size}").fg(look.theme.yellow),
        _ => format!("-{size}").fg(look.theme.green),
    }
}

impl StoryView {
    pub fn is_comparing(&self) -> bool {
        self.comparing.is_some()
    }

    /// La app elegida en la comparación.
    pub fn compared_app(&self) -> Option<&str> {
        let comparing = self.comparing.as_ref()?;
        let (_, comparison) = comparing.result.as_ref()?;
        let change = comparison.changes.get(comparing.list.selected)?;
        Some(&change.name)
    }

    pub fn on_key(&mut self, code: KeyCode) {
        if let Some(comparing) = &mut self.comparing {
            let count = comparing
                .result
                .as_ref()
                .map_or(0, |(_, c)| c.changes.len());
            match code {
                // Hacia la izquierda está el pasado, como en la grabación.
                KeyCode::Left => comparing.minutes = (comparing.minutes + 1).min(29),
                KeyCode::Right => comparing.minutes = (comparing.minutes - 1).max(1),
                KeyCode::Esc | KeyCode::Char('v') => self.comparing = None,
                _ => {
                    comparing.list.navigate(code, count);
                }
            }
            return;
        }
        if code == KeyCode::Char('v') {
            self.comparing = Some(Comparing::new());
            return;
        }
        if self.list.navigate(code, self.ids.len()) {
            self.selected = match self.list.selected {
                0 => None,
                index => self.ids.get(index).copied(),
            };
        }
    }

    pub fn current<'a>(&self, insights: &'a Insights) -> Option<&'a Event> {
        let id = self.ids.get(self.list.selected)?;
        insights.events().iter().find(|event| event.id == *id)
    }

    pub fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        look: &Look,
        timeline: &Timeline,
        insights: &Insights,
        moment: Option<u64>,
    ) {
        self.ids = insights
            .events()
            .iter()
            .rev()
            .map(|event| event.id)
            .collect();
        self.list.selected = self
            .selected
            .and_then(|id| self.ids.iter().position(|other| *other == id))
            .unwrap_or(if self.selected.is_some() {
                self.list.selected
            } else {
                0
            });

        let (gap_x, gap_y) = widgets::spacing(look);
        let [recording, body] = Layout::vertical([
            Constraint::Length(if area.height >= 16 { 7 } else { 0 }),
            Constraint::Min(4),
        ])
        .spacing(gap_y)
        .areas(area);
        if recording.height > 0 {
            draw_recording(frame, recording, look, timeline, insights, moment);
        }

        if let Some(comparing) = &mut self.comparing {
            comparing.update(timeline, moment);
            comparing.draw(frame, body, look, moment.is_none());
            return;
        }
        let [events, detail] = if body.width >= 150 {
            Layout::horizontal([Constraint::Fill(3), Constraint::Fill(2)])
                .spacing(gap_x)
                .areas(body)
        } else {
            Layout::vertical([Constraint::Min(4), Constraint::Length(12)])
                .spacing(gap_y)
                .areas(body)
        };
        self.draw_events(frame, events, look, insights);
        self.draw_detail(frame, detail, look, timeline, insights);
    }

    fn draw_events(&mut self, frame: &mut Frame, area: Rect, look: &Look, insights: &Insights) {
        let theme = &look.theme;
        let title = Line::from(vec![
            " Qué pasó ".bold(),
            format!("{} ", insights.events().len()).fg(theme.muted),
        ]);
        let left = insights.learning_left();
        let footer = if left > 0 {
            format!(" aprendiendo tus programas: {} min más ", (left + 59) / 60)
        } else {
            String::new()
        };
        let footer = Line::from(footer.fg(theme.muted));
        let inner = window(frame, area, look, title, footer, true);
        let range = self
            .list
            .window(self.ids.len(), usize::from(inner.height.saturating_sub(1)));
        let selected = self.list.selected - range.start;
        let rows = insights
            .events()
            .iter()
            .rev()
            .skip(range.start)
            .take(range.len())
            .map(|event| {
                let span = match event.end {
                    Some(end) if end > event.start => describe_span(end - event.start).into(),
                    Some(_) => "".into(),
                    None => "en curso".fg(theme.yellow),
                };
                vec![
                    event.start.format("%H:%M:%S").to_string().fg(theme.muted),
                    "●".fg(event_color(look, event.kind)),
                    event.text.as_str().into(),
                    span,
                ]
            })
            .collect();
        let columns = [
            Column::left("Hora", Constraint::Length(8)),
            Column::left("", Constraint::Length(1)),
            Column::left("Suceso", Constraint::Fill(1)),
            Column::right("Duró", 10),
        ];
        let empty = "Todo tranquilo por ahora";
        widgets::table(frame, inner, look, &columns, rows, selected, empty);
    }

    fn draw_detail(
        &self,
        frame: &mut Frame,
        area: Rect,
        look: &Look,
        timeline: &Timeline,
        insights: &Insights,
    ) {
        let theme = &look.theme;
        let title = Line::from(" Explicación ").bold();
        let inner = window(frame, area, look, title, Line::default(), false);
        let Some(event) = self.current(insights) else {
            let text = "Aquí se explican los picos de CPU, la memoria que no para de crecer y \
                        otras cosas que se salen de lo normal.";
            frame.render_widget(
                Paragraph::new(text.fg(theme.muted)).wrap(Wrap { trim: true }),
                inner,
            );
            return;
        };
        let mut lines = vec![
            Line::from(event.text.as_str().fg(event_color(look, event.kind)).bold()),
            Line::from(event.detail.as_str()),
            Line::default(),
        ];
        let recorded = timeline
            .frames()
            .front()
            .is_some_and(|first| first.at <= event.peak);
        if let Some(moment) = timeline.at(event.peak).filter(|_| recorded) {
            let memory = event.kind.about_memory();
            let mut apps = usage_by_app(&moment.snapshot().processes);
            if memory {
                apps.sort_by_key(|app| std::cmp::Reverse(app.memory));
            } else {
                apps.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
            }
            let measure = if memory { "memoria" } else { "CPU" };
            lines.push(Line::from(
                format!("Más {measure} a las {}", moment.at.format("%H:%M:%S")).fg(theme.muted),
            ));
            let total = moment.system.memory_total;
            for app in apps.iter().take(5) {
                let (share, value) = if memory {
                    (percent(app.memory, total), format_bytes(app.memory as f64))
                } else {
                    (app.cpu, format!("{:.1}%", app.cpu))
                };
                let mut line = gauge(12, share, look);
                line.push_span(format!(" {value:>9}  "));
                line.push_span(app.name.clone());
                lines.push(line);
            }
            lines.push(Line::default());
            lines.push(Line::from(vec![
                "Enter".fg(theme.accent).bold(),
                " volver a ese momento".fg(theme.muted),
            ]));
        } else {
            lines.push(Line::from(
                "Ese momento ya no está en la grabación.".fg(theme.muted),
            ));
        }
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
    }
}

pub fn event_color(look: &Look, kind: Kind) -> Color {
    match kind {
        Kind::MemoryFull => look.theme.red,
        Kind::Cpu | Kind::MemoryGrowth | Kind::Restarts => look.theme.yellow,
        Kind::NewProgram => look.theme.accent,
        Kind::Closed => look.theme.green,
    }
}

fn draw_recording(
    frame: &mut Frame,
    area: Rect,
    look: &Look,
    timeline: &Timeline,
    insights: &Insights,
    moment: Option<u64>,
) {
    let muted = look.theme.muted;
    let span = match (timeline.frames().front(), timeline.latest()) {
        (Some(first), Some(last)) => format!("{} ", describe_span(last.at - first.at)),
        _ => String::new(),
    };
    let title = Line::from(vec![" Grabación de CPU ".bold(), span.fg(muted)]);
    let inner = window(frame, area, look, title, Line::default(), false);
    draw_strip(frame, inner, look, timeline, insights, moment);
}

/// Toda la grabación a lo ancho: la CPU arriba y, en la última fila, los sucesos y el cursor.
pub fn draw_strip(
    frame: &mut Frame,
    area: Rect,
    look: &Look,
    timeline: &Timeline,
    insights: &Insights,
    moment: Option<u64>,
) {
    let (Some(first), Some(last)) = (timeline.frames().front(), timeline.latest()) else {
        return;
    };
    if area.width < 2 || area.height < 2 {
        return;
    }
    widgets::clickable(area, Click::Recording(area));
    let columns = i64::from(area.width);
    let start = first.at;
    let length = (last.at - start).num_milliseconds().max(1);
    let column = |at: chrono::DateTime<chrono::Local>| -> u16 {
        let offset = (at - start).num_milliseconds();
        (offset * (columns - 1) / length).clamp(0, columns - 1) as u16
    };

    // El máximo de cada columna, para que ningún pico desaparezca al comprimir.
    let mut values: Vec<Option<f32>> = vec![None; usize::from(area.width)];
    for recorded in timeline.frames() {
        let value = &mut values[usize::from(column(recorded.at))];
        *value = Some(value.unwrap_or(0.0).max(recorded.system.cpu));
    }
    // Con pocas muestras quedan columnas vacías: repiten la anterior.
    let mut previous = 0.0;
    let mut newest_first = VecDeque::new();
    for value in values {
        previous = value.unwrap_or(previous);
        newest_first.push_front(f64::from(previous));
    }
    let [chart, marks] = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);
    graph(frame, chart, look, &newest_first, 100.0);

    let buffer = frame.buffer_mut();
    for event in insights.events().iter().filter(|event| event.peak >= start) {
        buffer[(marks.x + column(event.peak), marks.y)]
            .set_symbol("●")
            .set_fg(event_color(look, event.kind));
    }
    if let Some(moment) = moment.and_then(|id| timeline.frame(id)) {
        let x = area.x + column(moment.at);
        for y in chart.top()..chart.bottom() {
            buffer[(x, y)].set_symbol("│").set_fg(look.theme.text);
        }
        buffer[(x, marks.y)].set_symbol("▲").set_fg(look.theme.text);
    }
}
