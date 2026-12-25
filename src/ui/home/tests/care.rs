use pretty_assertions::assert_eq;

use super::*;

#[test]
fn maintenance_can_be_noted() {
    let (mut home, _rx) = home();
    home.health = Some(Ok(crate::system::hardware::health::tests::sample()));
    press(&mut home, KeyCode::Char('5'));
    render(&mut home, 160, 45);
    // La pasta térmica es la última.
    press(&mut home, KeyCode::End);
    let screen = render(&mut home, 160, 45);
    for text in ["Sin fecha anotada", "alcohol", "de golpe", "ya está hecho"] {
        assert!(screen.contains(text), "falta {text}:\n{screen}");
    }
    press(&mut home, KeyCode::Enter);
    let screen = render(&mut home, 160, 45);
    assert!(
        screen.contains("100%") && screen.contains("Al día"),
        "{screen}"
    );

    // Al anotar que fue hace 40 meses, ya toca, y la pestaña avisa.
    for _ in 0..40 {
        press(&mut home, KeyCode::Char('-'));
    }
    press(&mut home, KeyCode::Char('1'));
    assert!(render(&mut home, 160, 45).contains("5 Mantenimiento ●1"));
    press(&mut home, KeyCode::Char('5'));
    press(&mut home, KeyCode::Backspace);
    assert!(!render(&mut home, 160, 45).contains("Tocaba hace"));
}

#[test]
fn damaged_windows_can_be_repaired() {
    let (mut home, rx) = home();
    let finding = |fine, text: &str| {
        let text = text.into();
        Ok(Finding { fine, text })
    };
    press(&mut home, KeyCode::Char('5'));
    for _ in 0..5 {
        press(&mut home, KeyCode::Down);
    }
    assert!(render(&mut home, 160, 35).contains("Enter hacerlo ahora"));
    home.on_maintained(Job::Windows, finding(false, "Hay archivos dañados"));
    let screen = render(&mut home, 160, 35);
    assert!(screen.contains("Enter repararlo"), "{screen}");
    assert!(screen.contains("5 Mantenimiento ●1"), "{screen}");

    press(&mut home, KeyCode::Enter);
    let screen = render(&mut home, 160, 35);
    for text in ["copias sanas", "no apagues el equipo"] {
        assert!(screen.contains(text), "falta {text}:\n{screen}");
    }
    assert!(rx.try_recv().is_err());
    press(&mut home, KeyCode::Char('s'));
    assert!(matches!(rx.try_recv(), Ok(Command::Maintain(jobs)) if jobs == [Job::Repair]));
    assert!(render(&mut home, 160, 35).contains("1 tarea en marcha"));

    // Sin permiso sigue dañado, y se puede volver a intentar.
    home.on_maintained(Job::Windows, Err("No se dio permiso".into()));
    assert!(render(&mut home, 160, 35).contains("Enter repararlo"));
    home.on_maintained(Job::Windows, finding(true, "Windows quedó reparado"));
    let screen = render(&mut home, 160, 35);
    assert!(
        screen.contains("Enter hacerlo ahora") && screen.contains("1 de 7 al día"),
        "{screen}"
    );
}

#[test]
fn maintenance_runs_at_once_after_asking() {
    let (mut home, rx) = home();
    press(&mut home, KeyCode::Char('5'));
    press(&mut home, KeyCode::Enter);
    let screen = render(&mut home, 140, 35);
    for text in ["temporales", "administrador una vez", "sin instalarlas"] {
        assert!(screen.contains(text), "falta {text}:\n{screen}");
    }
    press(&mut home, KeyCode::Char('n'));
    assert!(rx.try_recv().is_err());
    press(&mut home, KeyCode::Enter);
    press(&mut home, KeyCode::Char('s'));
    assert!(matches!(rx.try_recv(), Ok(Command::Maintain(jobs)) if jobs.len() == 4));
    assert!(render(&mut home, 140, 35).contains("4 tareas en marcha"));
    // Mientras sigue, no se puede repetir.
    press(&mut home, KeyCode::Enter);
    assert_eq!(home.input, Input::Normal);

    let finding = |fine, text: &str| {
        let text = text.into();
        Ok(Finding { fine, text })
    };
    home.on_maintained(Job::Clean, finding(true, "Liberados 1.2 GB"));
    home.on_maintained(
        Job::Updates,
        finding(false, "Hay 2 actualizaciones pendientes"),
    );
    home.on_maintained(Job::Disks, finding(true, "Sin errores"));
    home.on_maintained(Job::Windows, Err("No se dio permiso".into()));
    let screen = render(&mut home, 160, 35);
    // Solo cuenta como hecho lo que salió bien.
    for text in [
        "2 de 7 al día",
        "Liberados",
        "2 actualizaciones",
        "No se dio permiso",
    ] {
        assert!(screen.contains(text), "falta {text}:\n{screen}");
    }

    // Con actualizaciones pendientes, lleva a instalarlas.
    for _ in 0..3 {
        press(&mut home, KeyCode::Down);
    }
    press(&mut home, KeyCode::Enter);
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Apply(Fix::OpenSettings(
            "ms-settings:windowsupdate"
        )))
    ));
}

#[test]
fn improvements_ask_before_changing_anything() {
    let (mut home, rx) = home();
    home.settings = optimize::Settings {
        plan: Some(optimize::Plan::Saver),
        ..Default::default()
    };
    press(&mut home, KeyCode::Char('4'));
    // El plan ahorrador es lo más grave, así que ya está elegido.
    let screen = render(&mut home, 160, 35);
    assert!(screen.contains("cambiar al plan Equilibrado"), "{screen}");
    press(&mut home, KeyCode::Enter);
    assert!(render(&mut home, 160, 35).contains("¿Quieres"));
    press(&mut home, KeyCode::Char('n'));
    assert!(rx.try_recv().is_err());

    press(&mut home, KeyCode::Enter);
    press(&mut home, KeyCode::Char('s'));
    let Ok(Command::Apply(fix)) = rx.try_recv() else {
        panic!("no se pidió el cambio");
    };
    assert_eq!(fix, Fix::SetPlan(optimize::Plan::Balanced));
}
