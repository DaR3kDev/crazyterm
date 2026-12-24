use pretty_assertions::assert_eq;

use super::*;

#[test]
fn an_event_leads_back_to_its_moment() {
    let (mut home, rx) = recorded_home();
    home.section = Section::Story;
    let screen = render(&mut home, 140, 40);
    assert!(
        screen.contains("La CPU subió al 75%: cargo.exe"),
        "{screen}"
    );
    assert!(screen.contains("Más CPU a las"), "{screen}");

    press(&mut home, KeyCode::Enter);
    assert_eq!(home.section, Section::Processes);
    let screen = render(&mut home, 140, 40);
    assert!(screen.contains("cargo.exe · ya cerrado"), "{screen}");
    assert!(screen.contains("· hace"), "{screen}");
    assert!(!screen.contains("Code.exe · ya cerrado"), "{screen}");

    // En el pasado no se puede finalizar nada.
    type_text(&mut home, "xs");
    assert!(rx.try_recv().is_err());
    assert_eq!(home.input, Input::Normal);

    press(&mut home, KeyCode::Char('0'));
    assert_eq!(home.moment, None);
    assert!(!render(&mut home, 140, 40).contains("cargo.exe"));
}

#[test]
fn history_shows_recorded_apps_and_events() {
    let (mut home, _rx) = home();
    let dir = std::env::temp_dir().join(format!("crazyterm-home-{}", std::process::id()));
    home.insights = Insights::new(None);
    home.archive = Archive::new(Some(dir.clone()), 30, Duration::from_secs(1));
    // Al mediodía, para que la prueba no cruce la medianoche.
    let noon = Local::now().date_naive().and_hms_opt(12, 0, 0).unwrap();
    let start = noon.and_local_timezone(Local).unwrap();
    for second in 0..90 {
        let busy = if (30..60).contains(&second) {
            70.0
        } else {
            1.0
        };
        let mut now = snapshot(vec![
            process(20, "Code.exe", 2.0, 900 << 20),
            process(50, "cargo.exe", busy, 100 << 20),
        ]);
        now.cpu = busy + 2.0;
        home.record(start + TimeDelta::seconds(second), now);
    }
    home.section = Section::Archive;
    let screen = render(&mut home, 120, 40);
    for text in [
        "lo que más CPU usó fue cargo.exe, y lo que más memoria, Code.exe",
        "900.0 MB",
        "La CPU subió al 72%: cargo.exe",
        "guardando",
    ] {
        assert!(screen.contains(text), "falta {text}:\n{screen}");
    }
    press(&mut home, KeyCode::Right);
    assert_eq!(home.section, Section::Archive);
    assert!(render(&mut home, 120, 40).contains("cargo.exe"));
    type_text(&mut home, "/code");
    assert!(render(&mut home, 120, 40).contains("1 de 2"));
    press(&mut home, KeyCode::Esc);
    press(&mut home, KeyCode::Enter);
    assert!(render(&mut home, 120, 40).contains("Es la app que más CPU usó"));
    drop(home);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn time_travel_holds_still_while_recording() {
    let (mut home, _rx) = recorded_home();
    // En el presente no se puede avanzar.
    press(&mut home, KeyCode::Char('.'));
    assert_eq!(home.moment, None);
    press(&mut home, KeyCode::Char(','));
    assert_eq!(home.moment, Some(84));
    press(&mut home, KeyCode::Char('<'));
    assert_eq!(home.moment, Some(24));
    press(&mut home, KeyCode::Char('>'));
    assert_eq!(home.moment, Some(84));

    let at = home.timeline.latest().unwrap().at + TimeDelta::seconds(1);
    let mut now = snapshot(vec![process(99, "nuevo.exe", 50.0, 1)]);
    now.cpu = 33.0;
    home.record(at, now);
    assert_eq!(home.snapshot.cpu, 5.0);
    for _ in 0..2 {
        press(&mut home, KeyCode::Char('.'));
    }
    assert_eq!((home.moment, home.snapshot.cpu), (None, 33.0));
    press(&mut home, KeyCode::Char(','));
    press(&mut home, KeyCode::Esc);
    assert_eq!(home.moment, None);
}

#[test]
fn two_moments_can_be_compared() {
    let (mut home, _rx) = recorded_home();
    home.section = Section::Story;
    press(&mut home, KeyCode::Char('v'));
    let screen = render(&mut home, 140, 40);
    // Hay minuto y medio grabado, no diez.
    assert!(screen.contains("solo llega a hace"), "{screen}");
    assert!(!screen.contains("se cerró"), "{screen}");
    for _ in 0..9 {
        press(&mut home, KeyCode::Right);
    }
    home.show(
        home.timeline
            .at(home.timeline.latest().unwrap().at - TimeDelta::seconds(35))
            .map(|f| f.id),
    );
    let screen = render(&mut home, 140, 40);
    assert!(
        screen.contains("cargo.exe") && screen.contains("se abrió"),
        "{screen}"
    );
    press(&mut home, KeyCode::Enter);
    assert_eq!(
        (home.section, home.processes.filter.as_str()),
        (Section::Processes, "cargo.exe")
    );
    home.section = Section::Story;
    press(&mut home, KeyCode::Esc);
    assert!(!home.story.is_comparing());
}
