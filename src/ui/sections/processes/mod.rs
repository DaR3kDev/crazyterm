//! Sección Procesos: resumen, tabla y detalles.

use std::collections::HashSet;

use crossterm::event::KeyCode;
use ratatui::{prelude::*, widgets::*};

use super::performance::History;
use crate::{
    settings::{
        customize::{Choices, Item, ProcessColumn},
        theme::{Look, Theme},
    },
    system::{
        format::{format_bytes, format_duration, format_rate, percent},
        model::{ProcessInfo, Snapshot},
        programs::priority::Priority,
    },
    ui::widgets::{self, Column, ListState, field, graph, list_title, window},
};

mod columns;
mod tree;

pub use columns::SortBy;
use tree::{Totals, Tree, started_before};

/// Fila visible de la tabla.
struct Row {
    index: usize,
    depth: usize,
    /// `None` si no tiene hijos; si los tiene, si están a la vista.
    expanded: Option<bool>,
    totals: Totals,
}

pub struct ProcessesView {
    /// Filas ya filtradas y ordenadas.
    visible: Vec<Row>,
    /// Cuántos procesos cumplen el filtro, estén o no a la vista.
    matching: usize,
    pub tree: bool,
    relations: Tree,
    /// Ramas abiertas, por PID y hora de inicio.
    expanded: HashSet<(u32, u64)>,
    list: ListState,
    /// PID al que sigue la selección aunque cambie el orden. `None`: se queda en la primera fila.
    follow: Option<u32>,
    sort: SortBy,
    descending: bool,
    pub filter: String,
    pub details: bool,
    /// Columnas elegidas por el usuario, en su orden.
    pub columns: Vec<ProcessColumn>,
    /// Al mirar el pasado, los procesos que siguen abiertos ahora.
    pub alive: Option<HashSet<(u32, u64)>>,
}

impl Default for ProcessesView {
    fn default() -> Self {
        Self {
            visible: Vec::new(),
            matching: 0,
            tree: true,
            relations: Tree::default(),
            expanded: HashSet::new(),
            list: ListState::default(),
            follow: None,
            sort: SortBy::Cpu,
            descending: true,
            filter: String::new(),
            details: false,
            columns: Choices::default().visible(),
            alive: None,
        }
    }
}

impl ProcessesView {
    pub fn rebuild(&mut self, snapshot: &Snapshot) {
        let processes = &snapshot.processes;
        let needle = self.filter.to_lowercase();
        let hits: Vec<bool> = processes.iter().map(|p| matches(p, &needle)).collect();
        self.matching = hits.iter().filter(|&&hit| hit).count();
        self.relations = Tree::new(processes);
        self.visible = if self.tree {
            self.tree_rows(processes, &hits)
        } else {
            let totals: Vec<_> = processes.iter().map(Totals::of).collect();
            let mut indices: Vec<_> = (0..processes.len()).filter(|&i| hits[i]).collect();
            self.sort(&mut indices, processes, &totals);
            indices
                .into_iter()
                .map(|index| Row {
                    index,
                    depth: 0,
                    expanded: None,
                    totals: totals[index],
                })
                .collect()
        };

        // Las ramas de procesos que terminaron ya no hacen falta.
        if !processes.is_empty() {
            let alive: HashSet<_> = processes.iter().map(key).collect();
            self.expanded.retain(|key| alive.contains(key));
        }

        let last = self.visible.len().saturating_sub(1);
        self.list.selected = match self.follow {
            Some(pid) => self
                .position(processes, pid)
                .unwrap_or(self.list.selected.min(last)),
            None => 0,
        };
        if self.follow.is_some() {
            self.follow = self.current(snapshot).map(|process| process.pid);
        }
    }

    fn position(&self, processes: &[ProcessInfo], pid: u32) -> Option<usize> {
        self.visible
            .iter()
            .position(|row| processes[row.index].pid == pid)
    }

