//! Lo que el usuario cambia a su gusto desde la propia aplicación: secciones, columnas y teclas.

use std::{collections::BTreeMap, fs, path::Path};

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::{activity::alerts::AlertPrefs, settings::theme::Look};

mod choices;
mod items;
mod keys;

pub use choices::{Choices, Item};
pub use items::{ProcessColumn, Section};
pub use keys::{ACTIONS, Keys, key_name};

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
mod tests;
