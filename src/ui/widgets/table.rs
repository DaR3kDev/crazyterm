//! Listas y tablas: selección, desplazamiento y dibujo.

use std::ops::Range;

use crossterm::event::KeyCode;
use ratatui::{prelude::*, widgets::*};

use super::{Click, clickable};
use crate::settings::theme::Look;

/// Selección y desplazamiento de una lista.
#[derive(Debug, Default)]
pub struct ListState {
    pub selected: usize,
    offset: usize,
    page: usize,
}

impl ListState {
    /// Filas que caben en `height`, desplazando lo justo para que se vea la seleccionada.
    pub fn window(&mut self, len: usize, height: usize) -> Range<usize> {
        self.page = height.max(1);
        self.selected = self.selected.min(len.saturating_sub(1));
        self.offset = self
            .offset
            .min(self.selected)
            .max((self.selected + 1).saturating_sub(self.page))
            .min(len.saturating_sub(self.page));
        self.offset..len.min(self.offset + height)
    }

    /// Devuelve `false` si la tecla no era de movimiento.
    pub fn navigate(&mut self, code: KeyCode, len: usize) -> bool {
        let index = match code {
            KeyCode::Up | KeyCode::Char('k') => self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.selected.saturating_add(1),
            KeyCode::PageUp => self.selected.saturating_sub(self.page),
            KeyCode::PageDown => self.selected.saturating_add(self.page),
            KeyCode::Home => 0,
            KeyCode::End => usize::MAX,
            _ => return false,
        };
        self.selected = index.min(len.saturating_sub(1));
        true
    }
}

pub struct Column {
    pub title: &'static str,
    pub width: Constraint,
    pub right: bool,
    /// `Some(true)` si la tabla está ordenada por esta columna de mayor a menor.
    pub sorted: Option<bool>,
    /// Tecla que ordena por esta columna: es lo que hace un clic en su título.
    pub key: Option<char>,
}

impl Column {
    pub fn left(title: &'static str, width: Constraint) -> Self {
        Self {
            title,
            width,
            right: false,
            sorted: None,
            key: None,
        }
    }

    pub fn right(title: &'static str, width: u16) -> Self {
        Self {
            right: true,
            ..Self::left(title, Constraint::Length(width))
        }
    }
}

/// Dibuja las filas ya recortadas por [`ListState::window`]. `selected` es relativo a ellas, o
/// `None` si la tabla no tiene el foco.
pub fn table(
    frame: &mut Frame,
    area: Rect,
    look: &Look,
    columns: &[Column],
    rows: Vec<Vec<Span>>,
    selected: impl Into<Option<usize>>,
    empty: &str,
) {
    if area.is_empty() {
        return;
    }
    let selected = selected.into();
    let theme = &look.theme;
    let align = |span: Span<'static>, right: bool| {
        if right {
            Line::from(span).right_aligned()
        } else {
            Line::from(span)
        }
    };
    if rows.is_empty() && area.height > 2 {
        let line = Rect::new(area.x, area.y + 2, area.width, 1);
        frame.render_widget(Line::from(empty.fg(theme.muted)).centered(), line);
    }
    let has_rows = !rows.is_empty();
    let widths = columns.iter().map(|column| column.width);
    let [marker, body] =
        Layout::horizontal([Constraint::Length(2), Constraint::Min(0)]).areas(area);
    let titles = Layout::horizontal(widths.clone())
        .spacing(2)
        .split(Rect { height: 1, ..body });
    for (title, column) in titles.iter().zip(columns) {
        if let Some(key) = column.key {
            clickable(*title, Click::Key(KeyCode::Char(key)));
        }
    }
    if let Some(selected) = selected {
        for index in 0..rows.len().min(usize::from(area.height - 1)) {
            let row = Rect::new(area.x, area.y + 1 + index as u16, area.width, 1);
            clickable(row, Click::Row(index as isize - selected as isize));
        }
    }

    let header = Row::new(columns.iter().map(|column| {
        let title = match column.sorted {
            Some(descending) => {
                let arrow = if descending { '▼' } else { '▲' };
                format!("{} {arrow}", column.title).fg(theme.accent)
            }
            None => column.title.fg(theme.muted),
        };
        align(title.bold(), column.right)
    }));
    let rows = rows.into_iter().enumerate().map(|(index, cells)| {
        let cells = cells.into_iter().zip(columns).map(|(span, column)| {
            let span = Span::styled(span.content.into_owned(), span.style);
            align(span, column.right)
        });
        let style = if Some(index) == selected {
            Style::new().bg(theme.surface).bold()
        } else {
            Style::new()
        };
        Row::new(cells).style(style)
    });
    frame.render_widget(
        Table::new(rows, widths).header(header).column_spacing(2),
        body,
    );
    let Some(selected) = selected.filter(|_| has_rows && marker.width > 0) else {
        return;
    };
    let selected_y = area.y + 1 + selected as u16;
    if selected_y < area.bottom() {
        frame.buffer_mut()[(marker.x, selected_y)]
            .set_symbol("▌")
            .set_fg(theme.accent);
    }
}

/// Título de una lista, con cuántos elementos se ven y el filtro si lo hay.
pub fn list_title(
    look: &Look,
    name: &'static str,
    shown: usize,
    total: usize,
    filter: &str,
) -> Line<'static> {
    let mut title = vec![format!(" {name} ").bold()];
    if filter.is_empty() {
        title.push(format!("{total} ").fg(look.theme.muted));
    } else {
        title.push(format!("{shown} de {total} · ").fg(look.theme.muted));
        title.push(format!("{filter} ").fg(look.theme.accent));
    }
    Line::from(title)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn list_scrolls_only_when_needed() {
        let mut list = ListState::default();
        assert_eq!(list.window(100, 10), 0..10);
        for _ in 0..10 {
            list.navigate(KeyCode::Down, 100);
        }
        assert_eq!(list.window(100, 10), 1..11);
        list.navigate(KeyCode::End, 100);
        assert_eq!(list.window(100, 10), 90..100);
        assert_eq!(list.window(3, 10), 0..3);
        assert_eq!(list.window(0, 10), 0..0);
        assert_eq!(list.window(5, 0), 0..0);
    }
}
