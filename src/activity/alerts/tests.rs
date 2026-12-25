use chrono::TimeZone;
use pretty_assertions::assert_eq;

use super::*;
use crate::system::{
    hardware::{
        gpu::{GpuInfo, Sensors},
        health::State,
    },
    model::{DiskInfo, ProcessInfo},
};

fn at(seconds: i64) -> DateTime<Local> {
    Local.with_ymd_and_hms(2026, 5, 4, 12, 0, 0).unwrap() + TimeDelta::seconds(seconds)
}

fn memory(used: u64) -> Snapshot {
    Snapshot {
        memory_used: used,
        memory_total: 100,
        processes: vec![ProcessInfo {
            name: "zen.exe".into(),
            memory: 1 << 30,
            start_time: 1,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Avisos de memoria, con un dato por segundo.
fn run(alerts: &mut Alerts, seconds: std::ops::Range<i64>, used: u64) -> usize {
    let prefs = AlertPrefs::default();
    seconds
        .map(|s| alerts.observe(at(s), &memory(used), &prefs).len())
        .sum()
}

#[test]
fn only_lasting_problems_are_announced_and_once() {
    let mut alerts = Alerts::default();
    assert_eq!(run(&mut alerts, 0..20, 95), 0);
    assert_eq!(run(&mut alerts, 20..25, 50), 0);
    // El pico anterior no cuenta: vuelven a hacer falta 30 segundos.
    assert_eq!(run(&mut alerts, 25..50, 95), 0);
    assert_eq!(run(&mut alerts, 50..200, 95), 1);
    // Bajar un poco no basta para volver a avisar.
    assert_eq!(run(&mut alerts, 200..210, 88), 0);
    assert_eq!(run(&mut alerts, 210..2000, 95), 0);
    // Al bajar con claridad, sí.
    assert_eq!(run(&mut alerts, 2000..2010, 50), 0);
    assert_eq!(run(&mut alerts, 2010..2100, 95), 1);
    // Pero nunca antes de 15 minutos.
    assert_eq!(run(&mut alerts, 2100..2110, 50), 0);
    assert_eq!(run(&mut alerts, 2110..2300, 95), 0);
}

#[test]
fn a_pause_does_not_count_as_lasting() {
    let mut alerts = Alerts::default();
    assert_eq!(run(&mut alerts, 0..5, 95), 0);
    assert_eq!(run(&mut alerts, 5000..5010, 95), 0);
}

#[test]
fn silence_postpones_what_is_still_happening() {
    let mut alerts = Alerts::default();
    let mut prefs = AlertPrefs::default();
    prefs.cycle_silence(true, at(0));
    for second in 0..3600 {
        assert!(alerts.observe(at(second), &memory(95), &prefs).is_empty());
    }
    let after = (3600..3640).flat_map(|s| alerts.observe(at(s), &memory(95), &prefs));
    let after: Vec<_> = after.collect();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].title, "Memoria al 95%");
    assert_eq!(after[0].body, "Lo que más ocupa: zen.exe (1.0 GB).");
}

#[test]
fn heat_and_space_use_the_chosen_limit() {
    let disk = |mount: &str, total: u64| DiskInfo {
        mount: mount.into(),
        total,
        available: total / 20,
        ..Default::default()
    };
    let snapshot = Snapshot {
        memory_total: 100,
        gpus: vec![GpuInfo {
            name: "Radeon".into(),
            sensors: Sensors {
                temperature: Some(82.0),
                fan_rpm: None,
            },
            ..Default::default()
        }],
        disks: vec![disk("C:\\", 500 << 30), disk("F:\\", 4 << 30)],
        ..Default::default()
    };
    let titles = |prefs: &AlertPrefs| {
        let mut alerts = Alerts::default();
        let all = (0..60).flat_map(|s| alerts.observe(at(s), &snapshot, prefs));
        all.map(|alert| alert.title).collect::<Vec<_>>()
    };
    let mut prefs = AlertPrefs::default();
    assert_eq!(titles(&prefs), ["Queda el 5% libre en C:\\"]);
    prefs.cycle(Rule::GpuHeat, false);
    assert_eq!(prefs.describe(Rule::GpuHeat), "80 °C");
    for _ in 0..2 {
        prefs.cycle(Rule::DiskSpace, false);
    }
    assert_eq!(prefs.describe(Rule::DiskSpace), "no");
    assert_eq!(titles(&prefs), ["Gráfica a 82 °C"]);
}

fn group(parts: &[(&str, State, &str)]) -> Vec<Group> {
    let components = parts.iter().map(|(name, state, summary)| Component {
        life: None,
        replace: "",
        name: (*name).into(),
        state: *state,
        summary: (*summary).into(),
        facts: Vec::new(),
        advice: "Haz una copia.".into(),
    });
    vec![Group {
        name: "Discos",
        components: components.collect(),
    }]
}

#[test]
fn each_failure_is_announced_once_even_after_restarting() {
    let dir = std::env::temp_dir().join(format!("crazyterm-alerts-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("alerts.json");
    let prefs = AlertPrefs::default();
    let open = || Alerts {
        known: fs::read_to_string(&path)
            .map(|text| serde_json::from_str(&text).unwrap())
            .unwrap_or_default(),
        path: Some(path.clone()),
        ..Default::default()
    };
    let day = 86_400;
    let review = |alerts: &mut Alerts, seconds, groups: &[Group]| {
        alerts.review(at(seconds), Rule::Hardware, groups, &prefs)
    };
    let watch = group(&[("SSD", State::Watch, "Está gastado")]);
    let alert = review(&mut open(), 0, &watch).unwrap();
    assert_eq!(alert.title, "SSD");
    assert_eq!(alert.body, "Está gastado. Haz una copia.");

    // Aunque pasen días con la aplicación cerrada.
    let mut alerts = open();
    assert_eq!(review(&mut alerts, 5 * day, &watch), None);
    // Si empeora, avisa.
    let bad = group(&[("SSD", State::Bad, "Falla")]);
    assert!(review(&mut alerts, 5 * day, &bad).is_some());
    // Ya arreglado, si vuelve días después es otro problema.
    review(&mut alerts, 8 * day, &group(&[]));
    assert!(review(&mut alerts, 9 * day, &bad).is_some());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn simultaneous_failures_share_one_alert() {
    let mut alerts = Alerts::default();
    let groups = group(&[
        ("A", State::Bad, "Falla"),
        ("B", State::Watch, "Caliente"),
        ("GPU", State::Watch, VERY_HOT),
        ("Unidad C:", State::Watch, "Solo queda el 5% libre"),
        ("C", State::Tip, "Mejorable"),
    ]);
    let mut prefs = AlertPrefs::default();
    let alert = alerts.review(at(0), Rule::Hardware, &groups, &prefs);
    assert_eq!(alert.unwrap().title, "2 componentes necesitan atención");
    prefs.cycle(Rule::Care, true);
    assert_eq!(alerts.review(at(0), Rule::Care, &groups, &prefs), None);
}

#[test]
fn preferences_survive_and_ignore_nonsense() {
    let mut prefs = AlertPrefs::default();
    prefs.cycle(Rule::Memory, true);
    prefs.cycle(Rule::Hardware, true);
    assert_eq!(prefs.limit(Rule::Memory), Some(95));
    assert_eq!(prefs.describe(Rule::Hardware), "no");
    assert_eq!(AlertPrefs::load(&prefs.save(), None), prefs);

    let odd = BTreeMap::from([("cpu".into(), Some(1)), ("nada".into(), None)]);
    assert_eq!(AlertPrefs::load(&odd, None), AlertPrefs::default());
}
