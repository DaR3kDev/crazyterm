//! Temas y opciones de apariencia.

use std::{collections::BTreeMap, fs, path::Path, str::FromStr};

use color_eyre::eyre::{bail, eyre};
use ratatui::{style::Color, widgets::BorderType};
use serde::{Deserialize, Serialize};
use tracing::warn;

pub const MAX_GAP: u16 = 2;
const CUSTOM: &str = "personalizado";

/// Colores que se pueden cambiar, con su nombre en la configuración y para qué sirven.
pub const COLORS: [(&str, &str); 11] = [
    ("accent", "Principal"),
    ("accent2", "Secundario"),
    ("text", "Texto"),
    ("muted", "Texto secundario"),
    ("base", "Fondo"),
    ("surface", "Fila elegida"),
    ("border", "Bordes"),
    ("on_accent", "Texto sobre principal"),
    ("green", "Bien"),
    ("yellow", "Atención"),
    ("red", "Mal"),
];

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub name: &'static str,
    pub base: Color,
    /// Fondo de la fila seleccionada.
    pub surface: Color,
    pub border: Color,
    pub muted: Color,
    pub text: Color,
    /// Texto sobre `accent`.
    pub on_accent: Color,
    /// `accent` y `accent2` forman el degradado de bordes y gráficas.
    pub accent: Color,
    pub accent2: Color,
    pub green: Color,
    pub yellow: Color,
    pub red: Color,
}

const fn hex(rgb: u32) -> Color {
    Color::Rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// Colores en el orden de los campos de `Theme`, sin `on_accent`, que es el fondo.
const fn theme(name: &'static str, c: [u32; 10]) -> Theme {
    Theme {
        name,
        base: hex(c[0]),
        surface: hex(c[1]),
        border: hex(c[2]),
        muted: hex(c[3]),
        text: hex(c[4]),
        on_accent: hex(c[0]),
        accent: hex(c[5]),
        accent2: hex(c[6]),
        green: hex(c[7]),
        yellow: hex(c[8]),
        red: hex(c[9]),
    }
}

#[rustfmt::skip]
const THEMES: [Theme; 9] = [
    theme("catppuccin", [0x1e1e2e, 0x313244, 0x45475a, 0x9399b2, 0xcdd6f4, 0xcba6f7, 0x89b4fa, 0xa6e3a1, 0xf9e2af, 0xf38ba8]),
    theme("tokyo-night", [0x1a1b26, 0x292e42, 0x3b4261, 0x7a83ad, 0xc0caf5, 0x7aa2f7, 0x7dcfff, 0x9ece6a, 0xe0af68, 0xf7768e]),
    theme("gruvbox", [0x282828, 0x3c3836, 0x504945, 0xa89984, 0xebdbb2, 0xfe8019, 0xfabd2f, 0xb8bb26, 0xfabd2f, 0xfb4934]),
    theme("nord", [0x2e3440, 0x3b4252, 0x4c566a, 0x97a3b8, 0xeceff4, 0x88c0d0, 0x81a1c1, 0xa3be8c, 0xebcb8b, 0xd57780]),
    theme("dracula", [0x282a36, 0x44475a, 0x565a75, 0x8f9bc8, 0xf8f8f2, 0xbd93f9, 0xff79c6, 0x50fa7b, 0xf1fa8c, 0xff5555]),
    theme("rose-pine", [0x191724, 0x26233a, 0x403d52, 0x908caa, 0xe0def4, 0xebbcba, 0xc4a7e7, 0x9ccfd8, 0xf6c177, 0xeb6f92]),
    theme("everforest", [0x2d353b, 0x3d484d, 0x4f585e, 0x9da9a0, 0xd3c6aa, 0xa7c080, 0x83c092, 0xa7c080, 0xdbbc7f, 0xe67e80]),
    theme("cyan-verde", [0x0f1416, 0x1c2529, 0x2f3b40, 0x82949b, 0xdfe9ec, 0x33ccff, 0x00ff99, 0x5fe3a1, 0xffd166, 0xff6b81]),
    // Usa los colores que ya tenga configurados la terminal.
    Theme {
        name: "terminal",
        base: Color::Reset,
        surface: Color::DarkGray,
        border: Color::DarkGray,
        muted: Color::Gray,
        text: Color::Reset,
        on_accent: Color::Black,
        accent: Color::Cyan,
        accent2: Color::Blue,
        green: Color::Green,
        yellow: Color::Yellow,
        red: Color::Red,
    },
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BorderStyle {
    #[default]
    Rounded,
    Plain,
    Double,
    Thick,
}

impl BorderStyle {
    const ALL: [Self; 4] = [Self::Rounded, Self::Plain, Self::Double, Self::Thick];

    pub fn label(self) -> &'static str {
        match self {
            Self::Rounded => "redondeados",
            Self::Plain => "rectos",
            Self::Double => "dobles",
            Self::Thick => "gruesos",
        }
    }
}

impl From<BorderStyle> for BorderType {
    fn from(style: BorderStyle) -> Self {
        match style {
            BorderStyle::Rounded => Self::Rounded,
            BorderStyle::Plain => Self::Plain,
            BorderStyle::Double => Self::Double,
            BorderStyle::Thick => Self::Thick,
        }
    }
}

/// Sección `appearance` del archivo de configuración.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    pub theme: String,
    pub border: BorderStyle,
    pub gap: u16,
    pub transparent: bool,
    /// Colores que sustituyen a los del tema, por nombre de campo.
    pub colors: BTreeMap<String, String>,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            theme: "catppuccin".into(),
            border: BorderStyle::Rounded,
            gap: 1,
            transparent: false,
            colors: BTreeMap::new(),
        }
    }
}

