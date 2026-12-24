//! Panel para personalizar la aplicación sin editar archivos. Todo se ve al momento, y usa las
//! mismas ventanas en mosaico que el resto para enseñar cómo queda.

use chrono::Local;
use crossterm::event::KeyCode;
use ratatui::{prelude::*, widgets::*};

use crate::{
    activity::alerts::{AlertPrefs, Rule},
    settings::{
        customize::{ACTIONS, Choices, Item, Keys, Prefs, key_name},
        theme::{AppearanceConfig, COLORS, Look},
    },
    ui::widgets::{self, Click, ListState, window},
};

const PAGES: [&str; 6] = [
    "Apariencia",
    "Colores",
    "Secciones",
    "Columnas",
    "Teclas",
    "Avisos",
];
const PAGES_WIDTH: u16 = 18;
const ROWS_WIDTH: u16 = 62;

/// Colores que se recorren con las flechas; con `Enter` se escribe cualquier otro.
const PALETTE: [&str; 14] = [
    "#F38BA8", "#FF5555", "#FE8019", "#FAB387", "#F9E2AF", "#A6E3A1", "#00FF99", "#94E2D5",
    "#33CCFF", "#89B4FA", "#7AA2F7", "#CBA6F7", "#FF79C6", "#FFFFFF",
];

#[derive(Default)]
enum Editing {
    #[default]
    Nothing,
    /// Color que se está escribiendo.
    Color(String),
    /// Se espera la tecla nueva.
    Key,
}

#[derive(Default)]
pub struct CustomizeView {
    page: usize,
    list: ListState,
    editing: Editing,
    error: Option<String>,
    /// Se pidió un aviso de prueba, que envía quien abrió el panel.
    pub test_alert: bool,
}

impl CustomizeView {
    fn len(&self, prefs: &Prefs) -> usize {
        match self.page {
            0 => 5,
            1 => COLORS.len(),
            2 => prefs.sections.all().len(),
            3 => prefs.columns.all().len(),
            4 => ACTIONS.len(),
            // Detrás de las reglas: silenciar y probar.
            _ => Rule::ALL.len() + 2,
        }
    }

    /// Devuelve `true` si hay que cerrar el panel.
    pub fn on_key(
        &mut self,
        code: KeyCode,
        look: &mut Look,
        prefs: &mut Prefs,
        config: &AppearanceConfig,
    ) -> bool {
        self.error = None;
        let row = self.list.selected;
        match &mut self.editing {
            Editing::Color(text) => {
                match code {
                    KeyCode::Char(c) if text.len() < 20 => text.push(c),
                    KeyCode::Backspace => {
                        text.pop();
                    }
                    KeyCode::Enter => match look.set_color(COLORS[row].0, text) {
                        Ok(()) => self.editing = Editing::Nothing,
                        Err(_) => self.error = Some("Escribe un color como #33ccff".into()),
                    },
                    KeyCode::Esc => self.editing = Editing::Nothing,
                    _ => {}
                }
                return false;
            }
            Editing::Key => {
                match code {
                    KeyCode::Char(key) => {
                        self.error = prefs.keys.bind(ACTIONS[row].0, key).err();
                        if self.error.is_none() {
                            self.editing = Editing::Nothing;
                        }
                    }
                    KeyCode::Esc => self.editing = Editing::Nothing,
                    _ => {}
                }
                return false;
            }
            Editing::Nothing => {}
        }

        if self.list.navigate(code, self.len(prefs)) {
            return false;
        }
        match code {
            KeyCode::Tab => self.open(self.page + 1),
            KeyCode::BackTab => self.open(self.page + PAGES.len() - 1),
            KeyCode::Char('r') => self.reset(look, prefs, config),
            KeyCode::Left | KeyCode::Right => {
                let forward = code == KeyCode::Right;
                match self.page {
                    0 => change_appearance(look, row, forward),
                    1 => cycle_color(look, COLORS[row].0, forward),
                    2 => self.list.selected = prefs.sections.shift(row, forward),
                    3 => self.list.selected = prefs.columns.shift(row, forward),
                    5 => change_alert(&mut prefs.alerts, row, forward),
                    _ => {}
                }
            }
            KeyCode::Char(' ') | KeyCode::Enter if matches!(self.page, 2 | 3) => {
                let done = if self.page == 2 {
                    prefs.sections.toggle(row)
                } else {
                    prefs.columns.toggle(row)
                };
                if !done {
                    self.error = Some("Este no se puede ocultar".into());
                }
            }
            KeyCode::Char(' ') if self.page == 0 => change_appearance(look, row, true),
            KeyCode::Char(' ') | KeyCode::Enter if self.page == 5 => {
                if row > Rule::ALL.len() {
                    self.test_alert = true;
                } else {
                    change_alert(&mut prefs.alerts, row, true);
                }
            }
            KeyCode::Enter if self.page == 1 => self.editing = Editing::Color("#".into()),
            KeyCode::Enter if self.page == 4 => self.editing = Editing::Key,
            KeyCode::Backspace if self.page == 1 => look.clear_color(COLORS[row].0),
            KeyCode::Enter | KeyCode::Esc | KeyCode::Char('t' | 'q') => return true,
            _ => {}
        }
        false
    }

