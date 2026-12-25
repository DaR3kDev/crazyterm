//! Secciones Inicio, Usuarios y Servicios.

use std::collections::BTreeMap;

use crossterm::event::KeyCode;
use ratatui::prelude::*;

use crate::ui::widgets::list_title;
use crate::{
    settings::theme::Look,
    system::{
        format::{format_bytes, format_rate},
        model::{ProcessInfo, Snapshot},
        programs::{
            services::{Service, ServiceState},
            startup::{self, Impact, Level, StartupItem},
        },
    },
    ui::widgets::{self, Column, ListState, window},
};

#[derive(Default)]
pub struct ListView {
    pub filter: String,
    list: ListState,
    /// Identificador de cada fila visible, tal como se dibujaron por última vez.
    keys: Vec<String>,
    /// Fila elegida, para no perderla cuando la lista cambia.
    selected: Option<String>,
}

struct Content<'a> {
    name: &'static str,
    columns: Vec<Column>,
    /// Identificador y celdas de cada fila.
    rows: Vec<(String, Vec<Span<'a>>)>,
    empty: &'static str,
    footer: &'static str,
}

/// Dos programas de inicio pueden llamarse igual si vienen de sitios distintos.
fn startup_key(item: &StartupItem) -> String {
    format!("{}/{}", item.origin, item.approval.value)
}

impl ListView {
    pub fn on_key(&mut self, code: KeyCode) {
        if self.list.navigate(code, self.keys.len()) {
            self.selected = self.keys.get(self.list.selected).cloned();
        }
    }

    /// Lo que el usuario tiene marcado en pantalla, aunque la lista haya cambiado desde entonces.
    fn current(&self) -> Option<&String> {
        self.keys.get(self.list.selected)
    }

    pub fn current_service<'a>(&self, services: &'a [Service]) -> Option<&'a Service> {
        let key = self.current()?;
        services.iter().find(|service| service.name == *key)
    }

    pub fn current_startup<'a>(&self, items: &'a [StartupItem]) -> Option<&'a StartupItem> {
        let key = self.current()?;
        items.iter().find(|item| startup_key(item) == *key)
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect, look: &Look, content: Content) {
        let total = content.rows.len();
        let needle = self.filter.to_lowercase();
        let mut rows = content.rows;
        if !needle.is_empty() {
            rows.retain(|(_, row)| {
                row.iter()
                    .any(|cell| cell.content.to_lowercase().contains(&needle))
            });
        }
        let (keys, mut rows): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
        self.keys = keys;
        if let Some(position) = self
            .selected
            .as_ref()
            .and_then(|selected| self.keys.iter().position(|key| key == selected))
        {
            self.list.selected = position;
        }
        let footer = Line::from(content.footer.fg(look.theme.muted));
        let title = list_title(look, content.name, rows.len(), total, &self.filter);
        let inner = window(frame, area, look, title, footer, true);
        let range = self
            .list
            .window(rows.len(), usize::from(inner.height.saturating_sub(1)));
        let selected = self.list.selected - range.start;
        let rows = rows.drain(range).collect();
        let empty = if total == 0 {
            content.empty
        } else {
            "Nada coincide con el filtro"
        };
        widgets::table(frame, inner, look, &content.columns, rows, selected, empty);
    }

    pub fn draw_startup(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        look: &Look,
        items: &[StartupItem],
        processes: &[ProcessInfo],
        impacts: &[Impact],
    ) {
        let theme = &look.theme;
        let weight = |item: &StartupItem| -> Span<'static> {
            if let Some(impact) = startup::impact(item, impacts) {
                let (level, color) = match impact.level() {
                    Level::High => ("Alto", theme.red),
                    Level::Medium => ("Medio", theme.yellow),
                    Level::Low => ("Bajo", theme.green),
                };
                let seconds = impact.cpu_ms as f64 / 1000.0;
                return format!("{level} · {seconds:.1} s CPU").fg(color);
            }
            match startup::delay(item, processes) {
                Some(seconds) => format!("abre a los {seconds} s").into(),
                None => "-".fg(theme.muted),
            }
        };
        let content = Content {
            name: "Inicio",
            footer: if impacts.is_empty() {
                " ver cuánto frena cada uno requiere administrador "
            } else {
                ""
            },
            columns: vec![
                Column::left("Nombre", Constraint::Fill(2)),
                Column::left("Estado", Constraint::Length(12)),
                Column::left("Al arrancar", Constraint::Length(18)),
                Column::left("Origen", Constraint::Length(20)),
                Column::left("Comando", Constraint::Fill(4)),
            ],
            rows: items
                .iter()
                .map(|item| {
                    let cells = vec![
                        item.name.as_str().into(),
                        if item.enabled {
                            "Activado".fg(theme.green)
                        } else {
                            "Desactivado".fg(theme.muted)
                        },
                        weight(item),
                        item.origin.into(),
                        item.command.as_str().fg(theme.muted),
                    ];
                    (startup_key(item), cells)
                })
                .collect(),
            empty: empty_text("No hay programas que arranquen con la sesión"),
        };
        self.draw(frame, area, look, content);
    }

    pub fn draw_services(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        look: &Look,
        services: &[Service],
    ) {
        let theme = &look.theme;
        let content = Content {
            name: "Servicios",
            footer: "",
            columns: vec![
                Column::left("Nombre", Constraint::Fill(2)),
                Column::right("PID", 7),
                Column::left("Estado", Constraint::Length(12)),
                Column::left("Descripción", Constraint::Fill(3)),
            ],
            rows: services
                .iter()
                .map(|service| {
                    let cells = vec![
                        service.name.as_str().into(),
                        service
                            .pid
                            .map_or("-".into(), |pid| pid.to_string())
                            .fg(theme.muted),
                        match service.state {
                            ServiceState::Running => "En ejecución".fg(theme.green),
                            ServiceState::Stopped => "Detenido".fg(theme.muted),
                            ServiceState::Paused => "En pausa".fg(theme.yellow),
                            ServiceState::Changing => "Cambiando".fg(theme.yellow),
                        },
                        service.description.as_str().into(),
                    ];
                    (service.name.clone(), cells)
                })
                .collect(),
            empty: empty_text("No se pudieron leer los servicios"),
        };
        self.draw(frame, area, look, content);
    }

    pub fn draw_users(&mut self, frame: &mut Frame, area: Rect, look: &Look, snapshot: &Snapshot) {
        let content = Content {
            name: "Usuarios",
            footer: "",
            columns: vec![
                Column::left("Usuario", Constraint::Fill(1)),
                Column::right("Procesos", 9),
                Column::right("CPU", 7),
                Column::right("Memoria", 10),
                Column::right("E/S", 11),
            ],
            rows: usage_by_user(snapshot)
                .into_iter()
                .map(|usage| {
                    let key = usage.name.unwrap_or_default().to_owned();
                    let cells = vec![
                        usage
                            .name
                            .map_or("Sin permiso para verlo".fg(look.theme.muted), Span::raw),
                        usage.processes.to_string().into(),
                        format!("{:.1}%", usage.cpu).fg(look.load_color(usage.cpu)),
                        format_bytes(usage.memory as f64).into(),
                        format_rate(usage.io).into(),
                    ];
                    (key, cells)
                })
                .collect(),
            empty: "Leyendo usuarios…",
        };
        self.draw(frame, area, look, content);
    }
}

