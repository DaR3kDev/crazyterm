//! Sección Red: qué programas se conectan, con quién y qué puertos tienen abiertos.

use std::{
    collections::{BTreeMap, HashMap},
    net::{IpAddr, SocketAddr},
};

use crossterm::event::KeyCode;
use ratatui::{prelude::*, widgets::*};

use crate::{
    settings::theme::Look,
    system::{
        format::format_rate,
        hardware::network::{Connection, Connections, Protocol, Scope, scope, service},
        model::NetworkInfo,
    },
    ui::widgets::{self, Column, ListState, window},
};

/// A partir de aquí, Windows reparte los puertos al azar: no dicen nada.
const RANDOM_PORTS: u16 = 49_152;

#[derive(Debug, Clone, PartialEq)]
pub enum Name {
    Searching,
    Found(String),
    Unknown,
}

/// Todo lo que hace un programa en la red, sumando sus procesos.
#[derive(Default)]
struct App<'a> {
    name: &'a str,
    /// Con otros equipos, y cuántas conexiones hay con cada uno.
    remotes: BTreeMap<SocketAddr, usize>,
    /// Puertos abiertos, y si se llega a ellos desde otros equipos.
    ports: BTreeMap<(Protocol, u16), bool>,
    down: f64,
    up: f64,
}

impl App<'_> {
    fn count(&self, wanted: Scope) -> usize {
        let remotes = self.remotes.iter();
        let wanted = remotes.filter(|(remote, _)| scope(remote.ip()) == wanted);
        wanted.map(|(_, count)| count).sum()
    }

    fn exposed(&self) -> usize {
        self.ports.values().filter(|exposed| **exposed).count()
    }
}

fn group(connections: &[Connection]) -> Vec<App<'_>> {
    let mut apps: HashMap<&str, App> = HashMap::new();
    for connection in connections {
        let app = apps.entry(&connection.app).or_default();
        app.name = &connection.app;
        app.down += connection.down.unwrap_or(0.0);
        app.up += connection.up.unwrap_or(0.0);
        match connection.remote {
            // Los programas también hablan consigo mismos: no sale del equipo.
            Some(remote) if scope(remote.ip()) == Scope::Own => {}
            Some(remote) => *app.remotes.entry(remote).or_default() += 1,
            None if connection.protocol == Protocol::Udp
                && connection.local.port() >= RANDOM_PORTS => {}
            None => {
                let key = (connection.protocol, connection.local.port());
                *app.ports.entry(key).or_default() |= scope(connection.local.ip()) != Scope::Own;
            }
        }
    }
    let mut apps: Vec<_> = apps
        .into_values()
        .filter(|app| !app.remotes.is_empty() || !app.ports.is_empty())
        .collect();
    apps.sort_by(|a, b| {
        let traffic = (b.down + b.up).total_cmp(&(a.down + a.up));
        let connections = || b.count(Scope::Internet).cmp(&a.count(Scope::Internet));
        let names = || a.name.to_lowercase().cmp(&b.name.to_lowercase());
        traffic.then_with(connections).then_with(names)
    });
    apps
}

#[derive(Default)]
pub struct NetworkView {
    pub filter: String,
    /// Nombres de las direcciones que el usuario ha pedido buscar.
    pub names: HashMap<IpAddr, Name>,
    list: ListState,
    keys: Vec<String>,
    selected: Option<String>,
}

impl NetworkView {
    pub fn on_key(&mut self, code: KeyCode) {
        if self.list.navigate(code, self.keys.len()) {
            self.selected = self.keys.get(self.list.selected).cloned();
        }
    }

    pub fn current(&self) -> Option<&String> {
        self.keys.get(self.list.selected)
    }

    /// Direcciones del programa elegido que aún no tienen nombre. Se marcan como buscadas.
    pub fn ask_names(&mut self, connections: &Connections) -> Vec<IpAddr> {
        let Some(current) = self.current().cloned() else {
            return Vec::new();
        };
        let mut wanted: Vec<_> = connections
            .all
            .iter()
            .filter(|connection| connection.app == current)
            .filter_map(|connection| Some(connection.remote?.ip()))
            .filter(|address| scope(*address) != Scope::Own && !self.names.contains_key(address))
            .collect();
        wanted.sort_unstable();
        wanted.dedup();
        for address in &wanted {
            self.names.insert(*address, Name::Searching);
        }
        wanted
    }

    fn matches(&self, app: &App, needle: &str) -> bool {
        let named = |address: IpAddr| match self.names.get(&address) {
            Some(Name::Found(name)) => name.to_lowercase().contains(needle),
            _ => false,
        };
        let mut remotes = app.remotes.keys();
        app.name.to_lowercase().contains(needle)
            || remotes.any(|r| r.to_string().contains(needle) || named(r.ip()))
            || app.ports.keys().any(|(_, port)| port.to_string() == needle)
    }

    pub fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        look: &Look,
        connections: &Connections,
        adapters: &[NetworkInfo],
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

        let mut apps = group(&connections.all);
        let total = apps.len();
        let needle = self.filter.to_lowercase();
        if !needle.is_empty() {
            apps.retain(|app| self.matches(app, &needle));
        }
        self.keys = apps.iter().map(|app| app.name.to_owned()).collect();
        let position = self.selected.as_ref().and_then(|selected| {
            let mut keys = self.keys.iter();
            keys.position(|key| key == selected)
        });
        if let Some(position) = position {
            self.list.selected = position;
        }

