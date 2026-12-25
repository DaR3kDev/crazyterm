use pretty_assertions::assert_eq;

use super::*;

#[test]
fn sorts_and_reverses() {
    let (mut home, _rx) = home();
    assert_eq!(order(&mut home), [20, 10, 30]);
    press(&mut home, KeyCode::Char('m'));
    assert_eq!(order(&mut home), [30, 10, 20]);
    press(&mut home, KeyCode::Char('m'));
    assert_eq!(order(&mut home), [20, 10, 30]);
    press(&mut home, KeyCode::Char('n'));
    assert_eq!(order(&mut home), [10, 20, 30]);
}

#[test]
fn typing_a_filter_captures_shortcut_letters() {
    let (mut home, _rx) = home();
    type_text(&mut home, "/code");
    assert!(home.captures_input());
    assert_eq!(order(&mut home), [20]);
    press(&mut home, KeyCode::Enter);
    assert!(!home.captures_input());
    press(&mut home, KeyCode::Esc);
    assert_eq!(order(&mut home).len(), 3);
    // Las secciones sin lista no tienen filtro.
    type_text(&mut home, "2/");
    assert!(!home.captures_input());
}

#[test]
fn selection_follows_the_process() {
    let (mut home, _rx) = home();
    press(&mut home, KeyCode::Down);
    assert_eq!(current(&home), Some(10));
    home.record(
        Local::now(),
        snapshot(vec![
            process(10, "chrome.exe", 90.0, 300),
            process(20, "Code.exe", 30.0, 200),
        ]),
    );
    assert_eq!(current(&home), Some(10));
    // Si el proceso desaparece, la selección sigue siendo válida.
    home.record(
        Local::now(),
        snapshot(vec![process(20, "Code.exe", 30.0, 200)]),
    );
    assert_eq!(current(&home), Some(20));
    home.record(Local::now(), snapshot(vec![]));
    assert_eq!(current(&home), None);
    press(&mut home, KeyCode::Down);
    press(&mut home, KeyCode::Char('x'));
    assert_eq!(home.input, Input::Normal);
}

#[test]
fn kill_needs_confirmation_and_keeps_its_target() {
    let (mut home, rx) = home();
    type_text(&mut home, "xn");
    // Fuera de Procesos la tecla no hace nada.
    type_text(&mut home, "5xs1");
    assert!(rx.try_recv().is_err());

    press(&mut home, KeyCode::Char('x'));
    // El orden cambia mientras el diálogo está abierto.
    home.record(
        Local::now(),
        snapshot(vec![
            process(10, "chrome.exe", 90.0, 300),
            process(20, "Code.exe", 30.0, 200),
        ]),
    );
    press(&mut home, KeyCode::Char('s'));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Kill(targets)) if targets == [target(20)]
    ));
}

fn child(pid: u32, parent: u32, name: &str, cpu: f32) -> ProcessInfo {
    ProcessInfo {
        parent: Some(parent),
        ..process(pid, name, cpu, 10)
    }
}

/// Un navegador con dos hijos y un nieto, y un editor, ambos abiertos desde el Explorador.
fn tree_home() -> (Home, Receiver<Command>) {
    let (mut home, rx) = home();
    home.record(
        Local::now(),
        snapshot(vec![
            process(1, "explorer.exe", 0.0, 10),
            child(10, 1, "zen.exe", 1.0),
            child(11, 10, "zen.exe", 6.0),
            child(12, 10, "zen.exe", 2.0),
            child(13, 12, "plugin.exe", 5.0),
            child(20, 1, "Code.exe", 8.0),
        ]),
    );
    (home, rx)
}

#[test]
fn tree_groups_apps_and_adds_up_usage() {
    let (mut home, _rx) = tree_home();
    // El grupo de zen suma 14%, más que el editor.
    assert_eq!(order(&mut home), [10, 20, 1]);
    let screen = render(&mut home, 120, 35);
    assert!(screen.contains("▸ zen.exe (4)"), "{screen}");
    assert!(screen.contains("14.0%"), "{screen}");

    press(&mut home, KeyCode::Right);
    assert_eq!(order(&mut home), [10, 12, 11, 20, 1]);
    assert_eq!(home.section, Section::Processes);
    press(&mut home, KeyCode::Char('o'));
    press(&mut home, KeyCode::Char('o'));
    assert_eq!(order(&mut home), [10, 12, 13, 11, 20, 1]);

    press(&mut home, KeyCode::Char('a'));
    assert_eq!(order(&mut home), [20, 11, 13, 12, 10, 1]);
    assert!(!render(&mut home, 120, 35).contains('▾'));
}

