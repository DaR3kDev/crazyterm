//! Piezas visuales que comparten todas las secciones.

use std::{cell::RefCell, collections::VecDeque, ops::Range};

use crossterm::event::KeyCode;
use ratatui::{prelude::*, widgets::*};

use crate::settings::theme::Look;

/// Lo que pasa al hacer clic en una zona de la pantalla.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Click {
    /// Como pulsar esa tecla.
    Key(KeyCode),
    /// Abre una sección, por su puesto en la barra.
    Section(usize),
    /// Abre una pestaña de Personalizar.
    Page(usize),
    /// Mueve la selección esas filas.
    Row(isize),
    /// La grabación, dibujada en esa zona.
    Recording(Rect),
    /// Un diálogo: no deja pasar el clic a lo que tapa.
    Nothing,
}

thread_local! {
    /// Zonas del último fotograma. Solo se dibuja desde un hilo.
    static CLICKS: RefCell<Vec<(Rect, Click)>> = const { RefCell::new(Vec::new()) };
}

pub fn clickable(area: Rect, click: Click) {
    CLICKS.with_borrow_mut(|clicks| clicks.push((area, click)));
}

/// Al empezar a dibujar, o cuando algo tapa lo anterior.
pub fn forget_clicks() {
    CLICKS.with_borrow_mut(Vec::clear);
}

pub fn clicked(at: Position) -> Option<Click> {
    CLICKS.with_borrow(|clicks| {
        let mut newest_first = clicks.iter().rev();
        newest_first
            .find(|(area, _)| area.contains(at))
            .map(|(_, click)| *click)
    })
}

/// Dibuja una ventana y devuelve su interior. La que tiene el foco lleva el borde en degradado.
pub fn window(
    frame: &mut Frame,
    area: Rect,
    look: &Look,
    title: Line,
    footer: Line,
    focused: bool,
) -> Rect {
    let area = area.intersection(frame.area());
    let block = Block::bordered()
        .border_type(look.border.into())
        .border_style(look.theme.border)
        .padding(Padding::horizontal(1));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if area.width < 5 || area.height < 2 {
        return inner;
    }

    if focused {
        let (width, height) = (f32::from(area.width), f32::from(area.height));
        for position in area.positions() {
            let (x, y) = (position.x - area.x, position.y - area.y);
            if x == 0 || y == 0 || x == area.width - 1 || y == area.height - 1 {
                let color = look.gradient((f32::from(x) / width + f32::from(y) / height) / 2.0);
                frame.buffer_mut()[position].set_fg(color);
            }
        }
    }

    let room = area.width - 4;
    let title_width = (title.width() as u16).min(room);
    let title_area = Rect::new(area.x + 2, area.y, title_width, 1);
    // Sin esto, el título heredaría el color apagado del borde.
    let title_color = if focused {
        look.theme.accent
    } else {
        look.theme.text
    };
    frame.buffer_mut().set_style(title_area, title_color);
    frame.render_widget(title, title_area);
    let footer_width = (footer.width() as u16).min(room);
    let footer_x = area.right() - 2 - footer_width;
    frame.render_widget(
        footer,
        Rect::new(footer_x, area.bottom() - 1, footer_width, 1),
    );
    inner
}

/// Gráfica de área: el dato más reciente queda a la derecha.
pub fn graph(frame: &mut Frame, area: Rect, look: &Look, history: &VecDeque<f64>, max: f64) {
    const BARS: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
    let area = area.intersection(frame.area());
    let height = usize::from(area.height);
    for (age, value) in history.iter().take(usize::from(area.width)).enumerate() {
        let share = if max > 0.0 { value / max } else { 0.0 };
        // Al menos un octavo, para que se vea que hay datos aunque valgan cero.
        let eighths = ((share.clamp(0.0, 1.0) * (height * 8) as f64).round() as usize).max(1);
        for row in 0..height {
            let fill = eighths.saturating_sub(row * 8).min(8);
            if fill == 0 {
                break;
            }
            let color = look.gradient(1.0 - (row + 1) as f32 / height as f32);
            let position = (
                area.right() - 1 - age as u16,
                area.bottom() - 1 - row as u16,
            );
            frame.buffer_mut()[position]
                .set_symbol(BARS[fill - 1])
                .set_fg(color);
        }
    }
}

pub fn gauge(width: u16, percent: f32, look: &Look) -> Line<'static> {
    let width = usize::from(width);
    let filled = ((percent / 100.0).clamp(0.0, 1.0) * width as f32).round() as usize;
    Line::from(vec![
        "━".repeat(filled).fg(look.load_color(percent)),
        "━".repeat(width - filled).fg(look.theme.border),
    ])
}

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

pub fn dialog(frame: &mut Frame, look: &Look, title: &str, lines: Vec<Line>, color: Color) {
    let area = frame.area();
    let content = lines.iter().map(Line::width).max().unwrap_or(0);
    let width = (content as u16).saturating_add(6).min(area.width);
    let height = (lines.len() as u16).saturating_add(4).min(area.height);
    let popup = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    let block = Block::bordered()
        .border_type(look.border.into())
        .border_style(color)
        // Aunque el fondo sea transparente, el diálogo tapa lo que hay debajo.
        .style(Style::new().fg(look.theme.text).bg(look.theme.base))
        .title(Line::from(format!(" {title} ").fg(color).bold()))
        .padding(Padding::symmetric(2, 1));
    frame.render_widget(Clear, popup);
    forget_clicks();
    clickable(popup, Click::Nothing);
    // En la última línea van las respuestas: una tecla y, detrás, lo que hace.
    if let Some(line) = lines.last() {
        let mut x = popup.x + 3;
        let y = popup.y + 1 + lines.len() as u16;
        for (index, span) in line.spans.iter().enumerate() {
            let mut letters = span.content.chars();
            if let (Some(key), None) = (letters.next(), letters.next()) {
                let label = line.spans.get(index + 1).map_or(0, Span::width);
                let area = Rect::new(x, y, 1 + label as u16, 1);
                clickable(area, Click::Key(KeyCode::Char(key)));
            }
            x += span.width() as u16;
        }
    }
    frame.render_widget(Paragraph::new(lines).block(block), popup);
}

/// Separa las ventanas. Una celda es el doble de alta que de ancha, de ahí la diferencia.
pub fn spacing(look: &Look) -> (u16, u16) {
    (look.gap, look.gap.saturating_sub(1))
}

pub fn field(look: &Look, name: &str, value: String) -> Line<'static> {
    Line::from(vec![
        format!("{name:<11}").fg(look.theme.muted),
        value.into(),
    ])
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
    use ratatui::backend::TestBackend;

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

    #[test]
    fn graph_scales_to_its_height() {
        let mut terminal = Terminal::new(TestBackend::new(3, 2)).unwrap();
        let history = VecDeque::from([100.0, 50.0, 0.0]);
        terminal
            .draw(|frame| graph(frame, frame.area(), &Look::default(), &history, 100.0))
            .unwrap();
        assert_eq!(terminal.backend().to_string(), "\"  █\"\n\"▁██\"\n");
    }
}
