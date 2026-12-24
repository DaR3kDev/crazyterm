use pretty_assertions::assert_eq;

use super::*;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

fn task(id: &str) -> &'static Task {
    TASKS.iter().find(|task| task.id == id).unwrap()
}

fn state(log: &Log, id: &str, today: NaiveDate) -> Component {
    let components = log.group(today, false).components;
    let found = components.into_iter().find(|c| c.name == task(id).name);
    found.unwrap()
}

#[test]
fn reminds_when_it_is_due() {
    let mut log = Log::default();
    let start = date(2026, 1, 10);
    assert_eq!(state(&log, "dust", start).state, State::Tip);
    log.mark(task("dust"), start).unwrap();

    let fresh = state(&log, "dust", start);
    assert_eq!(
        (fresh.state, fresh.life),
        (State::Good, Some(Life::Left(100.0)))
    );
    assert_eq!(
        state(&log, "dust", date(2026, 7, 9)).summary,
        "Al día, toca en 1 día"
    );
    assert_eq!(state(&log, "dust", date(2026, 7, 10)).summary, "Toca hoy");
    let late = state(&log, "dust", date(2026, 7, 30));
    assert_eq!(
        (late.state, late.summary.as_str()),
        (State::Watch, "Tocaba hace 20 días")
    );
    // Lo demás no cambia.
    assert_eq!(state(&log, "paste", start).state, State::Tip);
}

#[test]
fn past_dates_can_be_noted_but_not_future_ones() {
    let mut log = Log::default();
    let today = date(2026, 3, 31);
    for _ in 0..2 {
        log.shift(task("paste"), false, today).unwrap();
    }
    // Febrero es más corto.
    assert_eq!(log.done["paste"], date(2026, 1, 28));
    for _ in 0..5 {
        log.shift(task("paste"), true, today).unwrap();
    }
    assert_eq!(log.done["paste"], today);
    log.forget(task("paste")).unwrap();
    assert!(log.done.is_empty());
}

#[test]
fn damage_is_remembered_until_repaired() {
    let mut log = Log::default();
    let start = date(2026, 1, 10);
    log.mark(task("windows"), start).unwrap();
    log.set_damaged(true).unwrap();
    // Anotar una fecha a mano no arregla nada.
    log.mark(task("windows"), start).unwrap();
    let damaged = state(&log, "windows", start);
    assert_eq!((damaged.state, damaged.life), (State::Watch, None));
    log.set_damaged(false).unwrap();
    assert_eq!(state(&log, "windows", start).state, State::Good);
}

#[test]
fn sudden_shutdowns_point_to_heat() {
    let components = Log::default().group(date(2026, 1, 1), true).components;
    let hot = components.iter().filter(|c| c.advice.contains("de golpe"));
    let names: Vec<_> = hot.map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Polvo y ventiladores", "Pasta térmica"]);
}

#[test]
fn scan_results_are_explained() {
    assert!(explain(Job::Disks, 109).unwrap().fine);
    assert!(!explain(Job::Disks, 110).unwrap().fine);
    assert!(explain(Job::Windows, 110).unwrap().fine);
    assert!(!explain(Job::Windows, 191).unwrap().fine);
    assert!(explain(Job::Windows, 102).is_err());
    assert!(explain(Job::Repair, 190).unwrap().fine);
    for code in [191, 193] {
        assert!(!explain(Job::Repair, code).unwrap().fine, "{code}");
    }
    assert!(explain(Job::Repair, 192).is_err());
    assert!(!all_jobs().contains(&Job::Repair));
    // Un fallo de PowerShell no puede pasar por una revisión correcta.
    for code in [0, 1, 99, 200, u32::MAX] {
        assert!(explain(Job::Disks, code).is_err(), "{code}");
        assert!(explain(Job::Windows, code).is_err(), "{code}");
    }
}

/// Lo mismo que se ejecutará, pero sin permiso: ninguna revisión puede salir bien.
#[test]
#[cfg(windows)]
fn the_scan_never_claims_success_without_permission() {
    use std::os::windows::process::CommandExt;

    let run = |jobs: &[Job]| {
        let status = std::process::Command::new("powershell.exe")
            .raw_arg(imp::arguments(jobs))
            .status();
        status.unwrap().code().unwrap()
    };
    assert_eq!(run(&[]), 199);
    // Los servidores de integración sí ejecutan las pruebas como administrador.
    if std::env::var_os("CI").is_none() {
        assert_eq!(run(&[Job::Disks, Job::Windows]), 122);
    }
}

#[test]
fn dates_survive_a_restart() {
    let name = format!("crazyterm-care-{}.json", std::process::id());
    let path = std::env::temp_dir().join(name);
    let mut log = Log::load(path.clone());
    log.mark(task("paste"), date(2025, 6, 1)).unwrap();
    assert_eq!(Log::load(path.clone()).done, log.done);
    fs::write(&path, "roto").unwrap();
    assert!(Log::load(path.clone()).done.is_empty());
    fs::remove_file(&path).unwrap();
}
