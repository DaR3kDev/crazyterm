//! Sección Almacenamiento: qué carpetas y archivos ocupan más en cada disco.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

use crossterm::event::KeyCode;
use ratatui::{prelude::*, widgets::*};

use crate::{
    settings::theme::Look,
    system::{
        format::{format_bytes, percent},
        hardware::storage::{Scan, Tree, explain},
        model::DiskInfo,
    },
    ui::widgets::{self, Column, ListState, window},
};

const BIGGEST: usize = 200;

/// Lo que hay que hacer tras una tecla.
#[derive(Debug, Clone)]
pub enum Request {
    Scan(String, Arc<AtomicBool>),
    Reveal(PathBuf),
}

/// Lo que representa una fila.
#[derive(Debug, Clone, PartialEq)]
enum Entry {
    Folder(usize),
    /// Un archivo y la carpeta donde está.
    File(usize, String),
    /// Todos los archivos pequeños de la carpeta.
    Small,
}

struct Row {
    entry: Entry,
    name: String,
    size: u64,
    files: Option<u64>,
}

#[derive(Default)]
pub struct StorageView {
    scans: HashMap<String, Scan>,
    cancels: HashMap<String, Arc<AtomicBool>>,
    /// Disco abierto. `None`: la lista de discos.
    open: Option<String>,
    folder: usize,
    /// En vez de la carpeta, los archivos más grandes que contiene.
    flat: bool,
    list: ListState,
    rows: Vec<Row>,
}