        let down: f64 = adapters.iter().map(|adapter| adapter.down_rate).sum();
        let up: f64 = adapters.iter().map(|adapter| adapter.up_rate).sum();
        let mut title = vec![" Red ".bold()];
        if needle.is_empty() {
            title.push(format!("↓ {} ↑ {} ", format_rate(down), format_rate(up)).fg(theme.muted));
        } else {
            title.push(format!("{} de {total} ", apps.len()).fg(theme.muted));
            title.push(format!("/{} ", self.filter).fg(theme.accent2));
        }
        let footer = if connections.measured {
            Line::default()
        } else {
            Line::from(" ver el tráfico por programa requiere administrador ".fg(theme.muted))
        };
        let inner = window(frame, list, look, Line::from(title), footer, true);
        let range = self
            .list
            .window(apps.len(), usize::from(inner.height.saturating_sub(1)));
        let selected = self.list.selected - range.start;
        let count = |count: usize| match count {
            0 => "-".fg(theme.muted),
            count => count.to_string().into(),
        };
        let rate = |value: f64| match value {
            _ if !connections.measured => "-".fg(theme.muted),
            ..1.0 => "0".fg(theme.muted),
            value => format_rate(value).into(),
        };
        let rows = apps[range]
            .iter()
            .map(|app| {
                vec![
                    app.name.into(),
                    count(app.count(Scope::Internet)),
                    count(app.count(Scope::Local)),
                    count(app.exposed()),
                    rate(app.down),
                    rate(app.up),
                ]
            })
            .collect();
        let columns = [
            Column::left("Programa", Constraint::Fill(1)),
            Column::right("Internet", 8),
            Column::right("Red local", 9),
            Column::right("Puertos", 7),
            Column::right("Bajada", 10),
            Column::right("Subida", 10),
        ];
        let empty = if total == 0 {
            "Sin conexiones"
        } else {
            "Nada coincide con el filtro"
        };
        widgets::table(frame, inner, look, &columns, rows, selected, empty);

        let title = Line::from(" Con quién habla ").bold();
        let inner = window(frame, detail, look, title, Line::default(), false);
        let Some(app) = apps.get(self.list.selected) else {
            return;
        };
        let mut lines = vec![Line::from(app.name.to_owned().bold()), Line::default()];
        for (remote, count) in &app.remotes {
            let mut line = Line::from(match self.names.get(&remote.ip()) {
                Some(Name::Found(name)) => name.clone().into(),
                _ => Span::raw(remote.ip().to_string()),
            });
            let port = remote.port();
            let port = service(port).map_or_else(|| format!("puerto {port}"), Into::into);
            line.push_span(format!("  {port}").fg(theme.muted));
            if *count > 1 {
                line.push_span(format!(" ×{count}").fg(theme.muted));
            }
            if scope(remote.ip()) == Scope::Local {
                line.push_span("  en tu red".fg(theme.accent2));
            }
            match self.names.get(&remote.ip()) {
                Some(Name::Searching) => line.push_span("  buscando…".fg(theme.accent)),
                Some(Name::Unknown) => line.push_span("  sin nombre".fg(theme.muted)),
                _ => {}
            }
            lines.push(line);
        }
        if app.remotes.is_empty() {
            lines.push(Line::from("Ahora no habla con nadie".fg(theme.muted)));
        }
        if !app.ports.is_empty() {
            lines.push(Line::default());
            lines.push(Line::from("Puertos abiertos".bold()));
            for ((protocol, port), exposed) in &app.ports {
                let mut line = Line::from(format!("{} {port}", protocol.label()));
                if let Some(service) = service(*port) {
                    line.push_span(format!("  {service}").fg(theme.muted));
                }
                line.push_span(if *exposed {
                    "  desde la red".fg(theme.yellow)
                } else {
                    "  solo este equipo".fg(theme.muted)
                });
                lines.push(line);
            }
            if app.exposed() > 0 {
                let text = "Otros equipos llegan si el firewall lo permite.";
                lines.push(Line::from(text.fg(theme.muted)));
            }
        }
        // Cada línea ocupa una fila, así que se sabe cuántas no caben.
        let room = usize::from(inner.height);
        if lines.len() > room && room > 0 {
            let hidden = lines.len() - room + 1;
            lines.truncate(room - 1);
            lines.push(Line::from(
                format!("… y {hidden} líneas más").fg(theme.muted),
            ));
        }
        frame.render_widget(Paragraph::new(lines), inner);
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn connection(app: &str, local: &str, remote: Option<&str>) -> Connection {
        Connection {
            app: app.into(),
            protocol: Protocol::Tcp,
            local: local.parse().unwrap(),
            remote: remote.map(|remote| remote.parse().unwrap()),
            down: None,
            up: None,
        }
    }

    #[test]
    fn adds_up_every_process_of_an_app() {
        let web = Some("8.8.8.8:443");
        let mut fast = connection("sync.exe", "10.0.0.2:4", web);
        fast.down = Some(100.0);
        let mut noise = connection("ruido.exe", "0.0.0.0:60000", None);
        noise.protocol = Protocol::Udp;
        let all = [
            connection("zen.exe", "10.0.0.2:1", web),
            connection("zen.exe", "10.0.0.2:2", web),
            connection("zen.exe", "10.0.0.2:3", Some("192.168.1.9:80")),
            connection("zen.exe", "127.0.0.1:9", Some("127.0.0.1:10")),
            connection("zen.exe", "127.0.0.1:10", None),
            connection("System", "0.0.0.0:445", None),
            // El mismo puerto por IPv6.
            connection("System", "[::]:445", None),
            noise,
            fast,
        ];
        let apps = group(&all);
        let summary: Vec<_> = apps
            .iter()
            .map(|app| {
                let (internet, local) = (app.count(Scope::Internet), app.count(Scope::Local));
                (app.name, internet, local, app.ports.len(), app.exposed())
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("sync.exe", 1, 0, 0, 0),
                ("zen.exe", 2, 1, 1, 0),
                ("System", 0, 0, 1, 1),
            ]
        );
    }
}
