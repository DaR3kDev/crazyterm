use pretty_assertions::assert_eq;

use super::*;

#[test]
fn health_problems_are_flagged_and_explained() {
    let (mut home, _rx) = home();
    home.health = Some(Ok(crate::system::hardware::health::tests::sample()));
    assert!(render(&mut home, 160, 35).contains("9 Equipo ●1"));
    press(&mut home, KeyCode::Char('9'));
    let screen = render(&mut home, 160, 35);
    for text in [
        "1 necesita atención",
        "Se apagó de golpe 1 vez",
        "Pantallas azules",
        "ST2000",
    ] {
        assert!(screen.contains(text), "falta {text}:\n{screen}");
    }
    // Una vez visto, deja de llamar la atención.
    press(&mut home, KeyCode::Char('1'));
    assert!(!render(&mut home, 160, 35).contains("●1"));

    home.health = Some(Err("sin acceso".into()));
    press(&mut home, KeyCode::Char('9'));
    assert!(render(&mut home, 160, 35).contains("sin acceso"));
}

#[test]
fn performance_shows_the_gpu() {
    use crate::system::hardware::gpu::{GpuInfo, Sensors};

    let (mut home, _rx) = home();
    let mut now = snapshot(vec![]);
    now.gpus = vec![
        GpuInfo {
            id: 1,
            name: "Radeon RX 7600".into(),
            usage: 64.0,
            memory_used: 3 << 30,
            memory_total: 8 << 30,
            sensors: Sensors {
                temperature: Some(71.0),
                fan_rpm: None,
            },
            ..GpuInfo::default()
        },
        GpuInfo {
            id: 2,
            name: "Intel UHD".into(),
            shared_total: 8 << 30,
            ..GpuInfo::default()
        },
    ];
    home.record(Local::now(), now);
    press(&mut home, KeyCode::Char('2'));
    for _ in 0..2 {
        press(&mut home, KeyCode::Down);
    }
    let screen = render(&mut home, 130, 40);
    for text in [
        "64% · 71 °C",
        "3.0 GB de 8.0 GB",
        "no disponible",
        "Intel UHD",
    ] {
        assert!(screen.contains(text), "falta {text}:\n{screen}");
    }
    // Una integrada no tiene memoria propia, y no se dibuja una gráfica vacía.
    press(&mut home, KeyCode::Down);
    assert!(!render(&mut home, 130, 40).contains("Memoria  "));
}

#[test]
fn performance_shows_the_chosen_device() {
    let (mut home, _rx) = home();
    press(&mut home, KeyCode::Char('2'));
    for text in ["lógicos", "Paginación", "NTFS", "Bajada"] {
        let screen = render(&mut home, 120, 35);
        assert!(screen.contains(text), "falta {text}:\n{screen}");
        press(&mut home, KeyCode::Down);
    }
    // Se desconecta la red mientras estaba elegida.
    let mut without_network = snapshot(vec![]);
    without_network.networks.clear();
    home.record(Local::now(), without_network);
    assert!(render(&mut home, 120, 35).contains("NTFS"));
}

