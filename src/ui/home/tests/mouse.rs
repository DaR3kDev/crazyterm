use pretty_assertions::assert_eq;

use super::*;

/// Dónde se ve un texto, para hacer clic en él.
fn find(home: &mut Home, text: &str) -> (u16, u16) {
    let mut terminal = Terminal::new(TestBackend::new(140, 35)).unwrap();
    terminal
        .draw(|frame| home.draw(frame, frame.area()).unwrap())
        .unwrap();
    let buffer = terminal.backend().buffer();
    for y in 0..35 {
        let row: Vec<_> = (0..140).map(|x| buffer[(x, y)].symbol()).collect();
        if let Some(byte) = row.concat().find(text) {
            return (row.concat()[..byte].chars().count() as u16, y);
        }
    }
    panic!("no se ve {text}");
}

fn mouse(home: &mut Home, kind: MouseEventKind, (column, row): (u16, u16)) -> Option<Action> {
    home.handle_mouse_event(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
    .unwrap()
}

fn click(home: &mut Home, text: &str) -> Option<Action> {
    let at = find(home, text);
    mouse(home, MouseEventKind::Down(MouseButton::Left), at)
}

#[test]
fn the_mouse_does_what_the_keys_do() {
    let (mut home, rx) = home();
    click(&mut home, "chrome.exe");
    assert_eq!(current(&home), Some(10));
    // Dos clics seguidos en la misma fila abren los detalles.
    click(&mut home, "chrome.exe");
    assert!(home.processes.details);
    press(&mut home, KeyCode::Esc);
    home.last_click = None;
    // El título de una columna ordena por ella.
    click(&mut home, "Memoria  ");
    assert_eq!(order(&mut home)[0], 30);
    mouse(&mut home, MouseEventKind::ScrollDown, (5, 15));
    assert_eq!(current(&home), Some(20));

    // En un diálogo solo valen sus respuestas, y fuera de él se cancela.
    press(&mut home, KeyCode::Char('x'));
    click(&mut home, "Se perderá");
    assert!(matches!(home.input, Input::ConfirmKill { .. }));
    find(&mut home, "cancelar");
    mouse(&mut home, MouseEventKind::Down(MouseButton::Left), (0, 0));
    assert_eq!(home.input, Input::Normal);
    assert!(rx.try_recv().is_err());
    press(&mut home, KeyCode::Char('x'));
    click(&mut home, "s finalizar");
    assert!(matches!(rx.try_recv(), Ok(Command::Kill(targets)) if targets == [target(20)]));

    click(&mut home, "Rendimiento");
    assert_eq!(home.section, Section::Performance);
    click(&mut home, "Ethernet");
    assert!(render(&mut home, 140, 35).contains("Bajada"));
    click(&mut home, "personalizar");
    click(&mut home, "Teclas");
    assert!(render(&mut home, 140, 40).contains("Finalizar proceso"));
    mouse(&mut home, MouseEventKind::Down(MouseButton::Left), (0, 0));
    assert_eq!(home.input, Input::Normal);
    assert_eq!(click(&mut home, "q salir"), Some(Action::Quit));
}

#[test]
fn clicking_the_recording_travels() {
    let (mut home, _rx) = recorded_home();
    home.section = Section::Story;
    render(&mut home, 140, 40);
    let click = MouseEventKind::Down(MouseButton::Left);
    mouse(&mut home, click, (70, 5));
    let middle = home
        .timeline
        .frame(home.moment.unwrap())
        .unwrap()
        .at
        .timestamp();
    assert!((1_000_035..1_000_055).contains(&middle), "{middle}");
}
