//! Sección Sistema: ficha del equipo al estilo de fastfetch.

use ratatui::{prelude::*, widgets::*};

use crate::ui::widgets::field;
use crate::{
    settings::theme::Look,
    system::{
        format::{format_bytes, format_duration, percent},
        model::{HostInfo, Snapshot},
    },
    ui::widgets::{self, gauge, window},
};

const LOGO_WIDTH: u16 = 30;

fn logo(look: &Look) -> Vec<Line<'static>> {
    let row =
        |position: f32| Line::from(format!("{0}  {0}", "█".repeat(13))).fg(look.gradient(position));
    let mut lines: Vec<_> = (0..13).map(|i| row(i as f32 / 12.0)).collect();
    lines[6] = Line::default();
    lines
}

pub fn draw(frame: &mut Frame, area: Rect, look: &Look, snapshot: &Snapshot, host: &HostInfo) {
    let theme = &look.theme;
    let disks_height = (snapshot.disks.len() as u16 + 2).min(area.height / 3);
    let [about, disks] = Layout::vertical([Constraint::Min(5), Constraint::Length(disks_height)])
        .spacing(widgets::spacing(look).1)
        .areas(area);

    let title = Line::from(" Sistema ").bold();
    let inner = window(frame, about, look, title, Line::default(), true);
    let mut info = inner;
    if inner.width >= 80 {
        let [logo_area, rest] =
            Layout::horizontal([Constraint::Length(LOGO_WIDTH), Constraint::Min(0)])
                .spacing(3)
                .areas(inner);
        frame.render_widget(Paragraph::new(logo(look)), logo_area);
        info = rest;
    }
    let user = std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default();
    let heading = format!("{user}@{}", host.name);
    let rule = "─".repeat(heading.chars().count());
    let physical = host
        .physical_cores
        .map_or_else(String::new, |cores| format!("{cores} físicos · "));
    let swatches: Line = [
        theme.accent,
        theme.accent2,
        theme.green,
        theme.yellow,
        theme.red,
        theme.text,
        theme.muted,
        theme.border,
    ]
    .iter()
    .map(|&color| "███".fg(color))
    .collect();
    let lines = vec![
        Line::from(heading.fg(theme.accent).bold()),
        Line::from(rule.fg(theme.border)),
        field(look, "Sistema", host.os.clone()),
        field(look, "Versión", host.kernel.clone()),
        field(look, "Encendido", format_duration(snapshot.uptime)),
        field(look, "CPU", host.cpu.clone()),
        field(
            look,
            "Núcleos",
            format!("{physical}{} lógicos", snapshot.cores.len()),
        ),
        field(
            look,
            "Memoria",
            format!(
                "{} de {}",
                format_bytes(snapshot.memory_used as f64),
                format_bytes(snapshot.memory_total as f64)
            ),
        ),
        field(look, "Procesos", snapshot.processes.len().to_string()),
        field(
            look,
            "Tema",
            format!("{} · bordes {}", theme.name, look.border.label()),
        ),
        Line::default(),
        swatches,
    ];
    frame.render_widget(Paragraph::new(lines), info);

    let title = Line::from(" Discos ").bold();
    let inner = window(frame, disks, look, title, Line::default(), false);
    let lines: Vec<Line> = snapshot
        .disks
        .iter()
        .map(|disk| {
            let used = percent(disk.total.saturating_sub(disk.available), disk.total);
            let mut line = Line::from(format!("{:<6}", disk.mount).bold());
            line.extend(gauge(inner.width.saturating_sub(50).min(60), used, look));
            line.push_span(format!(" {used:>3.0}%  ").fg(look.load_color(used)));
            line.push_span(
                format!(
                    "{} libres de {}",
                    format_bytes(disk.available as f64),
                    format_bytes(disk.total as f64)
                )
                .fg(theme.muted),
            );
            line
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}
