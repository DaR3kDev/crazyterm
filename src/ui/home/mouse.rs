//! Qué hace cada clic.

use std::time::{Duration, Instant};

use crossterm::event::KeyCode;
use ratatui::prelude::*;

use super::{Home, Input};
use crate::{
    app::action::Action,
    ui::widgets::{self, Click},
};

/// Dos clics seguidos en la misma fila la abren.
const DOUBLE_CLICK: Duration = Duration::from_millis(500);

impl Home {
    pub(super) fn on_click(&mut self, at: Position) -> Option<Action> {
        let click = widgets::clicked(at);
        let double = self
            .last_click
            .take()
            .is_some_and(|(when, before)| before.y == at.y && when.elapsed() < DOUBLE_CLICK);
        if !double {
            self.last_click = Some((Instant::now(), at));
        }
        self.status = None;
        match self.input {
            Input::Normal | Input::Filter => {
                self.input = Input::Normal;
                match click {
                    // Salir lo gestiona la aplicación, no esta pantalla.
                    Some(Click::Key(KeyCode::Char('q'))) => return Some(Action::Quit),
                    Some(Click::Key(code)) => self.on_normal_key(code),
                    Some(Click::Section(index)) => {
                        if let Some(section) = self.prefs.sections.visible().get(index) {
                            self.section = *section;
                        }
                    }
                    Some(Click::Row(0)) if double => self.on_normal_key(KeyCode::Enter),
                    Some(Click::Row(steps)) => self.walk(steps, Self::on_section_key),
                    Some(Click::Recording(area)) => self.jump(area, at.x),
                    _ => {}
                }
            }
            Input::Customize if self.customize.is_editing() => {}
            Input::Customize => match click {
                Some(Click::Page(page)) => self.customize.open(page),
                Some(Click::Row(0)) if double => {
                    self.on_customize_key(self.customize.activate_key());
                }
                Some(Click::Row(steps)) => self.walk(steps, Self::on_customize_key),
                Some(_) => {}
                None => self.on_customize_key(KeyCode::Esc),
            },
            Input::Help => self.input = Input::Normal,
            Input::ConfirmKill { .. }
            | Input::ConfirmService { .. }
            | Input::ConfirmFix(_)
            | Input::ConfirmCare(_) => match click {
                Some(Click::Key(code)) => self.on_dialog_key(code),
                Some(_) => {}
                // Fuera del diálogo es como cancelar.
                None => self.on_dialog_key(KeyCode::Esc),
            },
        }
        None
    }

    pub(super) fn walk(&mut self, steps: isize, on_key: impl Fn(&mut Self, KeyCode)) {
        let code = if steps < 0 {
            KeyCode::Up
        } else {
            KeyCode::Down
        };
        for _ in 0..steps.unsigned_abs() {
            on_key(self, code);
        }
    }
}