    fn sort(&self, indices: &mut [usize], processes: &[ProcessInfo], totals: &[Totals]) {
        indices.sort_by(|&a, &b| {
            let order = self
                .sort
                .compare((&processes[a], &totals[a]), (&processes[b], &totals[b]));
            let order = if self.descending {
                order.reverse()
            } else {
                order
            };
            order.then(processes[a].pid.cmp(&processes[b].pid))
        });
    }

    fn tree_rows(&self, processes: &[ProcessInfo], hits: &[bool]) -> Vec<Row> {
        let tree = &self.relations;
        // Los padres van antes que los hijos, así que al revés cada total ya está completo.
        let order: Vec<_> = tree
            .roots
            .iter()
            .flat_map(|&root| tree.group(root))
            .collect();
        let mut totals: Vec<_> = processes.iter().map(Totals::of).collect();
        let mut hit_below = vec![false; processes.len()];
        for &index in order.iter().rev() {
            for &child in &tree.children[index] {
                let below = totals[child];
                totals[index].add(below);
                hit_below[index] |= hits[child] || hit_below[child];
            }
        }

        let filtering = !self.filter.is_empty();
        let mut rows = Vec::new();
        let mut roots = tree.roots.clone();
        self.sort(&mut roots, processes, &totals);
        // Pila de (proceso, profundidad, si algún antepasado cumple el filtro).
        let mut stack: Vec<_> = roots.into_iter().rev().map(|i| (i, 0, false)).collect();
        while let Some((index, depth, inherited)) = stack.pop() {
            let shown = inherited || hits[index];
            if !shown && !hit_below[index] {
                continue;
            }
            // Al filtrar se abren las ramas que llevan hasta una coincidencia.
            let expanded =
                self.expanded.contains(&key(&processes[index])) || (filtering && hit_below[index]);
            let has_children = !tree.children[index].is_empty();
            rows.push(Row {
                index,
                depth,
                expanded: has_children.then_some(expanded),
                totals: totals[index],
            });
            if expanded {
                let mut children = tree.children[index].clone();
                self.sort(&mut children, processes, &totals);
                stack.extend(children.into_iter().rev().map(|i| (i, depth + 1, shown)));
            }
        }
        rows
    }