fn empty_text(text: &'static str) -> &'static str {
    if cfg!(windows) {
        text
    } else {
        "Solo disponible en Windows"
    }
}

#[derive(Debug, Default, PartialEq)]
struct UserUsage<'a> {
    name: Option<&'a str>,
    processes: usize,
    cpu: f32,
    memory: u64,
    io: f64,
}

/// Consumo sumado por usuario, de más a menos memoria.
fn usage_by_user(snapshot: &Snapshot) -> Vec<UserUsage<'_>> {
    let mut users: BTreeMap<Option<&str>, UserUsage> = BTreeMap::new();
    for process in &snapshot.processes {
        let name = process.user.as_deref();
        let usage = users.entry(name).or_default();
        usage.name = name;
        usage.processes += 1;
        usage.cpu += process.cpu;
        usage.memory += process.memory;
        usage.io += process.io_rate();
    }
    let mut users: Vec<_> = users.into_values().collect();
    users.sort_by_key(|usage| std::cmp::Reverse(usage.memory));
    users
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::system::model::ProcessInfo;

    #[test]
    fn adds_up_usage_by_user() {
        let process = |user: Option<&str>, cpu, memory| ProcessInfo {
            user: user.map(Into::into),
            cpu,
            memory,
            ..Default::default()
        };
        let snapshot = Snapshot {
            processes: vec![
                process(None, 0.0, 0),
                process(Some("ana"), 1.0, 10),
                process(Some("luis"), 5.0, 50),
                process(Some("ana"), 2.0, 20),
            ],
            ..Default::default()
        };
        let users = usage_by_user(&snapshot);
        let names: Vec<_> = users.iter().map(|usage| usage.name).collect();
        assert_eq!(names, [Some("luis"), Some("ana"), None]);
        assert_eq!(
            (users[1].processes, users[1].cpu, users[1].memory),
            (2, 3.0, 30)
        );
    }
}
