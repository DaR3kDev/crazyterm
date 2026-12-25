//! Raíz de la interfaz: barra superior, secciones, diálogos y atajos.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use chrono::{DateTime, Local};
use crossterm::event::{KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::prelude::*;

use crate::{
    activity::{
        alerts::{Alerts, Rule},
        archive::Archive,
        insights::Insights,
        recording::timeline::Timeline,
    },
    app::action::Action,
    settings::{
        config::{Config, get_data_dir},
        customize::{Prefs, Section},
        theme::{AppearanceConfig, Look},
    },
    system::{
        care::{
            maintenance::{self, Finding, Job, Log},
            optimize::{self, Check, Fix},
        },
        hardware::{health::Group, network::Connections},
        model::Snapshot,
        monitor::{Command, Message, Monitor, Target},
        notify::Alert,
        programs::{
            services::{Service, ServiceAction},
            startup::{Impact, StartupItem},
        },
    },
    ui::{
        Component,
        panels::customize::CustomizeView,
        sections::{
            archive::ArchiveView,
            care::{CareView, Jobs, Progress},
            health::{self, HealthView},
            lists::ListView,
            network::{Name, NetworkView},
            optimize::OptimizeView,
            performance::{History, PerformanceView},
            processes::ProcessesView,
            storage::StorageView,
            story::{self, StoryView},
            system,
        },
        widgets,
    },
};

mod actions;
mod bars;
mod dialogs;
mod keys;
mod mouse;
mod travel;

use actions::kill_status;

#[derive(Debug, Clone, PartialEq)]
enum Input {
    Normal,
    Filter,
    /// El proceso elegido y, detrás, los que cuelgan de él. Se fijan al abrir el diálogo.
    ConfirmKill {
        name: String,
        targets: Vec<Target>,
        warning: Option<&'static str>,
    },
    ConfirmService {
        name: String,
        description: String,
        action: ServiceAction,
    },
    ConfirmFix(Fix),
    ConfirmCare(Vec<Job>),
    Customize,
    Help,
}

#[derive(Clone, Copy)]
enum Tone {
    Good,
    Warning,
    Bad,
}

pub struct Home {
    monitor: Monitor,
    look: Look,
    appearance: AppearanceConfig,
    /// Dónde se recuerda la apariencia elegida.
    look_path: Option<PathBuf>,
    prefs: Prefs,
    prefs_path: Option<PathBuf>,
    customize: CustomizeView,
    snapshot: Snapshot,
    history: History,
    services: Vec<Service>,
    startup: Vec<StartupItem>,
    section: Section,
    processes: ProcessesView,
    performance: PerformanceView,
    startup_view: ListView,
    users_view: ListView,
    services_view: ListView,
    timeline: Timeline,
    insights: Insights,
    story: StoryView,
    archive: Archive,
    archive_view: ArchiveView,
    health: health::Report,
    health_view: HealthView,
    care: Log,
    care_view: CareView,
    connections: Connections,
    network_view: NetworkView,
    storage_view: StorageView,
    impacts: Vec<Impact>,
    last_click: Option<(Instant, Position)>,
    /// Tareas de mantenimiento en marcha o hechas desde que se abrió la aplicación.
    jobs: Jobs,
    alerts: Alerts,
    settings: optimize::Settings,
    optimize_view: OptimizeView,
    /// Problemas de salud que el usuario ya ha visto.
    seen_problems: usize,
    /// Momento de la grabación que se está viendo. `None`: el presente.
    moment: Option<u64>,
    /// Hasta qué suceso ha visto ya el usuario.
    seen: Option<u64>,
    input: Input,
    fullscreen: bool,
    paused: bool,
    status: Option<(String, Tone)>,
}

impl Home {
    pub fn new(interval: Duration, config: &Config) -> color_eyre::Result<Self> {
        let path = get_data_dir().join("appearance.json");
        let mut look = Look::load(&config.appearance, &path)?;
        let prefs_path = get_data_dir().join("customization.json");
        let prefs = Prefs::load(&prefs_path, &mut look);
        let mut home = Self::with_monitor(Monitor::spawn(interval)?, look);
        home.appearance = config.appearance.clone();
        home.look_path = Some(path);
        home.alerts = Alerts::load(get_data_dir());
        home.care = Log::load(get_data_dir().join("maintenance.json"));
        home.section = prefs.sections.visible()[0];
        home.prefs = prefs;
        home.prefs_path = Some(prefs_path);
        home.apply_prefs();
        home.insights = Insights::new(Some(get_data_dir().join("known-programs.json")));
        let history = Some(get_data_dir().join("history"));
        home.archive = Archive::new(history, config.history_days, interval);
        Ok(home)
    }

    fn with_monitor(monitor: Monitor, look: Look) -> Self {
        Self {
            monitor,
            look,
            appearance: AppearanceConfig::default(),
            look_path: None,
            prefs: Prefs::default(),
            prefs_path: None,
            customize: CustomizeView::default(),
            snapshot: Snapshot::default(),
            history: History::default(),
            services: Vec::new(),
            startup: Vec::new(),
            section: Section::Processes,
            processes: ProcessesView::default(),
            performance: PerformanceView::default(),
            startup_view: ListView::default(),
            users_view: ListView::default(),
            services_view: ListView::default(),
            timeline: Timeline::default(),
            insights: Insights::new(None),
            story: StoryView::default(),
            archive: Archive::new(None, 0, Duration::ZERO),
            archive_view: ArchiveView::default(),
            health: None,
            health_view: HealthView::default(),
            care: Log::default(),
            care_view: CareView::default(),
            connections: Connections::default(),
            network_view: NetworkView::default(),
            storage_view: StorageView::default(),
            impacts: Vec::new(),
            last_click: None,
            jobs: Jobs::new(),
            alerts: Alerts::default(),
            settings: optimize::Settings::default(),
            optimize_view: OptimizeView::default(),
            seen_problems: 0,
            moment: None,
            seen: None,
            input: Input::Normal,
            fullscreen: false,
            paused: false,
            status: None,
        }
    }

    fn receive(&mut self) {
        while let Ok(message) = self.monitor.messages.try_recv() {
            match message {
                Message::Snapshot(snapshot) => self.record(Local::now(), snapshot),
                Message::Inventory { services, startup } => {
                    self.services = services;
                    self.startup = startup;
                }
                Message::Done(result) => {
                    self.status = Some(match result {
                        Ok(text) => (text, Tone::Good),
                        Err(text) => (text, Tone::Bad),
                    });
                }
                Message::Impacts(impacts) => self.impacts = impacts,
                Message::Scanned(disk, scan) => self.storage_view.on_scan(disk, scan),
                Message::Network(connections) => self.connections = connections,
                Message::Resolved(address, name) => {
                    let name = name.map_or(Name::Unknown, Name::Found);
                    self.network_view.names.insert(address, name);
                }
                Message::Settings(settings) => self.settings = settings,
                Message::Maintained(job, result) => self.on_maintained(job, result),
                Message::Health(report) => {
                    self.health = Some(report);
                    // Si algo se arregla, un problema nuevo debe volver a avisar.
                    self.seen_problems = self.seen_problems.min(self.problems());
                    self.review_health(Local::now());
                }
                Message::Kill(outcomes) => self.status = Some(kill_status(&outcomes)),
            }
        }
    }

    fn announce(&mut self, alert: &Alert) {
        self.alerts.show(alert);
        self.status = Some((format!("{}. {}", alert.title, alert.body), Tone::Warning));
    }

    fn review_health(&mut self, at: DateTime<Local>) {
        let prefs = &self.prefs.alerts;
        let care = [self.care_group()];
        let mut alerts = Vec::new();
        // Si no se pudo leer, no se sabe si algo se arregló.
        if let Some(Ok(groups)) = &self.health {
            alerts.extend(self.alerts.review(at, Rule::Hardware, groups, prefs));
        }
        alerts.extend(self.alerts.review(at, Rule::Care, &care, prefs));
        for alert in &alerts {
            self.announce(alert);
        }
    }

    fn record(&mut self, at: DateTime<Local>, snapshot: Snapshot) {
        for alert in self.alerts.observe(at, &snapshot, &self.prefs.alerts) {
            self.announce(&alert);
        }
        self.timeline.record(at, &snapshot);
        self.insights.observe(at, &snapshot);
        self.archive.observe(at, &snapshot, &self.insights);
        if let Some(moment) = self.moment {
            // La pantalla no se mueve, salvo que ese momento ya se haya borrado.
            self.update_alive();
            if self.timeline.frame(moment).map(|frame| frame.id) != Some(moment) {
                self.show(Some(moment));
            }
            return;
        }
        self.history.push(&snapshot);
        self.snapshot = snapshot;
        self.processes.rebuild(&self.snapshot);
    }

    fn send(&mut self, command: Command) {
        if self.monitor.commands.send(command).is_err() {
            self.status = Some(("El monitor se detuvo".into(), Tone::Bad));
        }
    }

    /// Filtro de la sección actual, si admite uno.
    fn filter(&mut self) -> Option<&mut String> {
        match self.section {
            Section::Processes => Some(&mut self.processes.filter),
            Section::Startup => Some(&mut self.startup_view.filter),
            Section::Users => Some(&mut self.users_view.filter),
            Section::Services => Some(&mut self.services_view.filter),
            Section::Archive => Some(&mut self.archive_view.filter),
            Section::Network => Some(&mut self.network_view.filter),
            Section::Performance
            | Section::System
            | Section::Storage
            | Section::Story
            | Section::Health
            | Section::Care
            | Section::Optimize => None,
        }
    }

    fn edit_filter(&mut self, edit: impl FnOnce(&mut String)) {
        if let Some(filter) = self.filter() {
            edit(filter);
            self.processes.rebuild(&self.snapshot);
        }
    }

    /// Componentes que necesitan atención.
    fn problems(&self) -> usize {
        let groups = self.health.iter().flatten().flatten();
        let components = groups.flat_map(|group| &group.components);
        components.filter(|c| c.state.is_problem()).count()
    }

    /// Avisos que todavía no se han mirado.
    fn unseen(&self) -> usize {
        self.insights
            .events()
            .iter()
            .filter(|event| event.kind.is_warning() && Some(event.id) > self.seen)
            .count()
    }

    fn on_maintained(&mut self, job: Job, result: Result<Finding, String>) {
        let task = maintenance::TASKS.iter().find(|task| task.job == Some(job));
        if let (Some(task), Ok(Finding { fine: true, .. })) = (task, &result)
            && let Err(error) = self.care.mark(task, maintenance::today())
        {
            self.status = Some((error, Tone::Bad));
        }
        if let (Job::Windows, Ok(finding)) = (job, &result)
            && let Err(error) = self.care.set_damaged(!finding.fine)
        {
            self.status = Some((error, Tone::Bad));
        }
        self.jobs.insert(job, Progress::Done(result));
        if self.jobs.values().any(|other| *other == Progress::Running) {
            return;
        }
        let fine = |progress: &Progress| matches!(progress, Progress::Done(Ok(f)) if f.fine);
        self.status = Some(if self.jobs.values().all(fine) {
            ("Mantenimiento terminado".into(), Tone::Good)
        } else {
            let text = "Mantenimiento terminado: algo necesita tu atención";
            (text.into(), Tone::Warning)
        });
    }

    /// Tareas a las que ya se les pasó la fecha.
    fn due(&self) -> usize {
        let tasks = self.care_group().components;
        tasks.iter().filter(|c| c.state.is_problem()).count()
    }

    /// Tareas de mantenimiento, según lo que le pasa al equipo.
    fn care_group(&self) -> Group {
        let mut components = self
            .health
            .iter()
            .flatten()
            .flatten()
            .flat_map(|g| &g.components);
        let shutdowns = components.any(|c| c.name == "Estabilidad" && c.state.is_problem());
        self.care.group(maintenance::today(), shutdowns)
    }

    /// Lo que se puede mejorar ahora mismo, aunque se esté mirando el pasado.
    fn checks(&self) -> Vec<Check> {
        let latest = self.timeline.latest().filter(|_| self.moment.is_some());
        let latest = latest.map(|frame| frame.snapshot());
        let snapshot = latest.as_ref().unwrap_or(&self.snapshot);
        let hardware = match &self.health {
            Some(Ok(groups)) => groups.as_slice(),
            _ => &[],
        };
        optimize::review(snapshot, &self.startup, hardware, &self.settings)
    }

    fn apply_prefs(&mut self) {
        self.processes.columns = self.prefs.columns.visible();
        let sections = self.prefs.sections.visible();
        if !sections.contains(&self.section) {
            self.section = sections[0];
        }
    }

    fn draw_section(&mut self, frame: &mut Frame, area: Rect) {
        let (look, snapshot) = (&self.look, &self.snapshot);
        match self.section {
            Section::Processes => {
                self.processes
                    .draw(frame, area, look, snapshot, &self.history, self.fullscreen);
            }
            Section::Performance => self.performance.draw(
                frame,
                area,
                look,
                snapshot,
                &self.history,
                &self.monitor.host,
                self.fullscreen,
            ),
            Section::Startup => self.startup_view.draw_startup(
                frame,
                area,
                look,
                &self.startup,
                &snapshot.processes,
                &self.impacts,
            ),
            Section::Users => self.users_view.draw_users(frame, area, look, snapshot),
            Section::Services => {
                self.services_view
                    .draw_services(frame, area, look, &self.services);
            }
            Section::System => system::draw(frame, area, look, snapshot, &self.monitor.host),
            Section::Optimize => {
                let checks = self.checks();
                self.optimize_view.draw(frame, area, &self.look, &checks);
            }
            Section::Health => {
                self.seen_problems = self.problems();
                self.health_view.draw(frame, area, &self.look, &self.health);
            }
            Section::Storage => {
                self.storage_view
                    .draw(frame, area, &self.look, &self.snapshot.disks);
            }
            Section::Network => {
                let adapters = &self.snapshot.networks;
                self.network_view
                    .draw(frame, area, &self.look, &self.connections, adapters);
            }
            Section::Care => {
                let tasks = self.care_group().components;
                self.care_view.draw(
                    frame,
                    area,
                    &self.look,
                    &tasks,
                    &self.jobs,
                    self.care.is_damaged(),
                );
            }
            Section::Archive => {
                self.archive_view
                    .draw(frame, area, look, &mut self.archive, Local::now());
            }
            Section::Story => {
                self.seen = self.insights.events().back().map(|event| event.id);
                self.story.draw(
                    frame,
                    area,
                    look,
                    &self.timeline,
                    &self.insights,
                    self.moment,
                );
            }
        }
    }
}

impl Component for Home {
    fn captures_input(&self) -> bool {
        self.input != Input::Normal
    }

    fn handle_key_event(&mut self, key: KeyEvent) -> color_eyre::Result<Option<Action>> {
        self.status = None;
        match self.input {
            Input::Normal if key.modifiers.contains(KeyModifiers::CONTROL) => {}
            Input::Normal => self.on_normal_key(self.prefs.keys.translate(key.code)),
            Input::Filter => self.on_filter_key(key),
            Input::Customize => self.on_customize_key(key.code),
            Input::Help => self.input = Input::Normal,
            _ => self.on_dialog_key(key.code),
        }
        Ok(None)
    }

    fn handle_mouse_event(&mut self, mouse: MouseEvent) -> color_eyre::Result<Option<Action>> {
        let steps = match mouse.kind {
            MouseEventKind::ScrollUp => -3,
            MouseEventKind::ScrollDown => 3,
            MouseEventKind::Down(MouseButton::Left) => {
                return Ok(self.on_click(Position::new(mouse.column, mouse.row)));
            }
            _ => return Ok(None),
        };
        match self.input {
            Input::Normal | Input::Filter => self.walk(steps, Self::on_section_key),
            Input::Customize if !self.customize.is_editing() => {
                self.walk(steps, Self::on_customize_key);
            }
            _ => {}
        }
        Ok(None)
    }

    fn update(&mut self, action: Action) -> color_eyre::Result<Option<Action>> {
        if action == Action::Tick {
            self.receive();
        }
        Ok(None)
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) -> color_eyre::Result<()> {
        let theme = &self.look.theme;
        let mut style = Style::new().fg(theme.text);
        if !self.look.transparent {
            style = style.bg(theme.base);
        }
        frame.buffer_mut().set_style(area, style);

        let (gap_x, gap_y) = widgets::spacing(&self.look);
        // Al mirar el pasado, la grabación se ve desde cualquier sección.
        let show_strip =
            self.moment.is_some() && self.section != Section::Story && area.height >= 14;
        let [bar, body, strip, footer] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(if show_strip { 3 } else { 0 }),
            Constraint::Length(1),
        ])
        .spacing(gap_y)
        .areas(area.inner(Margin::new(gap_x, 0)));
        // La barra puede ir abajo, junto a las indicaciones, como en Waybar.
        let (bar, body, strip) = if self.look.bar_below {
            let shift = bar.height + gap_y;
            let up = |area: Rect| Rect {
                y: area.y.saturating_sub(shift).max(bar.y),
                ..area
            };
            let below = Rect {
                y: footer.y.saturating_sub(shift).max(bar.y),
                ..bar
            };
            (below, up(body), up(strip))
        } else {
            (bar, body, strip)
        };
        widgets::forget_clicks();
        self.draw_bar(frame, bar);
        self.draw_section(frame, body);
        if show_strip {
            let (look, timeline) = (&self.look, &self.timeline);
            story::draw_strip(frame, strip, look, timeline, &self.insights, self.moment);
        }
        self.draw_footer(frame, footer);

        match &self.input {
            Input::ConfirmKill {
                name,
                targets,
                warning,
            } => self.draw_kill_dialog(frame, name, targets, *warning),
            Input::ConfirmService {
                name,
                description,
                action,
            } => self.draw_service_dialog(frame, name, description, *action),
            Input::ConfirmFix(fix) => self.draw_fix_dialog(frame, *fix),
            Input::ConfirmCare(jobs) => self.draw_care_dialog(frame, jobs),
            Input::Customize => self.customize.draw(frame, &self.look, &self.prefs),
            Input::Help => self.draw_help(frame),
            Input::Normal | Input::Filter => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