#[test]
fn arrows_walk_the_tree() {
    let (mut home, _rx) = tree_home();
    press(&mut home, KeyCode::Right);
    press(&mut home, KeyCode::Right);
    assert_eq!(current(&home), Some(12));
    press(&mut home, KeyCode::Right);
    press(&mut home, KeyCode::Right);
    assert_eq!(current(&home), Some(13));
    for expected in [12, 12, 10, 10] {
        press(&mut home, KeyCode::Left);
        assert_eq!(current(&home), Some(expected));
    }
    assert_eq!(order(&mut home), [10, 20, 1]);
}

#[test]
fn filter_opens_the_way_to_a_match() {
    let (mut home, _rx) = tree_home();
    type_text(&mut home, "/plugin");
    assert_eq!(order(&mut home), [10, 12, 13]);
    assert!(render(&mut home, 120, 35).contains("1 de 6"));
    press(&mut home, KeyCode::Esc);
    assert_eq!(order(&mut home), [10, 20, 1]);
}

#[test]
fn group_can_be_killed_whole_or_only_its_root() {
    let (mut home, rx) = tree_home();
    press(&mut home, KeyCode::Char('x'));
    assert!(render(&mut home, 120, 35).contains("los 4 del grupo"));
    press(&mut home, KeyCode::Char('g'));
    let Ok(Command::Kill(targets)) = rx.try_recv() else {
        panic!("no se pidió finalizar");
    };
    // El padre va primero.
    assert_eq!(targets, [10, 11, 12, 13].map(target));

    type_text(&mut home, "xs");
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Kill(targets)) if targets == [target(10)]
    ));
    // Sin hijos no hay grupo que finalizar.
    press(&mut home, KeyCode::Down);
    type_text(&mut home, "xg");
    assert!(rx.try_recv().is_err());
}

#[test]
fn odd_parents_do_not_break_the_tree() {
    let (mut home, _rx) = home();
    let unreadable = |pid, parent| ProcessInfo {
        start_time: 0,
        ..child(pid, parent, "a", 0.0)
    };
    let mut reused = child(40, 50, "viejo.exe", 0.0);
    reused.start_time = 5;
    home.record(
        Local::now(),
        snapshot(vec![
            // Un ciclo, uno que cuelga de él, un padre de sí mismo y uno que ya no existe.
            unreadable(1, 2),
            unreadable(2, 1),
            unreadable(3, 2),
            unreadable(4, 4),
            child(5, 999, "b", 0.0),
            // El PID 50 es más nuevo que su supuesto hijo.
            reused,
            process(50, "nuevo.exe", 0.0, 0),
        ]),
    );
    press(&mut home, KeyCode::Char('o'));
    let mut pids = order(&mut home);
    pids.sort_unstable();
    assert_eq!(pids, [1, 2, 3, 4, 5, 40, 50]);
    assert!(!render(&mut home, 120, 35).contains("nuevo.exe ("));
}

#[test]
fn unreadable_processes_show_no_figures() {
    let (mut home, _rx) = home();
    let mut system = process(4, "System", 0.0, 0);
    system.start_time = 0;
    home.record(Local::now(), snapshot(vec![system]));
    let screen = render(&mut home, 100, 30);
    assert!(
        !screen.contains("0.0%") && !screen.contains("0.0 KB"),
        "{screen}"
    );
}

#[test]
fn priority_can_be_lowered_and_given_back() {
    let (mut home, rx) = home();
    press(&mut home, KeyCode::Char('b'));
    let Ok(Command::Priority {
        name,
        targets,
        lower,
    }) = rx.try_recv()
    else {
        panic!("no se cambió la prioridad");
    };
    assert_eq!((name.as_str(), lower), ("Code.exe", true));
    assert_eq!(targets, [target(20)]);

    let mut slow = process(20, "Code.exe", 30.0, 200);
    slow.priority = Priority::Low;
    slow.gpu = 61.5;
    home.record(Local::now(), snapshot(vec![slow]));
    let screen = render(&mut home, 140, 35);
    assert!(
        screen.contains("Code.exe ↓") && screen.contains("61.5%"),
        "{screen}"
    );
    press(&mut home, KeyCode::Char('b'));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Priority { lower: false, .. })
    ));

    let windows = process(4, "svchost.exe", 90.0, 1);
    home.record(Local::now(), snapshot(vec![windows]));
    press(&mut home, KeyCode::Char('b'));
    assert!(rx.try_recv().is_err());
}
