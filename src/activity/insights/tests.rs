use pretty_assertions::assert_eq;

use super::*;

use crate::system::model::ProcessInfo;

fn start() -> DateTime<Local> {
    DateTime::from_timestamp(1_000_020, 0).unwrap().into()
}

fn process(pid: u32, name: &str, cpu: f32, memory_mb: u64) -> ProcessInfo {
    ProcessInfo {
        pid,
        name: name.into(),
        cpu,
        memory: memory_mb * MB,
        start_time: 1000 + u64::from(pid),
        ..Default::default()
    }
}

fn snapshot(cpu: f32, processes: Vec<ProcessInfo>) -> Snapshot {
    Snapshot {
        cpu,
        memory_used: 50,
        memory_total: 100,
        processes,
        ..Default::default()
    }
}

/// Alimenta una muestra por segundo y devuelve lo que se detectó.
fn run(seconds: i64, sample: impl Fn(i64) -> Snapshot) -> Vec<Event> {
    let mut insights = Insights::new(None);
    for second in 0..seconds {
        insights.observe(start() + TimeDelta::seconds(second), &sample(second));
    }
    insights.events().iter().cloned().collect()
}

#[test]
fn explains_a_cpu_peak() {
    let events = run(90, |second| {
        let busy = if (30..50).contains(&second) {
            60.0
        } else {
            0.0
        };
        snapshot(
            10.0 + busy,
            vec![
                process(1, "cargo.exe", busy, 50),
                process(2, "zen.exe", 5.0, 50),
            ],
        )
    });
    assert_eq!(events.len(), 1, "{events:?}");
    let event = &events[0];
    assert!(
        event
            .text
            .starts_with("La CPU subió al 70%: cargo.exe usó el"),
        "{}",
        event.text
    );
    let began = (event.start - start()).num_seconds();
    let ended = (event.end.unwrap() - start()).num_seconds();
    assert!(
        (28..=32).contains(&began) && (50..=54).contains(&ended),
        "{began} {ended}"
    );
}

#[test]
fn does_not_blame_an_app_without_evidence() {
    let peak = |processes: fn() -> Vec<ProcessInfo>| {
        run(40, move |second| {
            snapshot(if second < 20 { 5.0 } else { 70.0 }, processes())
        })
    };
    let events = peak(|| vec![process(1, "a.exe", 2.0, 50)]);
    assert!(events[0].text.contains("ninguna app destaca"));
    assert!(events[0].detail.contains("administrador"));
    assert_eq!(events[0].end, None);

    let events = peak(|| {
        (1..=10)
            .map(|i| process(i, &format!("{i}.exe"), 6.0, 50))
            .collect()
    });
    assert!(events[0].detail.contains("varias apps"));
}

#[test]
fn ordinary_ups_and_downs_are_not_news() {
    // Oscilaciones suaves, un pico de un instante y carga alta desde el principio.
    assert!(run(120, |s| snapshot(10.0 + (s % 7) as f32 * 2.0, vec![])).is_empty());
    assert!(run(120, |s| snapshot(if s == 60 { 60.0 } else { 10.0 }, vec![])).is_empty());
    assert!(run(120, |_| snapshot(60.0, vec![])).is_empty());
}

#[test]
fn reports_full_memory_once() {
    let events = run(60, |second| {
        let used = if !(10..=40).contains(&second) {
            80
        } else {
            91 + (second % 2) as u64
        };
        Snapshot {
            memory_used: used,
            ..snapshot(5.0, vec![process(1, "zen.exe", 0.0, 2048)])
        }
    });
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0].text,
        "La memoria llegó al 92%: lo que más ocupa es zen.exe, con 2.0 GB"
    );
    assert!(events[0].end.is_some());
}

