//! Ventanas que piden confirmación, y la ayuda.

use ratatui::prelude::*;

use super::Home;
use crate::{
    system::{
        care::{maintenance::Job, optimize::Fix},
        monitor::Target,
        programs::services::ServiceAction,
    },
    ui::widgets::dialog,
};

impl Home {
    pub(super) fn draw_kill_dialog(
        &self,
        frame: &mut Frame,
        name: &str,
        targets: &[Target],
        warning: Option<&str>,
    ) {
        let theme = &self.look.theme;
        let pid = targets.first().map_or(0, |target| target.pid);
        let mut lines = vec![
            Line::from(vec![
                "¿Finalizar ".into(),
                name.to_owned().bold(),
                format!(" (PID {pid})?").into(),
            ]),
            Line::from("Se perderá lo que no haya guardado.".fg(theme.muted)),
        ];
        if let Some(warning) = warning {
            lines.push(Line::from(warning.to_owned().fg(theme.red).bold()));
        }
        lines.push(Line::default());
        let mut keys = vec!["s".fg(theme.red).bold()];
        if targets.len() > 1 {
            keys.extend([
                " solo este   ".into(),
                "g".fg(theme.red).bold(),
                format!(" los {} del grupo   ", targets.len()).into(),
            ]);
        } else {
            keys.push(" finalizar   ".into());
        }
        keys.extend(["n".fg(theme.accent).bold(), " cancelar".into()]);
        lines.push(Line::from(keys));
        dialog(frame, &self.look, "Finalizar proceso", lines, theme.red);
    }

    pub(super) fn draw_service_dialog(
        &self,
        frame: &mut Frame,
        name: &str,
        description: &str,
        action: ServiceAction,
    ) {
        let theme = &self.look.theme;
        let verb = match action {
            ServiceAction::Start => "Iniciar",
            ServiceAction::Stop => "Detener",
            ServiceAction::Restart => "Reiniciar",
        };
        let lines = vec![
            Line::from(vec![
                format!("¿{verb} ").into(),
                name.to_owned().bold(),
                "?".into(),
            ]),
            Line::from(description.to_owned().fg(theme.muted)),
            Line::from("Puede afectar a Windows y a las apps que lo usan.".fg(theme.yellow)),
            Line::default(),
            Line::from(vec![
                "s".fg(theme.red).bold(),
                format!(" {}   ", verb.to_lowercase()).into(),
                "n".fg(theme.accent).bold(),
                " cancelar".into(),
            ]),
        ];
        let title = format!("{verb} servicio");
        dialog(frame, &self.look, &title, lines, theme.yellow);
    }

    pub(super) fn draw_care_dialog(&self, frame: &mut Frame, jobs: &[Job]) {
        let theme = &self.look.theme;
        let mut lines = vec![Line::from("crazyterm va a hacer esto:".bold())];
        for job in jobs {
            lines.push(Line::from(vec!["» ".fg(theme.accent), job.plan().into()]));
        }
        if jobs.iter().any(|job| job.needs_admin()) {
            lines.push(Line::default());
            let text = "Windows pedirá permiso de administrador una vez. Puede tardar varios \
                        minutos; mientras, sigue con lo tuyo.";
            lines.push(Line::from(text.fg(theme.muted)));
        }
        if jobs.contains(&Job::Repair) {
            let text =
                "Haz antes una copia de lo importante, y no apagues el equipo hasta que acabe.";
            lines.push(Line::from(text.fg(theme.yellow)));
        }
        lines.push(Line::default());
        lines.push(Line::from(vec![
            "s".fg(theme.accent).bold(),
            " empezar    ".into(),
            "n".fg(theme.accent).bold(),
            " cancelar".into(),
        ]));
        dialog(frame, &self.look, "Mantenimiento", lines, theme.accent);
    }

    pub(super) fn draw_fix_dialog(&self, frame: &mut Frame, fix: Fix) {
        let theme = &self.look.theme;
        let lines = vec![
            Line::from(vec!["¿Quieres ".into(), fix.label().bold(), "?".into()]),
            Line::from(fix.warning().unwrap_or_default().fg(theme.muted)),
            Line::default(),
            Line::from(vec![
                "s".fg(theme.accent).bold(),
                " sí    ".into(),
                "n".fg(theme.accent).bold(),
                " no".into(),
            ]),
        ];
        dialog(frame, &self.look, "Optimizar", lines, theme.accent);
    }

    pub(super) fn draw_help(&self, frame: &mut Frame) {
        let theme = &self.look.theme;
        let sections = format!("{} / Tab", self.section_keys());
        let keys = [
            (sections.as_str(), "cambiar de sección"),
            (", .", "retroceder o avanzar 5 segundos"),
            ("< >", "retroceder o avanzar 1 minuto"),
            ("0", "volver a ahora"),
            ("↑ ↓ / k j", "mover la selección"),
            ("RePág AvPág", "mover una página"),
            ("Inicio Fin", "ir al principio o al final"),
            ("/", "filtrar la lista"),
            ("→ ←", "abrir o cerrar una rama del árbol"),
            ("o", "abrir o cerrar todas las ramas"),
            ("a", "ver los procesos en árbol o en lista"),
            (
                "c m g e",
                "ordenar procesos por CPU, memoria, gráfica o E/S",
            ),
            ("n u p", "ordenar por nombre, usuario o PID"),
            ("", "(repetir la tecla invierte el orden)"),
            ("Enter", "detalles del proceso"),
            ("x / Supr", "finalizar el proceso o su grupo"),
            ("b", "bajar o devolver la prioridad al proceso y su grupo"),
            ("v", "en Qué pasó: comparar dos momentos"),
            ("← →", "en Almacenamiento: salir o entrar en una carpeta"),
            (
                "Ratón",
                "clic para elegir, doble clic para abrir, rueda para mover",
            ),
            ("Enter", "en Inicio: activar o desactivar"),
            ("i d r", "en Servicios: iniciar, detener, reiniciar"),
            ("← →", "en Historial: cambiar de periodo"),
            ("f", "ampliar la ventana principal"),
            ("t", "personalizar: colores, secciones, columnas y teclas"),
            ("Espacio", "pausar o reanudar"),
            ("Esc", "cerrar detalles o quitar el filtro"),
            ("q", "salir"),
        ];
        let lines = keys
            .iter()
            .map(|(key, label)| {
                let key = self.prefs.keys.show(key);
                Line::from(vec![
                    format!("{key:<17}").fg(theme.accent).bold(),
                    (*label).into(),
                ])
            })
            .collect();
        dialog(frame, &self.look, "Ayuda", lines, theme.accent);
    }
}