    pub fn current<'a>(&self, snapshot: &'a Snapshot) -> Option<&'a ProcessInfo> {
        let row = self.visible.get(self.list.selected)?;
        snapshot.processes.get(row.index)
    }

    /// El proceso elegido y sus descendientes; solo él si no se muestra el árbol.
    pub fn group<'a>(&self, snapshot: &'a Snapshot) -> Vec<&'a ProcessInfo> {
        let Some(row) = self.visible.get(self.list.selected) else {
            return Vec::new();
        };
        let indices = if self.tree {
            self.relations.group(row.index)
        } else {
            vec![row.index]
        };
        indices
            .into_iter()
            .map(|index| &snapshot.processes[index])
            .collect()
    }

    fn select(&mut self, index: usize, snapshot: &Snapshot) {
        self.list.selected = index;
        self.follow = self.current(snapshot).map(|process| process.pid);
    }

    fn expand(&mut self, snapshot: &Snapshot) {
        let Some(row) = self.visible.get(self.list.selected) else {
            return;
        };
        match row.expanded {
            Some(false) => {
                self.expanded.insert(key(&snapshot.processes[row.index]));
                self.select(self.list.selected, snapshot);
                self.rebuild(snapshot);
            }
            Some(true) => self.select(self.list.selected + 1, snapshot),
            None => {}
        }
    }

    /// Cierra la rama; si ya está cerrada, sube al padre.
    fn collapse(&mut self, snapshot: &Snapshot) {
        let selected = self.list.selected;
        let Some(row) = self.visible.get(selected) else {
            return;
        };
        if self.expanded.remove(&key(&snapshot.processes[row.index])) {
            self.select(selected, snapshot);
            self.rebuild(snapshot);
        } else if let Some(parent) = self.visible[..selected]
            .iter()
            .rposition(|other| other.depth < row.depth)
        {
            self.select(parent, snapshot);
        }
    }

    fn toggle_all(&mut self, snapshot: &Snapshot) {
        if self.expanded.is_empty() {
            self.expanded = snapshot
                .processes
                .iter()
                .zip(&self.relations.children)
                .filter(|(_, children)| !children.is_empty())
                .map(|(process, _)| key(process))
                .collect();
        } else {
            // La selección sube a la raíz de su rama, que es lo que seguirá a la vista.
            let root = self
                .visible
                .iter()
                .take(self.list.selected + 1)
                .rposition(|row| row.depth == 0);
            if let Some(root) = root.filter(|_| self.follow.is_some()) {
                self.select(root, snapshot);
            }
            self.expanded.clear();
        }
        self.rebuild(snapshot);
    }

    /// Pone arriba lo que más consume y lo deja elegido.
    pub fn show_top(&mut self, sort: SortBy, snapshot: &Snapshot) {
        self.sort = sort;
        self.descending = true;
        self.follow = None;
        self.filter.clear();
        self.rebuild(snapshot);
    }

    pub fn on_key(&mut self, code: KeyCode, snapshot: &Snapshot) {
        if let Some(sort) = SortBy::from_key(code) {
            self.descending = if self.sort == sort {
                !self.descending
            } else {
                sort.descending_by_default()
            };
            self.sort = sort;
            self.rebuild(snapshot);
            return;
        }
        match code {
            KeyCode::Enter => self.details = !self.details,
            KeyCode::Char('a') => {
                self.tree = !self.tree;
                self.rebuild(snapshot);
            }
            KeyCode::Char('o') if self.tree => self.toggle_all(snapshot),
            KeyCode::Right if self.tree => self.expand(snapshot),
            KeyCode::Left if self.tree => self.collapse(snapshot),
            code => {
                if self.list.navigate(code, self.visible.len()) {
                    self.follow = if self.list.selected == 0 {
                        None
                    } else {
                        self.current(snapshot).map(|process| process.pid)
                    };
                }
            }
        }
    }

    pub fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        look: &Look,
        snapshot: &Snapshot,
        history: &History,
        fullscreen: bool,
    ) {
        let (gap_x, gap_y) = widgets::spacing(look);
        let show_summary = !fullscreen && area.height >= 20;
        let [summary, body] = Layout::vertical([
            Constraint::Length(if show_summary { 5 } else { 0 }),
            Constraint::Min(4),
        ])
        .spacing(if show_summary { gap_y } else { 0 })
        .areas(area);
        if show_summary {
            draw_summary(frame, summary, look, snapshot, history);
        }

        if !self.details {
            self.draw_table(frame, body, look, snapshot);
            return;
        }
        // Con sitio de sobra, los detalles se colocan al lado, como en un gestor en mosaico.
        let [table, details] = if body.width >= 130 {
            Layout::horizontal([Constraint::Fill(3), Constraint::Fill(2)])
                .spacing(gap_x)
                .areas(body)
        } else {
            Layout::vertical([Constraint::Min(4), Constraint::Length(12)])
                .spacing(gap_y)
                .areas(body)
        };
        self.draw_table(frame, table, look, snapshot);
        self.draw_details(frame, details, look, snapshot);
    }

    fn draw_table(&mut self, frame: &mut Frame, area: Rect, look: &Look, snapshot: &Snapshot) {
        let theme = &look.theme;
        let title = list_title(
            look,
            if self.tree {
                "Procesos en árbol"
            } else {
                "Procesos"
            },
            self.matching,
            snapshot.processes.len(),
            &self.filter,
        );
        let inner = window(frame, area, look, title, Line::default(), true);

        let shown = ProcessColumn::fitting(&self.columns, inner.width);
        let columns: Vec<_> = shown
            .iter()
            .map(|&column| {
                let title = column.label();
                let base = match column {
                    ProcessColumn::Name | ProcessColumn::Path => {
                        Column::left(title, Constraint::Fill(1))
                    }
                    ProcessColumn::User => Column::left(title, Constraint::Length(column.width())),
                    _ => Column::right(title, column.width()),
                };
                Column {
                    key: column.sort().map(SortBy::key),
                    sorted: (column.sort() == Some(self.sort)).then_some(self.descending),
                    ..base
                }
            })
            .collect();

        // Solo se construyen las filas que caben: menos trabajo en cada fotograma.
        let range = self.list.window(
            self.visible.len(),
            usize::from(inner.height.saturating_sub(1)),
        );
        let selected = self.list.selected - range.start;
        let rows = self.visible[range]
            .iter()
            .map(|row| {
                let process = &snapshot.processes[row.index];
                let cell = |column: &ProcessColumn| self.cell(*column, process, row, theme);
                shown.iter().map(cell).collect()
            })
            .collect();
        let empty = if snapshot.processes.is_empty() {
            "Leyendo procesos…"
        } else {
            "Ningún proceso coincide con el filtro"
        };
        widgets::table(frame, inner, look, &columns, rows, selected, empty);
    }

    fn cell(
        &self,
        column: ProcessColumn,
        process: &ProcessInfo,
        row: &Row,
        theme: &Theme,
    ) -> Span<'static> {
        let totals = &row.totals;
        let muted = |text: &str| text.to_owned().fg(theme.muted);
        let readable = |text: String| {
            if totals.readable {
                Span::raw(text)
            } else {
                muted("-")
            }
        };
        let rate = |value: f64| {
            let text = readable(format_rate(value));
            if value < 1.0 {
                text.fg(theme.muted)
            } else {
                text
            }
        };
        match column {
            ProcessColumn::Pid => process.pid.to_string().fg(theme.muted),
            ProcessColumn::Name => self.name(process, row),
            ProcessColumn::User => muted(process.user.as_deref().unwrap_or("-")),
            ProcessColumn::Cpu => readable(format!("{:.1}%", totals.cpu)).fg(match totals.cpu {
                25.0.. => theme.red,
                5.0.. => theme.yellow,
                0.05.. => theme.text,
                _ => theme.muted,
            }),
            ProcessColumn::Gpu => match totals.gpu {
                25.0.. => format!("{:.1}%", totals.gpu).fg(theme.red),
                5.0.. => format!("{:.1}%", totals.gpu).fg(theme.yellow),
                0.05.. => format!("{:.1}%", totals.gpu).into(),
                _ => muted("-"),
            },
            ProcessColumn::Memory => readable(format_bytes(totals.memory as f64)),
            ProcessColumn::Io => rate(totals.io()),
            ProcessColumn::Read => rate(totals.read),
            ProcessColumn::Write => rate(totals.write),
            ProcessColumn::Uptime if process.is_readable() => {
                muted(&format_duration(process.run_time))
            }
            ProcessColumn::Uptime => muted("-"),
            ProcessColumn::Path => muted(process.exe.as_deref().unwrap_or("-")),
        }
    }

    fn name(&self, process: &ProcessInfo, row: &Row) -> Span<'static> {
        let name = if self.tree {
            tree_name(process, row)
        } else {
            process.name.clone()
        };
        // Una flecha marca a los que ceden el paso.
        let name = if process.priority == Priority::Low {
            format!("{name} ↓")
        } else {
            name
        };
        let closed = self
            .alive
            .as_ref()
            .is_some_and(|alive| !alive.contains(&key(process)));
        if closed {
            Span::raw(format!("{name} · ya cerrado")).italic()
        } else {
            name.into()
        }
    }

    fn draw_details(&self, frame: &mut Frame, area: Rect, look: &Look, snapshot: &Snapshot) {
        let title = Line::from(" Detalles ").bold();
        let inner = window(frame, area, look, title, Line::default(), false);
        let Some(process) = self.current(snapshot) else {
            return;
        };
        let parent = match process.parent {
            Some(pid) => {
                let name = snapshot
                    .processes
                    .iter()
                    .find(|other| other.pid == pid && started_before(other, process))
                    .map_or("ya terminó", |other| other.name.as_str());
                format!("{pid} ({name})")
            }
            None => "-".into(),
        };
        let run_time = if process.is_readable() {
            format_duration(process.run_time)
        } else {
            "- (sin permiso para leer sus datos)".into()
        };
        let command = Some(process.cmd.clone()).filter(|cmd| !cmd.is_empty());
        let mut lines = vec![
            Line::from(process.name.clone().fg(look.theme.accent).bold()),
            field(look, "PID", process.pid.to_string()),
            field(look, "Padre", parent),
            field(look, "Usuario", process.user.clone().unwrap_or("-".into())),
            field(look, "Activo", run_time),
            field(look, "Prioridad", process.priority.label().into()),
            field(
                look,
                "E/S",
                format!(
                    "lee {} · escribe {}",
                    format_rate(process.read_rate),
                    format_rate(process.write_rate)
                ),
            ),
            field(look, "Ruta", process.exe.clone().unwrap_or("-".into())),
            field(look, "Comando", command.unwrap_or("-".into())),
        ];
        let group = self.group(snapshot);
        if group.len() > 1 {
            let mut totals = Totals::default();
            for process in &group {
                totals.add(Totals::of(process));
            }
            let text = format!(
                "{} procesos · {:.1}% CPU · {}",
                totals.processes,
                totals.cpu,
                format_bytes(totals.memory as f64)
            );
            lines.insert(1, field(look, "Grupo", text));
        }
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
    }
}