    /// Si espera un color o una tecla.
    pub fn is_editing(&self) -> bool {
        !matches!(self.editing, Editing::Nothing)
    }

    /// Lo que hace un doble clic en una fila.
    pub fn activate_key(&self) -> KeyCode {
        match self.page {
            1 | 4 => KeyCode::Enter,
            _ => KeyCode::Char(' '),
        }
    }

    pub fn open(&mut self, page: usize) {
        self.page = page % PAGES.len();
        self.list = ListState::default();
    }

    /// Devuelve a su estado original solo la pestaña que se está viendo.
    fn reset(&mut self, look: &mut Look, prefs: &mut Prefs, config: &AppearanceConfig) {
        match self.page {
            0 => look.reset(config),
            1 => {
                for (field, _) in COLORS {
                    look.clear_color(field);
                }
            }
            2 => prefs.sections = Choices::default(),
            3 => prefs.columns = Choices::default(),
            4 => prefs.keys = Keys::default(),
            _ => prefs.alerts = AlertPrefs::default(),
        }
    }

    pub fn draw(&mut self, frame: &mut Frame, look: &Look, prefs: &Prefs) {
        let theme = &look.theme;
        let screen = frame.area();
        let (gap, _) = widgets::spacing(look);
        let wide = screen.width >= PAGES_WIDTH + ROWS_WIDTH + gap;
        let width = if wide {
            PAGES_WIDTH + ROWS_WIDTH + gap
        } else {
            ROWS_WIDTH.min(screen.width)
        };
        // Bordes, degradado e indicaciones ocupan 6 filas. Todas las pestañas miden lo mismo.
        let height = (ACTIONS.len() as u16 + 6).min(screen.height.saturating_sub(4));
        let popup = Rect::new(
            screen.x + (screen.width - width) / 2,
            screen.y + (screen.height - height) / 2,
            width,
            height,
        );
        frame.render_widget(Clear, popup);
        widgets::forget_clicks();
        widgets::clickable(popup, Click::Nothing);
        if !look.transparent {
            let background = Style::new().fg(theme.text).bg(theme.base);
            frame.buffer_mut().set_style(popup, background);
        }

        let mut rows_area = popup;
        if wide {
            let [pages, rest] =
                Layout::horizontal([Constraint::Length(PAGES_WIDTH), Constraint::Min(0)])
                    .spacing(gap)
                    .areas(popup);
            rows_area = rest;
            let title = Line::from(" Personalizar ").bold();
            let inner = window(frame, pages, look, title, Line::default(), false);
            let names = PAGES.iter().enumerate().map(|(page, name)| {
                if page == self.page {
                    let text = format!(" {name:<12}");
                    Line::from(text.fg(theme.on_accent).bg(theme.accent).bold())
                } else {
                    Line::from(format!(" {name}").fg(theme.muted))
                }
            });
            frame.render_widget(Paragraph::new(names.collect::<Vec<_>>()), inner);
            for (page, row) in inner.rows().take(PAGES.len()).enumerate() {
                widgets::clickable(row, Click::Page(page));
            }
        }

        let name = if wide {
            format!(" {} ", PAGES[self.page])
        } else {
            format!(" {} {}/{} ", PAGES[self.page], self.page + 1, PAGES.len())
        };
        let footer = Line::from(" Tab otra pestaña · r restablecer · Esc cerrar ".fg(theme.muted));
        let title = Line::from(name).bold();
        let inner = window(frame, rows_area, look, title, footer, true);
        let [rows, ribbon, help] = Layout::vertical([
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(inner);

        let range = self.list.window(self.len(prefs), usize::from(rows.height));
        for (index, row) in range.clone().zip(rows.rows()) {
            let steps = index as isize - self.list.selected as isize;
            widgets::clickable(row, Click::Row(steps));
        }
        let lines: Vec<_> = range
            .map(|index| {
                let selected = index == self.list.selected;
                let mark = if selected { "▌ " } else { "  " };
                let mut line = Line::from(mark.fg(theme.accent));
                line.extend(self.row(index, selected, look, prefs));
                if selected {
                    line = line.style(Style::new().bg(theme.surface));
                }
                line
            })
            .collect();
        // Línea a línea, para que el fondo de la elegida llegue hasta el borde.
        for (line, row) in lines.into_iter().zip(rows.rows()) {
            frame.render_widget(line, row);
        }

        let width = ribbon.width.max(2);
        let line: Line = (0..ribbon.width)
            .map(|x| "━".fg(look.gradient(f32::from(x) / f32::from(width - 1))))
            .collect();
        frame.render_widget(line, ribbon);
        let hint = match (&self.editing, self.page) {
            (Editing::Color(_), _) => "Escribe el color · Enter aceptar · Esc cancelar",
            (Editing::Key, _) => "Pulsa la tecla nueva · Esc cancelar",
            (_, 0) => "↑↓ elegir · ←→ cambiar",
            (_, 1) => "←→ cambiar · Enter escribirlo · Retroceso quitarlo",
            (_, 2 | 3) => "Espacio mostrar u ocultar · ←→ mover",
            (_, 4) => "Enter cambiar la tecla",
            _ if self.list.selected > Rule::ALL.len() => "Enter enviarlo",
            _ => "←→ cambiar el límite o desactivarlo",
        };
        frame.render_widget(
            match &self.error {
                Some(error) => Line::from(error.as_str().fg(theme.red)),
                None => Line::from(hint.fg(theme.muted)),
            },
            help,
        );
    }

    fn row(&self, index: usize, selected: bool, look: &Look, prefs: &Prefs) -> Vec<Span<'static>> {
        let theme = &look.theme;
        let arrows = if selected { theme.accent } else { theme.muted };
        let option = |label: &str, value: String| {
            vec![
                format!("{label:<24}").into(),
                "◂ ".fg(arrows),
                format!("{value:^18}").bold(),
                " ▸".fg(arrows),
            ]
        };
        let choice = |label: &str, visible: bool| {
            let (mark, color) = if visible {
                ("✓ ", theme.text)
            } else {
                ("  ", theme.muted)
            };
            let state = if visible { "" } else { "oculto" };
            vec![
                format!("{:>2} ", index + 1).fg(theme.muted),
                mark.fg(theme.green),
                format!("{label:<24}").fg(color),
                state.fg(theme.muted),
            ]
        };
        match self.page {
            0 => {
                let (label, value) = match index {
                    0 => ("Tema", theme.name.to_owned()),
                    1 => ("Bordes", look.border.label().to_owned()),
                    2 => ("Separación", look.gap.to_string()),
                    3 => (
                        "Barra",
                        if look.bar_below { "abajo" } else { "arriba" }.to_owned(),
                    ),
                    _ => (
                        "Transparente",
                        if look.transparent { "sí" } else { "no" }.to_owned(),
                    ),
                };
                option(label, value)
            }
            1 => {
                let (field, label) = COLORS[index];
                let color = look.color(field);
                let value = match &self.editing {
                    Editing::Color(text) if selected => format!("{text}█"),
                    _ => color.to_string(),
                };
                let own = if look.is_custom(field) { "propio" } else { "" };
                vec![
                    format!("{label:<24}").into(),
                    "███ ".fg(color),
                    format!("{value:<14}").into(),
                    own.fg(theme.accent),
                ]
            }
            2 => {
                let (section, visible) = prefs.sections.all()[index];
                choice(section.label(), visible)
            }
            3 => {
                let (column, visible) = prefs.columns.all()[index];
                choice(column.label(), visible)
            }
            5 => match Rule::ALL.get(index) {
                Some(rule) => option(rule.label(), prefs.alerts.describe(*rule)),
                None if index == Rule::ALL.len() => {
                    let until = prefs.alerts.silenced_until;
                    let until = until.filter(|until| *until > Local::now());
                    let value = until.map(|until| until.format("hasta las %H:%M").to_string());
                    option("Silenciar todos", value.unwrap_or_else(|| "no".into()))
                }
                None => vec!["Enviar un aviso de prueba".into()],
            },
            _ => {
                let (default, label) = ACTIONS[index];
                let current = prefs.keys.current(default);
                let shown = match self.editing {
                    Editing::Key if selected => "…".into(),
                    _ => key_name(current),
                };
                let before = if current == default {
                    String::new()
                } else {
                    format!("antes {}", key_name(default))
                };
                vec![
                    format!("{label:<26}").into(),
                    format!("{shown:<10}").fg(theme.accent).bold(),
                    before.fg(theme.muted),
                ]
            }
        }
    }
}

fn change_alert(alerts: &mut AlertPrefs, row: usize, forward: bool) {
    match Rule::ALL.get(row) {
        Some(rule) => alerts.cycle(*rule, forward),
        None if row == Rule::ALL.len() => alerts.cycle_silence(forward, Local::now()),
        None => {}
    }
}

fn change_appearance(look: &mut Look, row: usize, forward: bool) {
    match row {
        0 => look.cycle_theme(forward),
        1 => look.cycle_border(forward),
        2 => look.cycle_gap(forward),
        3 => look.bar_below = !look.bar_below,
        _ => look.transparent = !look.transparent,
    }
}

fn cycle_color(look: &mut Look, field: &str, forward: bool) {
    let current = look.color(field).to_string();
    let index = PALETTE.iter().position(|color| *color == current);
    let next = match (index, forward) {
        (None, true) => 0,
        (None, false) => PALETTE.len() - 1,
        (Some(index), true) => (index + 1) % PALETTE.len(),
        (Some(index), false) => (index + PALETTE.len() - 1) % PALETTE.len(),
    };
    // Los de la lista siempre son válidos.
    let _ = look.set_color(field, PALETTE[next]);
}
