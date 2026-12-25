//! Piezas visuales que comparten todas las secciones.

use std::collections::VecDeque;

use crossterm::event::KeyCode;
use ratatui::{prelude::*, widgets::*};

use crate::settings::theme::Look;

mod clicks;
mod table;

pub use clicks::{Click, clickable, clicked, forget_clicks};
pub use table::{Column, ListState, list_title, table};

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

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use ratatui::backend::TestBackend;

    use super::*;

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
