//! Lo que el usuario cambia a su gusto desde la propia aplicación: secciones, columnas y teclas.

use std::{collections::BTreeMap, fs, path::Path};

use chrono::{DateTime, Local};
use crossterm::event::KeyCode;
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::{activity::alerts::AlertPrefs, settings::theme::Look};

/// Algo que se puede mostrar, ocultar y cambiar de sitio.
pub trait Item: Copy + PartialEq + 'static {
    const ALL: &'static [Self];

    /// Nombre con el que se guarda. No debe cambiar entre versiones.
    fn id(self) -> &'static str;
    fn label(self) -> &'static str;

    fn visible_by_default(self) -> bool {
        true
    }

    /// Si no se puede ocultar.
    fn required(self) -> bool {
        false
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Processes,
    Performance,
    Startup,
    Optimize,
    Care,
    Network,
    Storage,
    Story,
    Health,
    Archive,
    Services,
    System,
    Users,
}

impl Item for Section {
    const ALL: &'static [Self] = &[
        Self::Processes,
        Self::Performance,
        Self::Startup,
        Self::Optimize,
        Self::Care,
        Self::Network,
        Self::Storage,
        Self::Story,
        Self::Health,
        Self::Archive,
        Self::Services,
        Self::System,
        Self::Users,
    ];

    fn id(self) -> &'static str {
        match self {
            Self::Processes => "processes",
            Self::Performance => "performance",
            Self::Startup => "startup",
            Self::Optimize => "optimize",
            Self::Care => "maintenance",
            Self::Network => "network",
            Self::Storage => "storage",
            Self::Users => "users",
            Self::Services => "services",
            Self::System => "system",
            Self::Story => "story",
            Self::Archive => "history",
            Self::Health => "hardware",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Processes => "Procesos",
            Self::Performance => "Rendimiento",
            Self::Startup => "Inicio",
            Self::Optimize => "Optimizar",
            Self::Care => "Mantenimiento",
            Self::Network => "Red",
            Self::Storage => "Almacenamiento",
            Self::Users => "Usuarios",
            Self::Services => "Servicios",
            Self::System => "Sistema",
            Self::Story => "Qué pasó",
            Self::Archive => "Historial",
            Self::Health => "Equipo",
        }
    }

    /// Las teclas llegan hasta el 9: se esconde la que menos dice en un equipo personal.
    fn visible_by_default(self) -> bool {
        self != Self::Users
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessColumn {
    Pid,
    Name,
    User,
    Cpu,
    Memory,
    Gpu,
    Io,
    Read,
    Write,
    Uptime,
    Path,
}

impl Item for ProcessColumn {
    const ALL: &'static [Self] = &[
        Self::Pid,
        Self::Name,
        Self::User,
        Self::Cpu,
        Self::Memory,
        Self::Gpu,
        Self::Io,
        Self::Read,
        Self::Write,
        Self::Uptime,
        Self::Path,
    ];

    fn id(self) -> &'static str {
        match self {
            Self::Pid => "pid",
            Self::Name => "name",
            Self::User => "user",
            Self::Cpu => "cpu",
            Self::Memory => "memory",
            Self::Gpu => "gpu",
            Self::Io => "io",
            Self::Read => "read",
            Self::Write => "write",
            Self::Uptime => "uptime",
            Self::Path => "path",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Pid => "PID",
            Self::Name => "Nombre",
            Self::User => "Usuario",
            Self::Cpu => "CPU",
            Self::Memory => "Memoria",
            Self::Gpu => "Gráfica",
            Self::Io => "E/S",
            Self::Read => "Lectura",
            Self::Write => "Escritura",
            Self::Uptime => "Activo",
            Self::Path => "Ruta",
        }
    }

    fn visible_by_default(self) -> bool {
        !matches!(self, Self::Read | Self::Write | Self::Uptime | Self::Path)
    }

    fn required(self) -> bool {
        self == Self::Name
    }
}

/// Elementos en el orden elegido, y si cada uno se ve.
#[derive(Debug, Clone, PartialEq)]
pub struct Choices<T>(Vec<(T, bool)>);

impl<T: Item> Default for Choices<T> {
    fn default() -> Self {
        let all = T::ALL.iter();
        Self(all.map(|item| (*item, item.visible_by_default())).collect())
    }
}

impl<T: Item> Choices<T> {
    pub fn all(&self) -> &[(T, bool)] {
        &self.0
    }