#[test]
fn storage_opens_folders() {
    use std::sync::{Arc, atomic::Ordering};

    use crate::system::hardware::storage::{Folder, Scan, Tree};

    let (mut home, rx) = home();
    home.section = Section::Storage;
    press(&mut home, KeyCode::Enter);
    let Ok(Command::Scan(disk, cancel)) = rx.try_recv() else {
        panic!("no se leyó el disco");
    };
    press(&mut home, KeyCode::Enter);
    assert!(rx.try_recv().is_err(), "ya se está leyendo");
    press(&mut home, KeyCode::Backspace);
    assert!(cancel.load(Ordering::Relaxed));

    let folder = |name: &str, parent, size, children: &[usize]| Folder {
        name: name.into(),
        parent,
        size,
        files: 1,
        children: children.to_vec(),
        ..Folder::default()
    };
    let mut games = folder("Juegos", 0, 50 << 30, &[2]);
    games.big = vec![("mundo.pak".into(), 10 << 30)];
    let mut deep = folder("Datos", 1, 40 << 30, &[]);
    deep.big = vec![("texturas.pak".into(), 40 << 30)];
    let tree = Tree {
        root: disk.clone().into(),
        folders: vec![folder("", 0, 50 << 30, &[1]), games, deep],
        denied: 3,
    };
    home.storage_view
        .on_scan(disk, Some(Scan::Done(Arc::new(tree))));
    press(&mut home, KeyCode::Enter);
    let screen = render(&mut home, 140, 35);
    for text in [
        "▸ Juegos",
        "50.0 GB",
        "Hay 25.0 GB más",
        "3 carpetas sin permiso",
    ] {
        assert!(screen.contains(text), "falta {text}:\n{screen}");
    }
    press(&mut home, KeyCode::Right);
    let screen = render(&mut home, 140, 35);
    assert!(
        screen.contains("mundo.pak") && !screen.contains("texturas"),
        "{screen}"
    );
    press(&mut home, KeyCode::Char('a'));
    let screen = render(&mut home, 140, 35);
    assert!(screen.contains("texturas.pak"), "{screen}");
    // Cada salida deshace un paso, y solo después cambia de sección.
    for _ in 0..3 {
        press(&mut home, KeyCode::Left);
    }
    assert!(!home.storage_view.is_open());
    press(&mut home, KeyCode::Left);
    assert_eq!(home.section, Section::Network);
}

#[test]
fn network_explains_who_talks_to_whom() {
    use crate::system::hardware::network::{Connection, Protocol};

    let (mut home, rx) = home();
    let connection = |app: &str, local: &str, remote: Option<&str>| Connection {
        app: app.into(),
        protocol: Protocol::Tcp,
        local: local.parse().unwrap(),
        remote: remote.map(|remote| remote.parse().unwrap()),
        down: Some(2048.0),
        up: Some(0.0),
    };
    home.connections = Connections {
        all: vec![
            connection("Code.exe", "10.0.0.2:5000", Some("8.8.8.8:443")),
            connection("svchost.exe", "0.0.0.0:3389", None),
        ],
        measured: true,
    };
    press(&mut home, KeyCode::Char('6'));
    let screen = render(&mut home, 160, 35);
    for text in ["Code.exe", "2.0 KB/s", "8.8.8.8  web"] {
        assert!(screen.contains(text), "falta {text}:\n{screen}");
    }
    // Los nombres solo se buscan si se piden, y una vez.
    assert!(rx.try_recv().is_err());
    press(&mut home, KeyCode::Char('n'));
    let Ok(Command::Resolve(addresses)) = rx.try_recv() else {
        panic!("no se buscaron los nombres");
    };
    assert_eq!(addresses.len(), 1);
    assert!(render(&mut home, 160, 35).contains("buscando"));
    press(&mut home, KeyCode::Char('n'));
    assert!(rx.try_recv().is_err());
    let found = Name::Found("dns.google".into());
    home.network_view.names.insert(addresses[0], found);
    type_text(&mut home, "/google");
    press(&mut home, KeyCode::Enter);
    let screen = render(&mut home, 160, 35);
    assert!(
        screen.contains("dns.google") && !screen.contains("svchost.exe"),
        "{screen}"
    );

    press(&mut home, KeyCode::Enter);
    assert_eq!(home.section, Section::Processes);
    assert_eq!(home.processes.filter, "Code.exe");

    press(&mut home, KeyCode::Char('6'));
    press(&mut home, KeyCode::Esc);
    type_text(&mut home, "/3389");
    press(&mut home, KeyCode::Enter);
    let screen = render(&mut home, 160, 35);
    assert!(
        screen.contains("Escritorio remoto  desde la red"),
        "{screen}"
    );
}
