//! Qué hace cada tecla.

use chrono::TimeDelta;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{Home, Input, Tone};
use crate::{
    settings::customize::Section,
    system::{
        care::{
            maintenance::{self, Job},
            optimize::Fix,
        },
        hardware::storage,
        monitor::Command,
        notify::Alert,
        programs::services::ServiceAction,
    },
    ui::sections::{care::Progress, storage::Request},
};

impl Home {
    pub(super) fn on_section_key(&mut self, code: KeyCode) {
        match self.section {
            Section::Processes => self.processes.on_key(code, &self.snapshot),
            Section::Performance => self.performance.on_key(code, &self.snapshot),
            Section::Startup => self.startup_view.on_key(code),
            Section::Users => self.users_view.on_key(code),
            Section::Services => self.services_view.on_key(code),
            Section::Story => self.story.on_key(code),
            Section::Archive => self.archive_view.on_key(code),
            Section::Health => self.health_view.on_key(code),
            Section::Care => self.on_care_key(code),
            Section::Network => self.on_network_key(code),
            Section::Storage => self.on_storage_key(code),
            Section::Optimize => self.optimize_view.on_key(code),
            Section::System => {}
        }
    }

    pub(super) fn on_normal_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char(c @ '1'..='9') => {
                let index = c as usize - '1' as usize;
                if let Some(section) = self.prefs.sections.visible().get(index) {
                    self.section = *section;
                }
            }
            // En el Historial, las flechas cambian de día.
            KeyCode::Left | KeyCode::Right if self.section == Section::Archive => {
                self.on_section_key(code);
            }
            // Dentro de un disco, entran y salen de las carpetas. Al comparar, cambian los minutos.
            KeyCode::Left | KeyCode::Right | KeyCode::Esc
                if (self.section == Section::Storage && self.storage_view.is_open())
                    || (self.section == Section::Story && self.story.is_comparing()) =>
            {
                self.on_section_key(code);
            }
            // En el árbol, las flechas abren y cierran ramas.
            KeyCode::Left | KeyCode::Right
                if self.section == Section::Processes && self.processes.tree =>
            {
                self.on_section_key(code);
            }
            KeyCode::Tab | KeyCode::Right => self.step_section(true),
            KeyCode::BackTab | KeyCode::Left => self.step_section(false),
            KeyCode::Char('/') => {
                if self.filter().is_some() {
                    self.input = Input::Filter;
                }
            }
            KeyCode::Char('?') | KeyCode::F(1) => self.input = Input::Help,
            KeyCode::Char('t') => self.input = Input::Customize,
            KeyCode::Char('f') => self.fullscreen = !self.fullscreen,
            KeyCode::Char(' ') => {
                self.paused = !self.paused;
                self.send(Command::Pause(self.paused));
            }
            KeyCode::Char(c @ (',' | '.' | '<' | '>')) => {
                self.travel(TimeDelta::seconds(match c {
                    ',' => -5,
                    '.' => 5,
                    '<' => -60,
                    _ => 60,
                }));
            }
            KeyCode::Char('0') => self.show(None),
            KeyCode::Enter if self.section == Section::Story && self.story.is_comparing() => {
                if let Some(name) = self.story.compared_app().map(str::to_owned) {
                    self.show_app(name);
                }
            }
            KeyCode::Enter if self.section == Section::Story => self.revisit(),
            KeyCode::Char('b') if self.section == Section::Processes => self.change_priority(),
            KeyCode::Char('x') | KeyCode::Delete
                if self.section == Section::Processes && self.moment.is_some() =>
            {
                let text = "Estás viendo el pasado. Pulsa 0 para volver a ahora y finalizar";
                self.status = Some((text.into(), Tone::Warning));
            }
            KeyCode::Char('x') | KeyCode::Delete if self.section == Section::Processes => {
                self.ask_kill();
            }
            KeyCode::Enter if self.section == Section::Startup => self.toggle_startup(),
            KeyCode::Enter if self.section == Section::Optimize => self.ask_fix(),
            KeyCode::Char(c @ ('i' | 'd' | 'r')) if self.section == Section::Services => {
                self.ask_service(match c {
                    'i' => ServiceAction::Start,
                    'd' => ServiceAction::Stop,
                    _ => ServiceAction::Restart,
                });
            }
            KeyCode::Esc if self.section == Section::Processes && self.processes.details => {
                self.processes.details = false;
            }
            KeyCode::Esc if self.filter().is_none_or(|filter| filter.is_empty()) => self.show(None),
            KeyCode::Esc => self.edit_filter(String::clear),
            code => self.on_section_key(code),
        }
    }

    pub(super) fn on_care_key(&mut self, code: KeyCode) {
        let today = maintenance::today();
        let changed = match (self.care_view.task(), code) {
            (None, KeyCode::Enter) => {
                self.ask_care(maintenance::all_jobs());
                return;
            }
            (Some(task), KeyCode::Enter) if let Some(job) = task.job => {
                let pending = matches!(
                    self.jobs.get(&job),
                    Some(Progress::Done(Ok(finding))) if !finding.fine
                );
                if job == Job::Updates && pending {
                    self.send(Command::Apply(Fix::OpenSettings(
                        "ms-settings:windowsupdate",
                    )));
                    // Al volver, lo útil es buscar otra vez.
                    self.jobs.remove(&job);
                } else if job == Job::Windows && self.care.is_damaged() {
                    self.ask_care(vec![Job::Repair]);
                } else {
                    self.ask_care(vec![job]);
                }
                return;
            }
            (Some(task), KeyCode::Enter) => self.care.mark(task, today),
            (Some(task), KeyCode::Char('-')) => self.care.shift(task, false, today),
            (Some(task), KeyCode::Char('+')) => self.care.shift(task, true, today),
            (Some(task), KeyCode::Backspace) => self.care.forget(task),
            _ => {
                self.care_view.on_key(code);
                return;
            }
        };
        if let Err(error) = changed {
            self.status = Some((error, Tone::Bad));
        }
    }

    pub(super) fn on_storage_key(&mut self, code: KeyCode) {
        match self.storage_view.on_key(code, &self.snapshot.disks) {
            Some(Request::Scan(disk, cancel)) => self.send(Command::Scan(disk, cancel)),
            Some(Request::Reveal(path)) => {
                if let Err(error) = storage::reveal(&path) {
                    self.status = Some((format!("No se pudo abrir: {error}"), Tone::Bad));
                }
            }
            None => {}
        }
    }

    pub(super) fn on_network_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('n') => {
                let addresses = self.network_view.ask_names(&self.connections);
                if !addresses.is_empty() {
                    self.send(Command::Resolve(addresses));
                }
            }
            KeyCode::Enter => {
                if let Some(name) = self.network_view.current().cloned() {
                    self.show(None);
                    self.show_app(name);
                }
            }
            _ => self.network_view.on_key(code),
        }
    }

    pub(super) fn on_filter_key(&mut self, key: KeyEvent) {
        // En Windows, AltGr llega como Ctrl+Alt y sí escribe un carácter.
        let shortcut = key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Enter => self.input = Input::Normal,
            KeyCode::Esc => {
                self.input = Input::Normal;
                self.edit_filter(String::clear);
            }
            KeyCode::Backspace => self.edit_filter(|filter| {
                filter.pop();
            }),
            KeyCode::Char(c) if !shortcut => self.edit_filter(|filter| filter.push(c)),
            KeyCode::Char(_) => {}
            code => self.on_section_key(code),
        }
    }

    pub(super) fn on_customize_key(&mut self, code: KeyCode) {
        let config = &self.appearance;
        let close = self
            .customize
            .on_key(code, &mut self.look, &mut self.prefs, config);
        self.apply_prefs();
        if std::mem::take(&mut self.customize.test_alert) {
            self.announce(&Alert {
                title: "Aviso de prueba".into(),
                body: "Así te avisará crazyterm cuando algo necesite tu atención.".into(),
            });
        }
        if !close {
            return;
        }
        self.input = Input::Normal;
        let saved = match (&self.look_path, &self.prefs_path) {
            (Some(look), Some(prefs)) => self
                .look
                .save(&self.appearance, look)
                .and_then(|()| self.prefs.save(prefs, &self.look)),
            _ => Ok(()),
        };
        if let Err(error) = saved {
            let text = format!("No se pudo guardar la personalización: {error}");
            self.status = Some((text, Tone::Bad));
        }
    }

    /// Respuesta a un diálogo que pide confirmación.
    pub(super) fn on_dialog_key(&mut self, code: KeyCode) {
        match self.input.clone() {
            Input::ConfirmCare(jobs) => match code {
                KeyCode::Char('s' | 'S' | 'y' | 'Y') => {
                    self.input = Input::Normal;
                    self.start_care(jobs);
                }
                KeyCode::Char('n' | 'N' | 'q') | KeyCode::Esc => self.input = Input::Normal,
                _ => {}
            },
            Input::ConfirmFix(fix) => match code {
                KeyCode::Char('s' | 'S' | 'y' | 'Y') => {
                    self.input = Input::Normal;
                    self.status = Some(("Aplicando el cambio…".into(), Tone::Warning));
                    self.send(Command::Apply(fix));
                }
                KeyCode::Char('n' | 'N' | 'q') | KeyCode::Esc => self.input = Input::Normal,
                _ => {}
            },
            Input::ConfirmService { name, action, .. } => match code {
                KeyCode::Char('s' | 'S' | 'y' | 'Y') => {
                    self.input = Input::Normal;
                    self.control_service(name, action);
                }
                KeyCode::Char('n' | 'N' | 'q') | KeyCode::Esc => self.input = Input::Normal,
                _ => {}
            },
            Input::ConfirmKill { mut targets, .. } => match code {
                KeyCode::Char('s' | 'S' | 'y' | 'Y') => {
                    self.input = Input::Normal;
                    targets.truncate(1);
                    self.send(Command::Kill(targets));
                }
                KeyCode::Char('g' | 'G') if targets.len() > 1 => {
                    self.input = Input::Normal;
                    self.status = Some(("Finalizando el grupo…".into(), Tone::Warning));
                    self.send(Command::Kill(targets));
                }
                KeyCode::Char('n' | 'N' | 'q') | KeyCode::Esc => self.input = Input::Normal,
                _ => {}
            },
            Input::Normal | Input::Filter | Input::Customize | Input::Help => {}
        }
    }

    pub(super) fn step_section(&mut self, forward: bool) {
        let sections = self.prefs.sections.visible();
        let current = sections.iter().position(|other| *other == self.section);
        let step = if forward { 1 } else { sections.len() - 1 };
        self.section = sections[(current.unwrap_or(0) + step) % sections.len()];
    }
}