    pub fn visible(&self) -> Vec<T> {
        let visible = self.0.iter().filter(|(_, visible)| *visible);
        visible.map(|(item, _)| *item).collect()
    }

    /// Devuelve `false` si ese elemento no se puede ocultar.
    pub fn toggle(&mut self, index: usize) -> bool {
        let last = self.visible().len() == 1;
        let Some((item, visible)) = self.0.get_mut(index) else {
            return false;
        };
        if *visible && (last || item.required()) {
            return false;
        }
        *visible = !*visible;
        true
    }

    /// Lo mueve un puesto y devuelve dónde quedó.
    pub fn shift(&mut self, index: usize, forward: bool) -> usize {
        let target = if forward {
            index + 1
        } else {
            index.saturating_sub(1)
        };
        if index.max(target) >= self.0.len() {
            return index;
        }
        self.0.swap(index, target);
        target
    }

    /// Vacío si no se cambió nada: así, lo que traiga una versión nueva aparece en su sitio.
    fn save(&self) -> Vec<(String, bool)> {
        if *self == Self::default() {
            return Vec::new();
        }
        let all = self.0.iter();
        all.map(|(item, visible)| (item.id().into(), *visible))
            .collect()
    }

    /// Ignora lo que no conoce. Lo que falte, como algo de una versión posterior, se pone detrás de lo
    /// que lo precede de fábrica.
    fn load(saved: &[(String, bool)]) -> Self {
        let mut choices: Vec<(T, bool)> = Vec::new();
        for (id, visible) in saved {
            let item = T::ALL.iter().find(|item| item.id() == id);
            if let Some(item) = item
                && choices.iter().all(|(other, _)| other != item)
            {
                choices.push((*item, *visible || item.required()));
            }
        }
        let mut previous = None;
        for (item, visible) in Self::default().0 {
            let find = |wanted: T| choices.iter().position(|(other, _)| *other == wanted);
            if find(item).is_none() {
                let place = previous
                    .and_then(find)
                    .map_or(choices.len(), |index| index + 1);
                choices.insert(place, (item, visible));
            }
            previous = Some(item);
        }
        if choices.iter().any(|(_, visible)| *visible) {
            Self(choices)
        } else {
            Self::default()
        }
    }
}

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
pub struct Keys(BTreeMap<char, char>);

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

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prefs {
    pub sections: Choices<Section>,
    pub columns: Choices<ProcessColumn>,
    pub keys: Keys,
    pub alerts: AlertPrefs,
}

/// Antes de existir Red se guardaba el orden aunque nadie lo hubiera cambiado.
fn is_old_default(saved: &[(String, bool)]) -> bool {
    const OLD: [&str; 11] = [
        "processes",
        "performance",
        "startup",
        "optimize",
        "maintenance",
        "services",
        "story",
        "history",
        "hardware",
        "system",
        "users",
    ];
    let old = OLD.iter().map(|id| (*id, *id != "users"));
    saved
        .iter()
        .map(|(id, visible)| (id.as_str(), *visible))
        .eq(old)
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    sections: Vec<(String, bool)>,
    columns: Vec<(String, bool)>,
    keys: BTreeMap<char, char>,
    colors: BTreeMap<String, String>,
    alerts: BTreeMap<String, Option<u32>>,
    silenced_until: Option<DateTime<Local>>,
}