#[test]
fn notices_memory_that_keeps_growing() {
    let grow = |second: i64| {
        // Sube 40 MB por minuto, con vaivenes, y se detiene a los diez minutos.
        let steady = second.min(600) as u64 * 40 / 60;
        snapshot(
            5.0,
            vec![process(
                1,
                "zen.exe",
                0.0,
                500 + steady + (second % 5) as u64,
            )],
        )
    };
    let events = run(500, grow);
    assert_eq!(events.len(), 1, "{events:?}");
    assert!(
        events[0].text.starts_with("zen.exe lleva"),
        "{}",
        events[0].text
    );
    assert_eq!(events[0].end, None);
    let events = run(800, grow);
    assert_eq!(events.len(), 1);
    assert!(events[0].end.is_some());

    // Ocupar mucho sin crecer no es una fuga.
    assert!(
        run(800, |_| snapshot(
            5.0,
            vec![process(1, "zen.exe", 0.0, 4000)]
        ))
        .is_empty()
    );
}

#[test]
fn notices_a_restart_loop_but_not_a_build() {
    let events = run(100, |second| {
        let mut processes = vec![process(1, "fijo.exe", 0.0, 10)];
        if second % 10 < 5 {
            processes.push(process(100 + second as u32 / 10, "falla.exe", 0.0, 10));
        }
        snapshot(5.0, processes)
    });
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(
        events[0].text,
        "falla.exe se abrió y se cerró 9 veces en 2 minutos"
    );

    let build = |second: i64| {
        let pid = 100 + second as u32;
        snapshot(
            5.0,
            (0..3)
                .map(|i| process(pid + i, "rustc.exe", 0.0, 10))
                .collect(),
        )
    };
    assert!(run(100, build).is_empty());
}

#[test]
fn reports_when_a_big_app_closes() {
    let events = run(20, |second| {
        let mut processes = vec![process(1, "chica.exe", 0.0, 20)];
        if second < 10 {
            processes = vec![
                process(2, "juego.exe", 0.0, 1536),
                process(3, "nota.exe", 0.0, 9),
            ];
        }
        snapshot(5.0, processes)
    });
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(
        events[0].text,
        "Se cerró juego.exe y dejó libres unos 1.5 GB"
    );
    assert_eq!((events[0].peak - start()).num_seconds(), 9);
}

#[test]
fn learns_programs_before_calling_them_new() {
    let path = std::env::temp_dir().join(format!("crazyterm-programs-{}.json", std::process::id()));
    let _ = fs::remove_file(&path);
    let old = || snapshot(5.0, vec![process(1, "zen.exe", 0.0, 10)]);
    {
        let mut insights = Insights::new(Some(path.clone()));
        for second in 0..=300 {
            insights.observe(start() + TimeDelta::seconds(second), &old());
        }
        assert_eq!(insights.learning_left(), 300);
    }
    // La siguiente sesión sigue aprendiendo donde quedó la anterior.
    let mut insights = Insights::new(Some(path.clone()));
    for second in 0..=300 {
        insights.observe(start() + TimeDelta::seconds(second), &old());
    }
    assert_eq!(insights.learning_left(), 0);
    assert!(insights.events().is_empty());

    let mut child = process(9, "setup.exe", 0.0, 10);
    child.parent = Some(1);
    child.exe = Some(r"C:\setup.exe".into());
    for second in 301..310 {
        let mut now = old();
        now.processes.push(child.clone());
        insights.observe(start() + TimeDelta::seconds(second), &now);
    }
    drop(insights);
    let again = Insights::new(Some(path.clone()));
    fs::remove_file(&path).unwrap();
    assert!(again.programs.saved.programs.contains("setup.exe"));

    let mut fresh = Insights::new(None);
    fresh.programs.saved.learned_seconds = LEARNING_SECONDS;
    let mut now = old();
    now.processes.push(child);
    fresh.observe(start(), &now);
    assert_eq!(fresh.events().len(), 2);
    assert_eq!(
        fresh.events()[1].text,
        "Primera vez que se ve setup.exe, abierto por zen.exe"
    );
    assert!(fresh.events()[1].detail.contains(r"C:\setup.exe"));
}

#[test]
fn describes_spans() {
    assert_eq!(describe_span(TimeDelta::seconds(40)), "40 s");
    assert_eq!(describe_span(TimeDelta::seconds(725)), "12 min");
    assert_eq!(describe_span(TimeDelta::seconds(7500)), "2 h 5 min");
}
