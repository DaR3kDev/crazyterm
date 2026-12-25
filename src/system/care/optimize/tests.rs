use pretty_assertions::assert_eq;

use super::*;
use crate::system::model::{DiskInfo, ProcessInfo};

fn snapshot(memory: u64, free: u64) -> Snapshot {
    Snapshot {
        cpu: 10.0,
        memory_used: memory,
        memory_total: 100,
        disks: vec![DiskInfo {
            mount: "C:\\".into(),
            total: 100,
            available: free,
            ..Default::default()
        }],
        processes: vec![ProcessInfo {
            name: "zen.exe".into(),
            memory: 1 << 30,
            start_time: 1,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn good() -> Settings {
    Settings {
        plan: Some(Plan::Balanced),
        high_available: true,
        refresh: Some((143, 144)),
        game_mode: Some(true),
        leftovers: Some(Leftovers::default()),
    }
}

fn find(checks: &[Check], name: &str) -> Check {
    let found = checks.iter().find(|check| check.name == name);
    found.unwrap_or_else(|| panic!("falta {name}")).clone()
}

#[test]
fn a_tuned_computer_needs_nothing() {
    let checks = review(&snapshot(50, 50), &[], &[], &good());
    assert_eq!(checks.len(), 9);
    for check in &checks {
        assert_eq!(check.state, State::Good, "{check:?}");
    }
}

#[test]
fn finds_what_slows_it_down() {
    let settings = Settings {
        plan: Some(Plan::Saver),
        high_available: false,
        refresh: Some((60, 144)),
        game_mode: Some(false),
        leftovers: Some(Leftovers {
            files: 10,
            bytes: 2 << 30,
        }),
    };
    let checks = review(&snapshot(95, 5), &[], &[], &settings);
    // Lo más grave va primero.
    assert!(checks.is_sorted_by_key(|check| check.state));
    let fix = |name| find(&checks, name).fix;
    assert_eq!(fix("Plan de energía"), Some(Fix::SetPlan(Plan::Balanced)));
    assert_eq!(fix("Archivos temporales"), Some(Fix::CleanTemporary));
    assert_eq!(fix("Modo de juego"), Some(Fix::EnableGameMode));
    assert!(find(&checks, "Memoria").advice.contains("zen.exe (1.0 GB)"));
    assert_eq!(find(&checks, "Pantalla").summary, "Va a 60 Hz y admite 144");
    assert_eq!(find(&checks, "Espacio en C:").state, State::Watch);
}

#[test]
fn unread_settings_are_not_called_good() {
    let checks = review(&snapshot(50, 50), &[], &[], &Settings::default());
    for name in [
        "Plan de energía",
        "Archivos temporales",
        "Pantalla",
        "Modo de juego",
    ] {
        assert_eq!(find(&checks, name).state, State::Unknown);
        assert_eq!(find(&checks, name).fix, None);
    }
}

#[test]
fn changes_always_ask_first() {
    for fix in [
        Fix::SetPlan(Plan::High),
        Fix::SetPlan(Plan::Balanced),
        Fix::CleanTemporary,
        Fix::EnableGameMode,
    ] {
        assert!(fix.warning().is_some(), "{fix:?}");
    }
}

#[test]
fn only_old_files_are_deleted() {
    let root = std::env::temp_dir().join(format!("crazyterm-sweep-{}", std::process::id()));
    fs::create_dir_all(root.join("dentro")).unwrap();
    fs::write(root.join("viejo.tmp"), "12345").unwrap();
    fs::write(root.join("dentro").join("viejo.tmp"), "123").unwrap();
    let past = SystemTime::now() - Duration::from_secs(3600);
    let future = SystemTime::now() + Duration::from_secs(3600);

    // Recién creados: aunque digan ser antiguos, no se tocan.
    let file = fs::File::options()
        .write(true)
        .open(root.join("viejo.tmp"))
        .unwrap();
    file.set_modified(past - OLD).unwrap();
    drop(file);
    assert_eq!(sweep(&root, past, true), Leftovers::default());

    let all = Leftovers { files: 2, bytes: 8 };
    assert_eq!(sweep(&root, future, false), all);
    assert!(root.join("viejo.tmp").exists());
    assert_eq!(sweep(&root, future, true), all);
    assert!(!root.join("viejo.tmp").exists());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
#[cfg(windows)]
fn refuses_folders_that_are_not_temporary() {
    for dir in [
        r"C:\",
        r"C:\Temp",
        r"C:\Users\ana\Documents",
        r"Temp",
        r"D:\",
    ] {
        assert!(!is_temporary(Path::new(dir)), "{dir}");
    }
    assert!(is_temporary(Path::new(r"C:\Users\ana\AppData\Local\Temp")));
    assert!(is_temporary(Path::new(r"C:\Users\ana\AppData\Local\Temp\")));
}
