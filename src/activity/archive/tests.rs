use chrono::TimeZone;
use pretty_assertions::assert_eq;

use super::*;
use crate::system::model::ProcessInfo;

/// Carpeta temporal que se borra al terminar la prueba.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("crazyterm-archive-{name}-{}", std::process::id());
        Self(std::env::temp_dir().join(name))
    }

    fn archive(&self) -> Archive {
        Archive::new(Some(self.0.clone()), 30, Duration::from_secs(1))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn time(day: u32, hour: u32, minute: u32) -> DateTime<Local> {
    Local
        .with_ymd_and_hms(2026, 5, day, hour, minute, 0)
        .unwrap()
}

fn snapshot(cpu: f32, apps: &[(&str, f32, u64)]) -> Snapshot {
    Snapshot {
        cpu,
        processes: apps
            .iter()
            .zip(1..)
            .map(|(&(name, cpu, memory), pid)| ProcessInfo {
                pid,
                name: name.into(),
                cpu,
                memory,
                read_rate: 10.0,
                start_time: 1,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn feed(archive: &mut Archive, from: DateTime<Local>, seconds: i64, snapshot: &Snapshot) {
    let mut insights = Insights::new(None);
    for second in 0..=seconds {
        let at = from + TimeDelta::seconds(second);
        insights.observe(at, snapshot);
        archive.observe(at, snapshot, &insights);
    }
}

#[test]
fn adds_up_sessions_of_the_same_day() {
    let folder = Folder::new("sessions");
    let busy = snapshot(30.0, &[("zen.exe", 10.0, 100), ("zen.exe", 10.0, 300)]);
    feed(&mut folder.archive(), time(4, 9, 0), 100, &busy);
    let idle = snapshot(10.0, &[("zen.exe", 0.0, 200), ("nota.exe", 0.0, 50)]);
    let mut archive = folder.archive();
    feed(&mut archive, time(4, 15, 0), 300, &idle);

    let summary = archive.summary(Period::Day(time(4, 0, 0).date_naive()), time(4, 16, 0));
    assert_eq!(summary.recorded, 400.0);
    assert_eq!(summary.slots.len(), 24);
    assert_eq!(summary.slots[9], ("09".into(), Some(30.0)));
    assert_eq!(summary.slots[10].1, None);
    let zen = summary
        .apps
        .iter()
        .find(|app| app.name == "zen.exe")
        .unwrap();
    // 20% durante 100 de 400 segundos, y 400 bytes frente a 200 el resto.
    assert_eq!((zen.cpu, zen.memory, zen.peak), (5.0, 250.0, 400));
    assert_eq!((zen.open, zen.io), (400.0, 20.0 * 100.0 + 10.0 * 300.0));
}

#[test]
fn splits_days_and_groups_them() {
    let folder = Folder::new("days");
    let mut archive = folder.archive();
    let now = snapshot(20.0, &[("a.exe", 1.0, 1)]);
    feed(&mut archive, time(4, 23, 59), 120, &now);
    let today = time(5, 12, 0);
    let periods = archive.periods(today.date_naive());
    assert_eq!(periods.len(), 4);
    assert_eq!(periods[3], Period::Day(time(4, 0, 0).date_naive()));

    let yesterday = archive.summary(periods[3], today);
    let week = archive.summary(Period::Last(7), today);
    assert_eq!((yesterday.recorded, week.recorded), (59.0, 120.0));
    assert_eq!(week.slots.len(), 7);
    assert_eq!(week.slots[5], ("4".into(), Some(20.0)));
    assert_eq!(week.slots[0].1, None);
}

#[test]
fn time_away_does_not_count() {
    let folder = Folder::new("gap");
    let mut archive = folder.archive();
    let insights = Insights::new(None);
    let now = snapshot(50.0, &[]);
    for minutes in [0, 60, 120] {
        let at = time(4, 9, 0) + TimeDelta::minutes(minutes);
        archive.observe(at, &now, &insights);
    }
    let day = Period::Day(time(4, 0, 0).date_naive());
    assert_eq!(archive.summary(day, time(4, 12, 0)).recorded, 0.0);
}

#[test]
fn only_one_window_records() {
    let folder = Folder::new("windows");
    let now = snapshot(20.0, &[("a.exe", 1.0, 1)]);
    let day = Period::Day(time(4, 0, 0).date_naive());
    let mut first = folder.archive();
    let mut second = folder.archive();
    feed(&mut first, time(4, 9, 0), 120, &now);
    feed(&mut second, time(4, 9, 0), 120, &now);
    assert_eq!(first.status(), Status::Recording);
    assert_eq!(second.status(), Status::OtherWindow);
    // Aun así, la otra puede consultar lo guardado.
    assert_eq!(second.summary(day, time(4, 9, 5)).recorded, 120.0);

    drop(first);
    feed(&mut second, time(4, 9, 10), 60, &now);
    assert_eq!(second.status(), Status::Recording);
    assert_eq!(second.summary(day, time(4, 9, 15)).recorded, 180.0);
}

#[test]
fn keeps_events_once() {
    let folder = Folder::new("events");
    let day = Period::Day(time(4, 0, 0).date_naive());
    for hour in [9, 10] {
        let mut archive = folder.archive();
        let mut insights = Insights::new(None);
        for second in 0..150 {
            let cpu = if (30..50).contains(&second) {
                90.0
            } else {
                5.0
            };
            let now = snapshot(cpu, &[("a.exe", cpu, 1)]);
            let at = time(4, hour, 0) + TimeDelta::seconds(second);
            insights.observe(at, &now);
            archive.observe(at, &now, &insights);
        }
    }
    let events = folder.archive().summary(day, time(4, 12, 0)).events;
    assert_eq!(events.len(), 2);
    assert!(events[0].start > events[1].start);
    assert!(events[1].text.contains("a.exe") && events[1].end.is_some());
}

#[test]
fn old_days_go_and_everything_else_stays() {
    let folder = Folder::new("prune");
    fs::create_dir_all(&folder.0).unwrap();
    for name in ["2026-01-01.json", "2026-05-01.json", "2020-notas.json"] {
        fs::write(folder.0.join(name), r#"{"hours":{},"events":[]}"#).unwrap();
    }
    fs::write(folder.0.join("2026-05-04.json"), "roto").unwrap();
    feed(&mut folder.archive(), time(4, 9, 0), 5, &snapshot(1.0, &[]));
    let exists = |name: &str| folder.0.join(name).exists();
    assert!(!exists("2026-01-01.json"));
    assert!(exists("2026-05-01.json") && exists("2020-notas.json"));
    // El archivo ilegible se aparta y el día empieza de nuevo.
    assert_eq!(
        fs::read_to_string(folder.0.join("2026-05-04.json.bad")).unwrap(),
        "roto"
    );
    assert!(read_day(&folder.0.join("2026-05-04.json")).is_ok());
}

#[test]
fn can_be_disabled() {
    let folder = Folder::new("disabled");
    let mut archive = Archive::new(Some(folder.0.clone()), 0, Duration::from_secs(1));
    feed(&mut archive, time(4, 9, 0), 5, &snapshot(1.0, &[]));
    assert_eq!(archive.status(), Status::Disabled);
    assert!(!folder.0.exists());
}