/// Nombre con sangría, la flecha de la rama y cuántos procesos agrupa.
fn tree_name(process: &ProcessInfo, row: &Row) -> String {
    let indent = "  ".repeat(row.depth);
    match row.expanded {
        Some(expanded) => {
            let arrow = if expanded { '▾' } else { '▸' };
            format!(
                "{indent}{arrow} {} ({})",
                process.name, row.totals.processes
            )
        }
        None => format!("{indent}  {}", process.name),
    }
}

fn draw_summary(
    frame: &mut Frame,
    area: Rect,
    look: &Look,
    snapshot: &Snapshot,
    history: &History,
) {
    let [cpu, memory] = Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)])
        .spacing(widgets::spacing(look).0)
        .areas(area);
    let used = percent(snapshot.memory_used, snapshot.memory_total);
    let cores = format!(" {} núcleos ", snapshot.cores.len());
    let memory_text = format!(
        " {} de {} ",
        format_bytes(snapshot.memory_used as f64),
        format_bytes(snapshot.memory_total as f64)
    );
    for (area, name, key, usage, footer) in [
        (cpu, "CPU", "cpu", snapshot.cpu, cores),
        (memory, "Memoria", "memory", used, memory_text),
    ] {
        let title = Line::from(vec![
            format!(" {name} ").bold(),
            format!("{usage:.0}% ").fg(look.load_color(usage)),
        ]);
        let footer = Line::from(footer.fg(look.theme.muted));
        let inner = window(frame, area, look, title, footer, false);
        graph(frame, inner, look, history.get(key), 100.0);
    }
}

pub fn key(process: &ProcessInfo) -> (u32, u64) {
    (process.pid, process.start_time)
}

fn matches(process: &ProcessInfo, needle: &str) -> bool {
    needle.is_empty()
        || process.name.to_lowercase().contains(needle)
        || process.pid.to_string().contains(needle)
        || process
            .user
            .as_ref()
            .is_some_and(|user| user.to_lowercase().contains(needle))
}
