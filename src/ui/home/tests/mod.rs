//! Pruebas de la interfaz entera, con teclas y pantallas como las del usuario.

use std::sync::mpsc::{self, Receiver};

use chrono::TimeDelta;
use crossterm::event::KeyCode;
use pretty_assertions::assert_eq;
use ratatui::backend::TestBackend;

use super::*;
use crate::{
    settings::customize::Item,
    system::{
        care::maintenance,
        model::{DiskInfo, HostInfo, NetworkInfo, ProcessInfo},
        programs::{priority::Priority, services::ServiceState, startup::Approval},
    },
};

mod care;
mod customize;
mod equipment;
mod lists;
mod mouse;
mod processes;
mod timeline;

fn process(pid: u32, name: &str, cpu: f32, memory: u64) -> ProcessInfo {
    ProcessInfo {
        pid,
        name: name.into(),
        user: Some("ana".into()),
        cpu,
        memory,
        start_time: 100,
        ..Default::default()
    }
}

fn target(pid: u32) -> Target {
    Target {
        pid,
        start_time: 100,
    }
}

fn snapshot(processes: Vec<ProcessInfo>) -> Snapshot {
    Snapshot {
        processes,
        cpu: 42.0,
        cores: vec![10.0, 95.0],
        memory_used: 8 << 30,
        memory_total: 16 << 30,
        uptime: 90_061,
        disks: vec![DiskInfo {
            mount: "C:\\".into(),
            file_system: "NTFS".into(),
            total: 100 << 30,
            available: 25 << 30,
            ..Default::default()
        }],
        networks: vec![NetworkInfo {
            name: "Ethernet".into(),
            down_rate: 2048.0,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn home() -> (Home, Receiver<Command>) {
    let (commands, command_rx) = mpsc::channel();
    let (_, messages) = mpsc::channel();
    let host = HostInfo {
        name: "equipo".into(),
        cpu: "Procesador de prueba".into(),
        ..Default::default()
    };
    let monitor = Monitor {
        commands,
        messages,
        host,
    };
    let mut home = Home::with_monitor(monitor, Look::default());
    home.record(
        Local::now(),
        snapshot(vec![
            process(10, "chrome.exe", 5.0, 300),
            process(20, "Code.exe", 30.0, 200),
            process(30, "explorer.exe", 1.0, 900),
        ]),
    );
    home.services = vec![Service {
        name: "Spooler".into(),
        description: "Cola de impresión".into(),
        state: ServiceState::Running,
        pid: Some(77),
    }];
    home.startup = vec![StartupItem {
        name: "Discord".into(),
        command: "Update.exe".into(),
        origin: "Usuario",
        enabled: false,
        approval: Approval {
            machine: false,
            list: "Run",
            value: "Discord".into(),
        },
    }];
    (home, command_rx)
}

fn press(home: &mut Home, code: KeyCode) {
    home.handle_key_event(KeyEvent::new(code, KeyModifiers::NONE))
        .unwrap();
}

fn type_text(home: &mut Home, text: &str) {
    for c in text.chars() {
        press(home, KeyCode::Char(c));
    }
}

fn current(home: &Home) -> Option<u32> {
    home.processes.current(&home.snapshot).map(|p| p.pid)
}

/// PID de cada fila, recorriendo la lista desde el principio.
fn order(home: &mut Home) -> Vec<u32> {
    press(home, KeyCode::Home);
    let mut pids = Vec::new();
    while let Some(pid) = current(home).filter(|pid| !pids.contains(pid)) {
        pids.push(pid);
        press(home, KeyCode::Down);
    }
    press(home, KeyCode::Home);
    pids
}

fn render(home: &mut Home, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| home.draw(frame, frame.area()).unwrap())
        .unwrap();
    terminal.backend().to_string()
}

#[test]
fn every_section_shows_its_data() {
    let (mut home, _rx) = home();
    for (key, texts) in [
        ('1', ["Code.exe", "30.0%", "Memoria 50%"]),
        ('2', ["Procesador de prueba", "Disco C:\\", "Ethernet"]),
        ('3', ["Discord", "Desactivado", "Update.exe"]),
        ('4', ["Optimizar", "Plan de energía", "Qué hacer"]),
        ('5', ["Mantenimiento", "Hacerlo todo ahora", "a mano"]),
        (
            '6',
            [
                "Sin conexiones",
                "Con quién habla",
                "requiere administrador",
            ],
        ),
        ('7', ["Almacenamiento", "C:\\", "Enter para ver"]),
        ('8', ["Grabación", "Todo tranquilo", "aprendiendo"]),
        ('9', ["Equipo", "Revisando los componentes", "Detalle"]),
    ] {
        press(&mut home, KeyCode::Char(key));
        let screen = render(&mut home, 120, 35);
        for text in texts {
            assert!(screen.contains(text), "falta {text}:\n{screen}");
        }
    }
    for _ in 0..4 {
        press(&mut home, KeyCode::Tab);
    }
    assert_eq!(home.section, Section::Processes);
    press(&mut home, KeyCode::BackTab);
    assert_eq!(home.section, Section::System);
    // La décima no tiene número, pero se llega con las flechas.
    let screen = render(&mut home, 120, 35);
    for text in ["@equipo", "75%", "catppuccin"] {
        assert!(screen.contains(text), "falta {text}:\n{screen}");
    }
    // Usuarios no se ve de fábrica, pero sigue ahí.
    home.section = Section::Users;
    let screen = render(&mut home, 120, 35);
    assert!(
        screen.contains("ana") && screen.contains("36.0%"),
        "{screen}"
    );
}

/// Un minuto y medio con un pico de `cargo.exe`, que ya se cerró.
fn recorded_home() -> (Home, Receiver<Command>) {
    let (mut home, rx) = home();
    home.timeline = Timeline::default();
    home.insights = Insights::new(None);
    let start: DateTime<Local> = DateTime::from_timestamp(1_000_000, 0).unwrap().into();
    for second in 0..90 {
        let mut processes = vec![process(20, "Code.exe", 3.0, 200)];
        let busy = (40..60).contains(&second);
        if busy {
            processes.push(process(50, "cargo.exe", 70.0, 500));
        }
        let mut now = snapshot(processes);
        now.cpu = if busy { 75.0 } else { 5.0 };
        home.record(start + TimeDelta::seconds(second), now);
    }
    (home, rx)
}

#[test]
fn footer_always_offers_help_and_exit() {
    let (mut home, _rx) = home();
    for width in [40, 80, 120] {
        let screen = render(&mut home, width, 30);
        assert!(screen.contains("? ayuda  q salir"), "{screen}");
    }
}

#[test]
fn draws_everything_at_any_size() {
    let (mut home, _rx) = home();
    press(&mut home, KeyCode::Enter);
    let dialogs = [
        Input::Normal,
        Input::Help,
        Input::Customize,
        Input::ConfirmFix(Fix::CleanTemporary),
        Input::ConfirmCare(maintenance::all_jobs()),
        Input::ConfirmService {
            name: "Spooler".into(),
            description: "Cola de impresión".into(),
            action: ServiceAction::Restart,
        },
        Input::ConfirmKill {
            name: "csrss.exe".into(),
            targets: vec![target(1), target(2)],
            warning: Some("Aviso"),
        },
    ];
    for (index, (width, height)) in [(1, 1), (5, 3), (20, 8), (60, 18), (140, 20), (300, 100)]
        .into_iter()
        .enumerate()
    {
        home.show((index % 2 == 0).then_some(0));
        for &section in Section::ALL {
            for gap in 0..=2 {
                for input in &dialogs {
                    home.section = section;
                    home.look.gap = gap;
                    home.look.bar_below = gap == 1;
                    home.input = input.clone();
                    home.fullscreen = !home.fullscreen;
                    render(&mut home, width, height);
                }
            }
        }
    }
}
