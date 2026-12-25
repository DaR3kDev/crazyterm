use crossterm::event::KeyCode;
use pretty_assertions::assert_eq;

use super::*;

#[test]
fn keys_never_collide() {
    let mut keys = Keys::default();
    keys.bind('x', 'w').unwrap();
    assert_eq!(keys.translate(KeyCode::Char('w')), KeyCode::Char('x'));
    // La de antes deja de finalizar procesos.
    assert_eq!(keys.translate(KeyCode::Char('x')), KeyCode::Null);
    assert_eq!(keys.show("x / Supr"), "w / Supr");

    // Al pedir una ocupada, las dos acciones se intercambian.
    keys.bind('f', 'c').unwrap();
    assert_eq!((keys.current('f'), keys.current('c')), ('c', 'f'));
    assert_eq!(keys.show("c m e"), "f m e");
    for reserved in ['q', '1', 'j'] {
        assert!(keys.bind('f', reserved).is_err());
    }
    let mut current: Vec<_> = ACTIONS.iter().map(|(key, _)| keys.current(*key)).collect();
    current.sort_unstable();
    current.dedup();
    assert_eq!(current.len(), ACTIONS.len());

    keys.bind('f', 'f').unwrap();
    keys.bind('x', 'x').unwrap();
    assert_eq!(keys, Keys::default());
}

#[test]
fn new_sections_appear_in_their_place() {
    let saved = |ids: &[(&str, bool)]| -> Vec<(String, bool)> {
        ids.iter()
            .map(|(id, visible)| ((*id).into(), *visible))
            .collect()
    };
    // El usuario puso Equipo primero: Red sigue a Mantenimiento, donde lo haya dejado.
    let own = saved(&[
        ("hardware", true),
        ("maintenance", true),
        ("processes", false),
    ]);
    let sections = Choices::<Section>::load(&own).visible();
    assert_eq!(sections[0], Section::Health);
    let care = sections.iter().position(|s| *s == Section::Care).unwrap();
    assert_eq!(sections[care + 1], Section::Network);
    assert!(!sections.contains(&Section::Processes));
    assert!(!is_old_default(&own));
    assert!(Choices::<Section>::default().save().is_empty());
}

#[test]
fn something_always_stays_visible() {
    let mut sections = Choices::<Section>::default();
    for index in 0..Section::ALL.len() - 1 {
        sections.toggle(index);
    }
    assert_eq!(sections.visible(), [Section::System]);
    let mut columns = Choices::<ProcessColumn>::default();
    let name = columns.all().iter().position(|(item, _)| item.required());
    assert!(!columns.toggle(name.unwrap()));

    assert_eq!(sections.shift(0, false), 0);
    assert_eq!(sections.shift(0, true), 1);
    assert_eq!(sections.all()[1].0, Section::Processes);
    assert_eq!(sections.shift(12, true), 12);
}

#[test]
fn choices_survive_a_restart_and_bad_files() {
    let path = std::env::temp_dir().join(format!("crazyterm-prefs-{}.json", std::process::id()));
    let mut look = Look::default();
    let mut prefs = Prefs::default();
    prefs.sections.toggle(3);
    prefs.sections.shift(0, true);
    prefs.columns.shift(1, true);
    prefs.keys.bind('x', 'w').unwrap();
    prefs.keys.bind('c', 'm').unwrap();
    look.set_color("accent", "#ff8800").unwrap();
    prefs.save(&path, &look).unwrap();

    let mut loaded = Look::default();
    assert_eq!(Prefs::load(&path, &mut loaded), prefs);
    assert_eq!(loaded.theme, look.theme);

    // Secciones desconocidas, repetidas o ausentes no rompen nada.
    let text = r#"{"sections":[["nada",true],["users",true],["users",false]],
        "colors":{"accent":"feo"},"keys":{"x":"1"}}"#;
    fs::write(&path, text).unwrap();
    let mut look = Look::default();
    let prefs = Prefs::load(&path, &mut look);
    assert_eq!(prefs.sections.all().len(), Section::ALL.len());
    assert_eq!(prefs.sections.visible()[0], Section::Users);
    assert_eq!(prefs.keys, Keys::default());
    assert_eq!(look.theme, Look::default().theme);

    fs::write(&path, "roto").unwrap();
    assert_eq!(Prefs::load(&path, &mut look), Prefs::default());
    fs::remove_file(&path).unwrap();
}
