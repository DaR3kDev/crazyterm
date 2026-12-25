//! Qué hay en cada zona de la pantalla, para el ratón.

use std::cell::RefCell;

use crossterm::event::KeyCode;
use ratatui::layout::{Position, Rect};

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