/// Lo elegido desde la aplicación. Vale mientras no cambie la configuración de la que partió.
#[derive(Debug, Serialize, Deserialize)]
struct Saved {
    config: AppearanceConfig,
    theme: String,
    border: BorderStyle,
    gap: u16,
    transparent: bool,
    #[serde(default)]
    bar_below: bool,
}

#[derive(Debug, Clone)]
pub struct Look {
    pub theme: Theme,
    pub border: BorderStyle,
    pub gap: u16,
    pub transparent: bool,
    /// La barra de secciones, abajo en vez de arriba.
    pub bar_below: bool,
    themes: Vec<Theme>,
    /// El tema elegido, sin los colores cambiados desde la aplicación.
    original: Theme,
    custom: BTreeMap<String, Color>,
}

impl Default for Look {
    fn default() -> Self {
        Self::from_config(&AppearanceConfig::default()).expect("la apariencia base es válida")
    }
}

impl Look {
    pub fn from_config(config: &AppearanceConfig) -> color_eyre::Result<Self> {
        let mut themes = THEMES.to_vec();
        let Some(mut theme) = themes.iter().find(|t| t.name == config.theme).cloned() else {
            let names: Vec<_> = THEMES.iter().map(|theme| theme.name).collect();
            bail!(
                "no existe el tema \"{}\"; los disponibles son: {}",
                config.theme,
                names.join(", ")
            );
        };
        if !config.colors.is_empty() {
            theme.name = CUSTOM;
            for (field, value) in &config.colors {
                let color = Color::from_str(value)
                    .map_err(|_| eyre!("el color \"{value}\" de \"{field}\" no es válido"))?;
                *theme
                    .field(field)
                    .ok_or_else(|| eyre!("el tema no tiene ningún color llamado \"{field}\""))? =
                    color;
            }
            themes.insert(0, theme.clone());
        }
        Ok(Self {
            original: theme.clone(),
            custom: BTreeMap::new(),
            theme,
            border: config.border,
            gap: config.gap.min(MAX_GAP),
            transparent: config.transparent,
            bar_below: false,
            themes,
        })
    }

    pub fn load(config: &AppearanceConfig, path: &Path) -> color_eyre::Result<Self> {
        let mut look = Self::from_config(config)?;
        let saved = fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<Saved>(&text).ok())
            .filter(|saved| saved.config == *config);
        if let Some(saved) = saved
            && let Some(theme) = look.themes.iter().find(|t| t.name == saved.theme)
        {
            look.original = theme.clone();
            look.theme = theme.clone();
            look.border = saved.border;
            look.gap = saved.gap.min(MAX_GAP);
            look.transparent = saved.transparent;
            look.bar_below = saved.bar_below;
        }
        Ok(look)
    }

    pub fn save(&self, config: &AppearanceConfig, path: &Path) -> color_eyre::Result<()> {
        let saved = Saved {
            config: config.clone(),
            theme: self.theme.name.into(),
            border: self.border,
            gap: self.gap,
            transparent: self.transparent,
            bar_below: self.bar_below,
        };
        fs::write(path, serde_json::to_string_pretty(&saved)?).inspect_err(|error| {
            warn!("no se pudo guardar la apariencia: {error}");
        })?;
        Ok(())
    }

    pub fn cycle_theme(&mut self, forward: bool) {
        self.original = cycle(&self.themes, &self.original, forward);
        self.apply_colors();
    }

    /// Los colores propios se conservan al cambiar de tema.
    fn apply_colors(&mut self) {
        self.theme = self.original.clone();
        for (field, color) in &self.custom {
            if let Some(target) = self.theme.field(field) {
                *target = *color;
            }
        }
    }

    pub fn set_color(&mut self, field: &str, value: &str) -> color_eyre::Result<()> {
        let color = Color::from_str(value).map_err(|_| eyre!("\"{value}\" no es un color"))?;
        if self.theme.field(field).is_none() {
            bail!("el tema no tiene ningún color llamado \"{field}\"");
        }
        self.custom.insert(field.into(), color);
        self.apply_colors();
        Ok(())
    }

    pub fn clear_color(&mut self, field: &str) {
        self.custom.remove(field);
        self.apply_colors();
    }

    pub fn color(&self, field: &str) -> Color {
        let color = self.theme.clone().field(field).copied();
        color.unwrap_or(self.theme.text)
    }

    pub fn is_custom(&self, field: &str) -> bool {
        self.custom.contains_key(field)
    }

    pub fn custom_colors(&self) -> BTreeMap<String, String> {
        let colors = self.custom.iter();
        colors
            .map(|(field, color)| (field.clone(), color.to_string()))
            .collect()
    }

    /// Vuelve a la apariencia de la configuración, sin tocar los colores propios.
    pub fn reset(&mut self, config: &AppearanceConfig) {
        // Ya se comprobó al arrancar que la configuración es válida.
        if let Ok(look) = Self::from_config(config) {
            let custom = std::mem::take(&mut self.custom);
            *self = Self { custom, ..look };
            self.apply_colors();
        }
    }

    pub fn cycle_border(&mut self, forward: bool) {
        self.border = cycle(&BorderStyle::ALL, &self.border, forward);
    }

    pub fn cycle_gap(&mut self, forward: bool) {
        let step = if forward { 1 } else { MAX_GAP };
        self.gap = (self.gap + step) % (MAX_GAP + 1);
    }

    /// Color según la carga, de 0 a 100.
    pub fn load_color(&self, usage: f32) -> Color {
        match usage {
            90.0.. => self.theme.red,
            70.0.. => self.theme.yellow,
            _ => self.theme.green,
        }
    }

    /// Punto del degradado entre los dos colores de acento, de 0 a 1.
    pub fn gradient(&self, position: f32) -> Color {
        mix(self.theme.accent, self.theme.accent2, position)
    }
}

