use super::*;

#[test]
fn stopping_a_service_needs_confirmation() {
    let (mut home, rx) = home();
    home.section = Section::Services;
    render(&mut home, 120, 35);
    type_text(&mut home, "dn");
    assert!(rx.try_recv().is_err());

    press(&mut home, KeyCode::Char('d'));
    // Aparece otro servicio delante mientras el diálogo está abierto.
    let other = Service {
        name: "Audiosrv".into(),
        ..home.services[0].clone()
    };
    home.services.insert(0, other);
    assert!(render(&mut home, 120, 35).contains("¿Detener Spooler?"));
    press(&mut home, KeyCode::Char('s'));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Service { name, action: ServiceAction::Stop }) if name == "Spooler"
    ));

    press(&mut home, KeyCode::Char('i'));
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Service {
            action: ServiceAction::Start,
            ..
        })
    ));
}

#[test]
fn list_selection_survives_changes() {
    let (mut home, rx) = home();
    let service = home.services[0].clone();
    let named = |name: &str| Service {
        name: name.into(),
        ..service.clone()
    };
    home.services = vec![named("b"), named("c")];
    home.section = Section::Services;
    render(&mut home, 120, 35);
    press(&mut home, KeyCode::Down);
    // La lista cambia; aún sin redibujar, la orden va a lo que se veía marcado.
    home.services = vec![named("a"), named("b"), named("c")];
    for _ in 0..2 {
        press(&mut home, KeyCode::Char('i'));
        assert!(matches!(
            rx.try_recv(),
            Ok(Command::Service { name, .. }) if name == "c"
        ));
        render(&mut home, 120, 35);
    }
}

#[test]
fn enter_toggles_a_startup_item() {
    let (mut home, rx) = home();
    press(&mut home, KeyCode::Char('3'));
    render(&mut home, 120, 35);
    press(&mut home, KeyCode::Enter);
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::ToggleStartup(item)) if item.name == "Discord"
    ));
}

#[test]
fn lists_can_be_filtered() {
    let (mut home, _rx) = home();
    home.section = Section::Services;
    type_text(&mut home, "/nada");
    assert!(render(&mut home, 120, 35).contains("Nada coincide"));
    press(&mut home, KeyCode::Esc);
    assert!(render(&mut home, 120, 35).contains("Spooler"));
}