impl StorageView {
    /// Si está dentro de un disco, donde las flechas suben y bajan de carpeta.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn on_scan(&mut self, disk: String, scan: Option<Scan>) {
        match scan {
            Some(scan) => {
                self.scans.insert(disk, scan);
            }
            None => {
                self.scans.remove(&disk);
            }
        }
    }

    fn tree(&self) -> Option<Arc<Tree>> {
        match self.scans.get(self.open.as_ref()?)? {
            Scan::Done(tree) => Some(Arc::clone(tree)),
            _ => None,
        }
    }

    fn enter(&mut self, folder: usize, selected: usize) {
        self.folder = folder;
        self.flat = false;
        self.list = ListState::default();
        self.list.selected = selected;
        self.rebuild();
    }

    fn rebuild(&mut self) {
        let Some(tree) = self.tree() else {
            self.rows.clear();
            return;
        };
        let file = |folder: usize, name: &str, label: String, size: u64| Row {
            entry: Entry::File(folder, name.to_owned()),
            name: label,
            size,
            files: None,
        };
        if self.flat {
            let base = tree.path(self.folder);
            let biggest = tree.biggest(self.folder, BIGGEST).into_iter();
            self.rows = biggest
                .map(|(folder, name, size)| {
                    let path = tree.path(folder).join(name);
                    let short = path.strip_prefix(&base).unwrap_or(&path);
                    file(folder, name, short.display().to_string(), size)
                })
                .collect();
            return;
        }
        let folder = &tree.folders[self.folder];
        let mut rows: Vec<_> = folder
            .children
            .iter()
            .map(|&index| {
                let child = &tree.folders[index];
                Row {
                    entry: Entry::Folder(index),
                    name: format!("▸ {}", child.name),
                    size: child.size,
                    files: Some(child.files),
                }
            })
            .collect();
        let big = folder.big.iter();
        rows.extend(big.map(|(name, size)| file(self.folder, name, format!("  {name}"), *size)));
        let (size, files) = folder.small;
        if files > 0 {
            rows.push(Row {
                entry: Entry::Small,
                name: "  archivos de menos de 1 MB".into(),
                size,
                files: Some(files),
            });
        }
        rows.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
        self.rows = rows;
    }

    fn start(&mut self, disk: &str) -> Option<Request> {
        if matches!(self.scans.get(disk), Some(Scan::Running { .. })) {
            return None;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancels.insert(disk.to_owned(), Arc::clone(&cancel));
        let running = Scan::Running { files: 0, bytes: 0 };
        self.scans.insert(disk.to_owned(), running);
        Some(Request::Scan(disk.to_owned(), cancel))
    }

    pub fn on_key(&mut self, code: KeyCode, disks: &[DiskInfo]) -> Option<Request> {
        let Some(open) = self.open.clone() else {
            let disk = disks.get(self.list.selected).map(|disk| disk.mount.clone());
            return match (code, disk) {
                (KeyCode::Enter, Some(disk)) => {
                    if matches!(self.scans.get(&disk), Some(Scan::Done(_))) {
                        self.open = Some(disk);
                        self.enter(0, 0);
                        None
                    } else {
                        self.start(&disk)
                    }
                }
                (KeyCode::Char('r'), Some(disk)) => self.start(&disk),
                (KeyCode::Backspace, Some(disk)) => {
                    if let Some(cancel) = self.cancels.get(&disk) {
                        cancel.store(true, Relaxed);
                    }
                    None
                }
                _ => {
                    self.list.navigate(code, disks.len());
                    None
                }
            };
        };
        // Al abrirlo ya estaba leído, y releerlo cierra la carpeta.
        let tree = self.tree()?;
        match code {
            KeyCode::Enter | KeyCode::Right => {
                if let Some(Entry::Folder(index)) = self.current() {
                    self.enter(*index, 0);
                }
            }
            KeyCode::Left | KeyCode::Backspace | KeyCode::Esc => {
                if self.flat {
                    self.enter(self.folder, 0);
                } else if self.folder == 0 {
                    self.open = None;
                    let position = disks.iter().position(|disk| disk.mount == open);
                    self.list = ListState::default();
                    self.list.selected = position.unwrap_or(0);
                } else {
                    let from = Entry::Folder(self.folder);
                    self.enter(tree.folders[self.folder].parent, 0);
                    let position = self.rows.iter().position(|row| row.entry == from);
                    self.list.selected = position.unwrap_or(0);
                }
            }
            KeyCode::Char('a') => {
                let flat = !self.flat;
                self.enter(self.folder, 0);
                self.flat = flat;
                self.rebuild();
            }
            KeyCode::Char('o') => {
                let folder = tree.path(self.folder);
                return Some(Request::Reveal(match self.current() {
                    Some(Entry::Folder(index)) => tree.path(*index),
                    Some(Entry::File(index, name)) => tree.path(*index).join(name),
                    _ => folder,
                }));
            }
            KeyCode::Char('r') => {
                self.open = None;
                self.list = ListState::default();
                let position = disks.iter().position(|disk| disk.mount == open);
                self.list.selected = position.unwrap_or(0);
                return self.start(&open);
            }
            _ => {
                self.list.navigate(code, self.rows.len());
            }
        }
        None
    }

    fn current(&self) -> Option<&Entry> {
        self.rows.get(self.list.selected).map(|row| &row.entry)
    }

    pub fn draw(&mut self, frame: &mut Frame, area: Rect, look: &Look, disks: &[DiskInfo]) {
        match self.tree() {
            Some(tree) => self.draw_folder(frame, area, look, disks, &tree),
            None => self.draw_disks(frame, area, look, disks),
        }
    }

    fn draw_disks(&mut self, frame: &mut Frame, area: Rect, look: &Look, disks: &[DiskInfo]) {
        let theme = &look.theme;
        let title = Line::from(" Almacenamiento ").bold();
        let inner = window(frame, area, look, title, Line::default(), true);
        let [list, help] =
            Layout::vertical([Constraint::Min(2), Constraint::Length(2)]).areas(inner);
        let height = usize::from(list.height.saturating_sub(1));
        let range = self.list.window(disks.len(), height);
        let selected = self.list.selected - range.start;
        let rows = disks[range]
            .iter()
            .map(|disk| {
                let used = disk.total.saturating_sub(disk.available);
                let share = percent(used, disk.total);
                vec![
                    disk.mount.clone().bold(),
                    disk.name.clone().fg(theme.muted),
                    format_bytes(used as f64).into(),
                    format!("{share:.0}%").fg(look.load_color(share)),
                    format_bytes(disk.available as f64).into(),
                    match self.scans.get(&disk.mount) {
                        None => "Enter para ver en qué se va".fg(theme.muted),
                        Some(Scan::Running { files, bytes }) => {
                            // Es aproximado: hay carpetas que no se pueden leer.
                            let done = percent(*bytes, used).min(99.0);
                            let size = format_bytes(*bytes as f64);
                            format!("leyendo {done:.0}% · {files} archivos · {size}")
                                .fg(theme.accent)
                        }
                        Some(Scan::Done(tree)) => {
                            let files = tree.folders[0].files;
                            format!("listo · {files} archivos · Enter abrir").fg(theme.green)
                        }
                        Some(Scan::Failed(error)) => {
                            format!("no se pudo leer: {error}").fg(theme.red)
                        }
                    },
                ]
            })
            .collect();
        let columns = [
            Column::left("Disco", Constraint::Length(8)),
            Column::left("Nombre", Constraint::Fill(1)),
            Column::right("Usado", 9),
            Column::right("", 5),
            Column::right("Libre", 9),
            Column::left("Contenido", Constraint::Fill(3)),
        ];
        widgets::table(
            frame,
            list,
            look,
            &columns,
            rows,
            selected,
            "Leyendo discos…",
        );
        let text = "Solo mira, no borra nada. Un disco duro grande puede tardar varios minutos.";
        frame.render_widget(
            Paragraph::new(text.fg(theme.muted)).wrap(Wrap { trim: true }),
            help,
        );
    }

    fn draw_folder(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        look: &Look,
        disks: &[DiskInfo],
        tree: &Tree,
    ) {
        let theme = &look.theme;
        let folder = &tree.folders[self.folder];
        let path = tree.path(self.folder);
        let mut title = vec![format!(" {} ", path.display()).bold()];
        title.push(format!("{} ", format_bytes(folder.size as f64)).fg(theme.muted));
        if self.flat {
            title.push("archivos más grandes ".fg(theme.accent2));
        }
        let footer = if tree.denied > 0 {
            format!(" {} carpetas sin permiso para leer ", tree.denied)
        } else {
            String::new()
        };
        let footer = Line::from(footer.fg(theme.muted));
        let inner = window(frame, area, look, Line::from(title), footer, true);
        let [list, help] =
            Layout::vertical([Constraint::Min(2), Constraint::Length(2)]).areas(inner);
        let height = usize::from(list.height.saturating_sub(1));
        let range = self.list.window(self.rows.len(), height);
        let selected = self.list.selected - range.start;
        // La barra compara con lo más grande de la lista, para que se distingan.
        let largest = self.rows.first().map_or(0, |row| row.size);
        let rows = self.rows[range]
            .iter()
            .map(|row| {
                let bar = "━".repeat((percent(row.size, largest) / 10.0).round() as usize);
                vec![
                    match row.entry {
                        Entry::Folder(_) => row.name.as_str().bold(),
                        Entry::Small => row.name.as_str().fg(theme.muted),
                        Entry::File(..) => row.name.as_str().into(),
                    },
                    bar.fg(theme.accent),
                    format_bytes(row.size as f64).into(),
                    format!("{:.1}%", percent(row.size, folder.size)).fg(theme.muted),
                    match row.files {
                        Some(files) => files.to_string().fg(theme.muted),
                        None => "".into(),
                    },
                ]
            })
            .collect();
        let columns = [
            Column::left("Nombre", Constraint::Fill(1)),
            Column::left("", Constraint::Length(10)),
            Column::right("Ocupa", 9),
            Column::right("%", 6),
            Column::right("Archivos", 9),
        ];
        widgets::table(frame, list, look, &columns, rows, selected, "Está vacía");

        let name = match self.current() {
            Some(Entry::Folder(index)) => Some(tree.folders[*index].name.as_str()),
            Some(Entry::File(_, name)) => Some(name.as_str()),
            _ => None,
        };
        let used = disks
            .iter()
            .find(|disk| Some(&disk.mount) == self.open.as_ref())
            .map_or(0, |disk| disk.total.saturating_sub(disk.available));
        let missing = used.saturating_sub(tree.folders[0].size);
        let text = if let Some(text) = name.and_then(explain) {
            text.to_owned()
        } else if self.folder == 0 && percent(missing, used) >= 1.0 {
            format!(
                "Hay {} más en uso: carpetas sin permiso y espacio reservado por Windows.",
                format_bytes(missing as f64)
            )
        } else {
            String::new()
        };
        frame.render_widget(
            Paragraph::new(text.fg(theme.yellow)).wrap(Wrap { trim: true }),
            help,
        );
    }
}
