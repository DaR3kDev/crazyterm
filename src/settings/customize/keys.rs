//! Teclas que se pueden cambiar.

use std::collections::BTreeMap;

use crossterm::event::KeyCode;

/// Teclas que se pueden cambiar, con la que traen de fábrica.
pub const ACTIONS: [(char, &str); 24] = [
    ('t', "Personalizar"),
    ('?', "Ayuda"),
    ('/', "Filtrar"),
    ('f', "Ampliar la ventana"),
    (' ', "Pausar"),
    (',', "Retroceder 5 segundos"),
    ('.', "Avanzar 5 segundos"),
    ('<', "Retroceder 1 minuto"),
    ('>', "Avanzar 1 minuto"),
    ('x', "Finalizar proceso"),
    ('a', "Árbol o lista"),
    ('o', "Abrir o cerrar ramas"),
    ('c', "Ordenar por CPU"),
    ('m', "Ordenar por memoria"),
    ('e', "Ordenar por E/S"),
    ('n', "Ordenar por nombre"),
    ('u', "Ordenar por usuario"),
    ('p', "Ordenar por PID"),
    ('g', "Ordenar por gráfica"),
    ('b', "Bajar o devolver prioridad"),
    ('v', "Comparar momentos"),
    ('i', "Iniciar servicio"),
    ('d', "Detener servicio"),
    ('r', "Reiniciar servicio"),
];

/// Nombre visible de una tecla.
pub fn key_name(key: char) -> String {
    match key {
        ' ' => "Espacio".into(),
        key => key.into(),
    }
}

/// Teclas cambiadas: de la de fábrica a la elegida. Nunca hay dos acciones con la misma.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Keys(pub(super) BTreeMap<char, char>);

impl Keys {
    /// Tecla actual de la acción que de fábrica usa `default`.
    pub fn current(&self, default: char) -> char {
        self.0.get(&default).copied().unwrap_or(default)
    }

    pub fn bind(&mut self, default: char, new: char) -> Result<(), String> {
        // Se usan en todas las listas, para cambiar de sección o para salir.
        if new.is_ascii_digit() || matches!(new, 'q' | 'j' | 'k') || new.is_control() {
            return Err(format!("La tecla {} está reservada", key_name(new)));
        }
        let old = self.current(default);
        // Si otra acción ya la usaba, se intercambian: ninguna se queda sin tecla.
        let holder = ACTIONS
            .iter()
            .find(|(other, _)| self.current(*other) == new);
        if let Some((other, _)) = holder {
            self.0.insert(*other, old);
        }
        self.0.insert(default, new);
        self.0.retain(|default, current| default != current);
        Ok(())
    }

    /// Convierte la tecla pulsada en la de fábrica, que es la que entiende el resto.
    pub fn translate(&self, code: KeyCode) -> KeyCode {
        let KeyCode::Char(pressed) = code else {
            return code;
        };
        let mut actions = ACTIONS.iter().map(|(default, _)| *default);
        if let Some(default) = actions.clone().find(|key| self.current(*key) == pressed) {
            KeyCode::Char(default)
        } else if actions.any(|default| default == pressed) {
            // Su acción se movió a otra tecla.
            KeyCode::Null
        } else {
            code
        }
    }

    /// Escribe una indicación como "c m e" o "x / Supr" con las teclas actuales.
    pub fn show(&self, hint: &str) -> String {
        let tokens: Vec<_> = hint.split(' ').collect();
        let shown = tokens.iter().map(|token| {
            let mut chars = token.chars();
            match (chars.next(), chars.next()) {
                // Entre varias teclas, la barra solo las separa.
                (Some('/'), None) if tokens.len() > 1 => "/".into(),
                (Some(key), None) if ACTIONS.iter().any(|(other, _)| *other == key) => {
                    key_name(self.current(key))
                }
                _ if *token == "Espacio" => key_name(self.current(' ')),
                _ => (*token).to_owned(),
            }
        });
        shown.collect::<Vec<_>>().join(" ")
    }
}