impl Theme {
    fn field(&mut self, name: &str) -> Option<&mut Color> {
        Some(match name {
            "base" => &mut self.base,
            "surface" => &mut self.surface,
            "border" => &mut self.border,
            "muted" => &mut self.muted,
            "text" => &mut self.text,
            "on_accent" => &mut self.on_accent,
            "accent" => &mut self.accent,
            "accent2" => &mut self.accent2,
            "green" => &mut self.green,
            "yellow" => &mut self.yellow,
            "red" => &mut self.red,
            _ => return None,
        })
    }
}

fn cycle<T: Clone + PartialEq>(options: &[T], current: &T, forward: bool) -> T {
    let index = options.iter().position(|o| o == current).unwrap_or(0);
    let step = if forward { 1 } else { options.len() - 1 };
    options[(index + step) % options.len()].clone()
}

fn mix(from: Color, to: Color, position: f32) -> Color {
    let position = position.clamp(0.0, 1.0);
    match (from, to) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => {
            let channel = |a: u8, b: u8| {
                (f32::from(a) + (f32::from(b) - f32::from(a)) * position).round() as u8
            };
            Color::Rgb(channel(r1, r2), channel(g1, g2), channel(b1, b2))
        }
        // Los colores con nombre no se pueden mezclar.
        _ if position < 0.5 => from,
        _ => to,
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn mixes_colors() {
        assert_eq!(mix(hex(0x000000), hex(0xffffff), 0.0), hex(0x000000));
        assert_eq!(mix(hex(0x000000), hex(0xffffff), 1.0), hex(0xffffff));
        assert_eq!(mix(Color::Cyan, Color::Blue, 0.9), Color::Blue);
    }

    #[test]
    fn rejects_bad_configuration() {
        let config = |theme: &str, field: &str, value: &str| AppearanceConfig {
            theme: theme.into(),
            colors: [(field.to_owned(), value.to_owned())].into(),
            ..Default::default()
        };
        assert!(Look::from_config(&config("nada", "accent", "#ffffff")).is_err());
        assert!(Look::from_config(&config("nord", "nada", "#ffffff")).is_err());
        assert!(Look::from_config(&config("nord", "accent", "nada")).is_err());
        let look = Look::from_config(&config("nord", "accent", "#ff0000")).unwrap();
        assert_eq!(look.theme.accent, hex(0xff0000));
        assert_eq!(look.theme.name, CUSTOM);
    }

    #[test]
    fn cycling_visits_every_theme() {
        let mut look = Look::default();
        for theme in THEMES.iter().skip(1).chain(THEMES.iter().take(1)) {
            look.cycle_theme(true);
            assert_eq!(look.theme.name, theme.name);
        }
        look.cycle_theme(false);
        assert_eq!(look.theme.name, "terminal");
        look.gap = 0;
        look.cycle_gap(false);
        assert_eq!(look.gap, MAX_GAP);
    }

    #[test]
    fn saved_choice_lasts_until_the_config_changes() {
        let path = std::env::temp_dir().join(format!("crazyterm-test-{}.json", std::process::id()));
        let config = AppearanceConfig::default();
        let mut look = Look::from_config(&config).unwrap();
        look.cycle_theme(true);
        look.transparent = true;
        look.save(&config, &path).unwrap();

        let loaded = Look::load(&config, &path).unwrap();
        assert_eq!(loaded.theme.name, look.theme.name);
        assert!(loaded.transparent);

        let edited = AppearanceConfig {
            theme: "nord".into(),
            ..config
        };
        let loaded = Look::load(&edited, &path).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(loaded.theme.name, "nord");
        assert!(!loaded.transparent);
    }
}
