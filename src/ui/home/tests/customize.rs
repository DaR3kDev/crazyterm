use pretty_assertions::assert_eq;

use super::*;

#[test]
fn the_bar_can_go_below() {
    let (mut home, _rx) = home();
    let row = |screen: &str| screen.lines().position(|line| line.contains("1 Procesos"));
    let above = row(&render(&mut home, 120, 35)).unwrap();
    home.look.bar_below = true;
    let below = row(&render(&mut home, 120, 35)).unwrap();
    assert!(above < 2 && below > 30, "{above} {below}");
}

#[test]
fn everything_can_be_customized() {
    let (mut home, rx) = home();
    let tab = |home: &mut Home, count| (0..count).for_each(|_| press(home, KeyCode::Tab));
    press(&mut home, KeyCode::Char('t'));
    // Colores: se escribe uno propio y sobrevive al cambio de tema.
    tab(&mut home, 1);
    press(&mut home, KeyCode::Enter);
    type_text(&mut home, "nada");
    press(&mut home, KeyCode::Enter);
    assert!(render(&mut home, 120, 35).contains("Escribe un color"));
    for _ in 0..4 {
        press(&mut home, KeyCode::Backspace);
    }
    type_text(&mut home, "ff8800");
    press(&mut home, KeyCode::Enter);
    home.look.cycle_theme(true);
    assert_eq!(home.look.theme.accent, Color::Rgb(255, 136, 0));

    // Secciones: se oculta Procesos, que era la actual, y Rendimiento pasa a ser la 1.
    tab(&mut home, 1);
    press(&mut home, KeyCode::Char(' '));
    assert_eq!(home.section, Section::Performance);

    // Columnas: se añade la ruta, que de fábrica no se ve.
    tab(&mut home, 1);
    press(&mut home, KeyCode::End);
    press(&mut home, KeyCode::Char(' '));

    // Teclas: finalizar pasa de x a w.
    tab(&mut home, 1);
    for _ in 0..9 {
        press(&mut home, KeyCode::Down);
    }
    press(&mut home, KeyCode::Enter);
    press(&mut home, KeyCode::Char('q'));
    assert!(render(&mut home, 120, 35).contains("reservada"));
    press(&mut home, KeyCode::Char('w'));
    press(&mut home, KeyCode::Esc);
    assert_eq!(home.input, Input::Normal);

    let screen = render(&mut home, 160, 35);
    assert!(
        !screen.contains("Procesos en árbol") && screen.contains("1 Rendimiento"),
        "{screen}"
    );
    home.section = Section::Processes;
    let screen = render(&mut home, 160, 35);
    assert!(
        screen.contains("Ruta") && screen.contains("w finalizar"),
        "{screen}"
    );
    press(&mut home, KeyCode::Char('x'));
    assert_eq!(home.input, Input::Normal);
    press(&mut home, KeyCode::Char('w'));
    assert!(matches!(home.input, Input::ConfirmKill { .. }));
    assert!(rx.try_recv().is_err());
}

#[test]
fn alerts_can_be_tuned_and_reach_the_user() {
    let (mut home, _rx) = home();
    let full = |home: &mut Home, seconds| {
        let mut snapshot = home.snapshot.clone();
        snapshot.memory_used = snapshot.memory_total;
        home.record(Local::now() + TimeDelta::seconds(seconds), snapshot);
    };
    press(&mut home, KeyCode::Char('t'));
    press(&mut home, KeyCode::BackTab);
    let screen = render(&mut home, 120, 35);
    assert!(
        screen.contains("Memoria llena") && screen.contains("90%"),
        "{screen}"
    );
    // Se silencia, y nada interrumpe.
    press(&mut home, KeyCode::End);
    press(&mut home, KeyCode::Up);
    press(&mut home, KeyCode::Right);
    assert!(render(&mut home, 120, 35).contains("hasta las"));
    full(&mut home, 1);
    full(&mut home, 40);
    assert!(home.status.is_none());
    press(&mut home, KeyCode::Left);
    // Los 30 segundos empiezan a contar al quitar el silencio.
    full(&mut home, 41);
    assert!(home.status.is_none());
    full(&mut home, 75);
    let (text, _) = home.status.clone().unwrap();
    assert!(text.starts_with("Memoria al 100%"), "{text}");
    // El de prueba sale aunque nada vaya mal.
    press(&mut home, KeyCode::End);
    press(&mut home, KeyCode::Enter);
    let (text, _) = home.status.clone().unwrap();
    assert!(text.contains("prueba"), "{text}");
}

#[test]
fn customize_panel_fits_any_size() {
    let (mut home, _rx) = home();
    press(&mut home, KeyCode::Char('t'));
    for (width, height) in [(5, 3), (40, 12), (80, 24), (160, 50)] {
        for _ in 0..6 {
            press(&mut home, KeyCode::Tab);
            press(&mut home, KeyCode::End);
            let screen = render(&mut home, width, height);
            assert!(height < 24 || screen.contains("▌"), "{screen}");
        }
    }
}

#[test]
fn appearance_changes_live() {
    let (mut home, _rx) = home();
    press(&mut home, KeyCode::Char('t'));
    press(&mut home, KeyCode::Right);
    assert_eq!(home.look.theme.name, "tokyo-night");
    press(&mut home, KeyCode::End);
    press(&mut home, KeyCode::Right);
    assert!(home.look.transparent);
    press(&mut home, KeyCode::Char('q'));
    assert_eq!(home.input, Input::Normal);
}