impl Prefs {
    /// Lee lo guardado y aplica los colores a `look`. Lo que no se entienda se queda de fábrica.
    pub fn load(path: &Path, look: &mut Look) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        let saved: Saved = serde_json::from_str(&text).unwrap_or_else(|error| {
            warn!("personalización ilegible en {}: {error}", path.display());
            Saved::default()
        });
        for (field, value) in &saved.colors {
            if let Err(error) = look.set_color(field, value) {
                warn!("color ignorado: {error}");
            }
        }
        let mut keys = Keys::default();
        for (default, new) in saved.keys {
            if ACTIONS.iter().any(|(action, _)| *action == default)
                && let Err(error) = keys.bind(default, new)
            {
                warn!("tecla ignorada: {error}");
            }
        }
        Self {
            sections: if is_old_default(&saved.sections) {
                Choices::default()
            } else {
                Choices::load(&saved.sections)
            },
            columns: Choices::load(&saved.columns),
            keys,
            alerts: AlertPrefs::load(&saved.alerts, saved.silenced_until),
        }
    }

    pub fn save(&self, path: &Path, look: &Look) -> color_eyre::Result<()> {
        let saved = Saved {
            sections: self.sections.save(),
            columns: self.columns.save(),
            keys: self.keys.0.clone(),
            colors: look.custom_colors(),
            alerts: self.alerts.save(),
            silenced_until: self.alerts.silenced_until,
        };
        fs::write(path, serde_json::to_string_pretty(&saved)?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn keys_never_collide() {
        let mut keys = Keys::default();
        keys.bind('x', 'w').unwrap();
        assert_eq!(keys.translate(KeyCode::Char('w')), KeyCode::Char('x'));
        // La de antes deja de finalizar procesos.
        assert_eq!(keys.translate(KeyCode::Char('x')), KeyCode::Null);
        assert_eq!(keys.show("x / Supr"), "w / Supr");

        // Al pedir una ocupada, las dos acciones se intercambian.
        keys.bind('f', 'c').unwrap();
        assert_eq!((keys.current('f'), keys.current('c')), ('c', 'f'));
        assert_eq!(keys.show("c m e"), "f m e");
        for reserved in ['q', '1', 'j'] {
            assert!(keys.bind('f', reserved).is_err());
        }
        let mut current: Vec<_> = ACTIONS.iter().map(|(key, _)| keys.current(*key)).collect();
        current.sort_unstable();
        current.dedup();
        assert_eq!(current.len(), ACTIONS.len());

        keys.bind('f', 'f').unwrap();
        keys.bind('x', 'x').unwrap();
        assert_eq!(keys, Keys::default());
    }

    #[test]
    fn new_sections_appear_in_their_place() {
        let saved = |ids: &[(&str, bool)]| -> Vec<(String, bool)> {
            ids.iter()
                .map(|(id, visible)| ((*id).into(), *visible))
                .collect()
        };
        // El usuario puso Equipo primero: Red sigue a Mantenimiento, donde lo haya dejado.
        let own = saved(&[
            ("hardware", true),
            ("maintenance", true),
            ("processes", false),
        ]);
        let sections = Choices::<Section>::load(&own).visible();
        assert_eq!(sections[0], Section::Health);
        let care = sections.iter().position(|s| *s == Section::Care).unwrap();
        assert_eq!(sections[care + 1], Section::Network);
        assert!(!sections.contains(&Section::Processes));
        assert!(!is_old_default(&own));
        assert!(Choices::<Section>::default().save().is_empty());
    }

    #[test]
    fn something_always_stays_visible() {
        let mut sections = Choices::<Section>::default();
        for index in 0..Section::ALL.len() - 1 {
            sections.toggle(index);
        }
        assert_eq!(sections.visible(), [Section::System]);
        let mut columns = Choices::<ProcessColumn>::default();
        let name = columns.all().iter().position(|(item, _)| item.required());
        assert!(!columns.toggle(name.unwrap()));

        assert_eq!(sections.shift(0, false), 0);
        assert_eq!(sections.shift(0, true), 1);
        assert_eq!(sections.all()[1].0, Section::Processes);
        assert_eq!(sections.shift(12, true), 12);
    }

    #[test]
    fn choices_survive_a_restart_and_bad_files() {
        let path =
            std::env::temp_dir().join(format!("crazyterm-prefs-{}.json", std::process::id()));
        let mut look = Look::default();
        let mut prefs = Prefs::default();
        prefs.sections.toggle(3);
        prefs.sections.shift(0, true);
        prefs.columns.shift(1, true);
        prefs.keys.bind('x', 'w').unwrap();
        prefs.keys.bind('c', 'm').unwrap();
        look.set_color("accent", "#ff8800").unwrap();
        prefs.save(&path, &look).unwrap();

        let mut loaded = Look::default();
        assert_eq!(Prefs::load(&path, &mut loaded), prefs);
        assert_eq!(loaded.theme, look.theme);

        // Secciones desconocidas, repetidas o ausentes no rompen nada.
        let text = r#"{"sections":[["nada",true],["users",true],["users",false]],
            "colors":{"accent":"feo"},"keys":{"x":"1"}}"#;
        fs::write(&path, text).unwrap();
        let mut look = Look::default();
        let prefs = Prefs::load(&path, &mut look);
        assert_eq!(prefs.sections.all().len(), Section::ALL.len());
        assert_eq!(prefs.sections.visible()[0], Section::Users);
        assert_eq!(prefs.keys, Keys::default());
        assert_eq!(look.theme, Look::default().theme);

        fs::write(&path, "roto").unwrap();
        assert_eq!(Prefs::load(&path, &mut look), Prefs::default());
        fs::remove_file(&path).unwrap();
    }
}
