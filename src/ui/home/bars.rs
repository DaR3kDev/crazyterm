//! Barra de secciones e indicaciones de abajo.

use chrono::Local;
use crossterm::event::KeyCode;
use ratatui::prelude::*;

use super::{Home, Input, Tone};
use crate::{
    activity::insights::describe_span,
    settings::customize::{Item, Section},
    system::format::percent,
    ui::widgets::{self, Click},
};

impl Home {
    pub(super) fn draw_bar(&self, frame: &mut Frame, area: Rect) {
        let theme = &self.look.theme;
        let used = percent(self.snapshot.memory_used, self.snapshot.memory_total);
        let mut right = Vec::new();
        if let (Some(frame), Some(latest)) = (
            self.moment.and_then(|id| self.timeline.frame(id)),
            self.timeline.latest(),
        ) {
            let text = format!(
                " ◂ {} · hace {} ",
                frame.at.format("%H:%M:%S"),
                describe_span(latest.at - frame.at)
            );
            right.push(text.fg(theme.on_accent).bg(theme.accent2).bold());
        }
        if self.paused {
            right.push(" EN PAUSA ".fg(theme.on_accent).bg(theme.yellow));
        }
        right.extend([
            "  CPU ".fg(theme.muted),
            format!("{:.0}%", self.snapshot.cpu).fg(self.look.load_color(self.snapshot.cpu)),
            "  RAM ".fg(theme.muted),
            format!("{used:.0}%").fg(self.look.load_color(used)),
            Local::now().format("  %H:%M ").to_string().bold(),
        ]);
        let mut right = Line::from(right);
        let sections = self.prefs.sections.visible();
        let unseen = self.unseen();
        let problems = self.problems().saturating_sub(self.seen_problems);
        let due = self.due();

        // Con sitio solo para algunos nombres, los pierden antes las últimas secciones.
        let tabs = |named: usize| -> Line<'static> {
            sections
                .iter()
                .enumerate()
                .flat_map(|(index, &section)| {
                    let active = section == self.section;
                    let mut text = if index >= 9 && index < named {
                        // Del 9 en adelante no hay tecla.
                        format!(" {} ", section.label())
                    } else if index < named || active {
                        format!(" {} {} ", index + 1, section.label())
                    } else {
                        format!(" {} ", index + 1)
                    };
                    let alerts = match section {
                        Section::Story => unseen,
                        Section::Health => problems,
                        Section::Care => due,
                        _ => 0,
                    };
                    let alert = alerts > 0;
                    if alert {
                        text = format!("{text}●{alerts} ");
                    }
                    let tab = if active {
                        text.fg(theme.on_accent).bg(theme.accent).bold()
                    } else if alert {
                        text.fg(theme.yellow).bold()
                    } else {
                        text.fg(theme.muted)
                    };
                    // Sin separador entre pestañas: cada una ya lleva su margen.
                    [tab]
                })
                .collect()
        };
        let width = usize::from(area.width);
        let mut named = sections.len();
        let mut left = tabs(named);
        if left.width() + right.width() > width && self.moment.is_none() && !self.paused {
            // Antes que los nombres de las secciones, sobran las cifras: solo queda la hora.
            right = right.spans.pop().map(Line::from).unwrap_or_default();
        }
        while left.width() + right.width() > width && named > 0 {
            named -= 1;
            left = tabs(named);
        }
        let show_right = left.width() + right.width() <= width;
        let mut x = area.x;
        for (index, tab) in left.spans.iter().enumerate() {
            let tab = Rect::new(x, area.y, tab.width() as u16, 1);
            widgets::clickable(tab.intersection(area), Click::Section(index));
            x += tab.width;
        }
        frame.render_widget(left, area);
        if show_right {
            let x = area.right() - right.width() as u16;
            frame.render_widget(
                right,
                Rect {
                    x,
                    width: area.right() - x,
                    ..area
                },
            );
        }
    }

    pub(super) fn draw_footer(&mut self, frame: &mut Frame, area: Rect) {
        let theme = self.look.theme.clone();
        if self.input == Input::Filter {
            let filter = self.filter().cloned().unwrap_or_default();
            let line = Line::from(vec![
                " Filtrar: ".fg(theme.accent).bold(),
                filter.into(),
                "█".fg(theme.accent),
                "  Enter aceptar · Esc borrar".fg(theme.muted),
            ]);
            frame.render_widget(line, area);
            return;
        }
        if let Some((text, tone)) = &self.status {
            let color = match tone {
                Tone::Good => theme.green,
                Tone::Warning => theme.yellow,
                Tone::Bad => theme.red,
            };
            frame.render_widget(Line::from(format!(" {text}").fg(color)), area);
            return;
        }
        let own: &[(&str, &str)] = match self.section {
            Section::Processes => &[
                ("/", "filtrar"),
                ("x", "finalizar"),
                ("b", "prioridad"),
                ("Enter", "detalles"),
                ("←→", "rama"),
                ("a", "árbol/lista"),
                ("c m g e", "ordenar"),
            ],
            Section::Performance => &[("↑↓", "dispositivo")],
            Section::Startup => &[("/", "filtrar"), ("Enter", "activar/desactivar")],
            Section::Users => &[("/", "filtrar")],
            Section::Services => &[
                ("/", "filtrar"),
                ("i", "iniciar"),
                ("d", "detener"),
                ("r", "reiniciar"),
            ],
            Section::System => &[],
            Section::Story if self.story.is_comparing() => &[
                ("←→", "minutos antes"),
                ("Enter", "ver procesos"),
                ("v", "cerrar"),
            ],
            Section::Story => &[
                ("↑↓", "suceso"),
                ("Enter", "volver a ese momento"),
                ("v", "comparar"),
            ],
            Section::Storage if self.storage_view.is_open() => &[
                ("Enter", "entrar"),
                ("←", "salir"),
                ("a", "archivos más grandes"),
                ("o", "abrir en el Explorador"),
                ("r", "releer"),
            ],
            Section::Storage => &[("↑↓", "disco"), ("Enter", "leer o abrir")],
            Section::Network => &[
                ("/", "filtrar"),
                ("Enter", "ver procesos"),
                ("n", "buscar nombres"),
            ],
            Section::Care => &[("↑↓", "tarea"), ("Enter", "hacer"), ("- +", "fecha")],
            Section::Health => &[("↑↓", "componente")],
            Section::Optimize => &[("↑↓", "revisión"), ("Enter", "mejorar")],
            Section::Archive => &[
                ("←→", "periodo"),
                ("/", "filtrar"),
                ("Enter", "apps/sucesos"),
                ("c m e", "ordenar"),
            ],
        };
        let sections = self.section_keys();
        let past: &[(&str, &str)] = if self.moment.is_some() {
            &[("0", "volver a ahora"), (", .", "5 s"), ("< >", "1 min")]
        } else {
            &[]
        };
        let common = [
            (sections.as_str(), "sección"),
            (",", "retroceder"),
            ("f", "ampliar"),
            ("t", "personalizar"),
            ("?", "ayuda"),
            ("q", "salir"),
        ];
        let mut hints: Vec<_> = past
            .iter()
            .chain(
                own.iter()
                    .filter(|(key, _)| self.moment.is_none() || *key != "x"),
            )
            .chain(&common)
            .map(|(key, label)| (self.prefs.keys.show(key), *label, hint_key(key)))
            .collect();
        // Si no caben todas, "ayuda" y "salir" son las últimas en desaparecer.
        let width = |hints: &[(String, &str, Option<KeyCode>)]| -> usize {
            hints
                .iter()
                .map(|(key, label, _)| key.chars().count() + label.chars().count() + 3)
                .sum()
        };
        while hints.len() > 2 && width(&hints) > usize::from(area.width) {
            hints.remove(hints.len() - 3);
        }
        let mut x = area.x;
        for (key, label, code) in &hints {
            let width = (key.chars().count() + label.chars().count() + 3) as u16;
            if let Some(code) = code {
                let hint = Rect::new(x, area.y, width, 1).intersection(area);
                widgets::clickable(hint, Click::Key(*code));
            }
            x += width;
        }
        let line: Line = hints
            .into_iter()
            .flat_map(|(key, label, _)| {
                [
                    format!(" {key}").fg(theme.accent).bold(),
                    format!(" {label} ").fg(theme.muted),
                ]
            })
            .collect();
        frame.render_widget(line, area);
    }

    /// Teclas de las secciones que se ven, como "1-9".
    pub(super) fn section_keys(&self) -> String {
        match self.prefs.sections.visible().len() {
            1 => "1".into(),
            count => format!("1-{}", count.min(9)),
        }
    }
}

/// La tecla de una indicación, si es una sola.
fn hint_key(hint: &str) -> Option<KeyCode> {
    let mut letters = hint.chars();
    match (letters.next(), letters.next()) {
        (Some(key), None) => Some(KeyCode::Char(key)),
        _ if hint == "Enter" => Some(KeyCode::Enter),
        _ => None,
    }
}
