use pretty_assertions::assert_eq;

use super::{assess::*, report::*, *};

const HEALTHY: &str = r#"{
    "cpus":[{"name":"AMD Ryzen 5 5600X  ","maker":"AuthenticAMD","cores":6,"threads":12,"mhz":3701,"cache":32768,"socket":"AM4"}],
    "board":{"maker":"MSI","name":"B450M","bios":"P.F0","date":"2022-07-26"},
    "modules":[{"bank":"A","slot":"DIMM 1","size":8589934592,"maker":"Unknown","part":"CMK16GX4M2D3600C18  ","kind":26,"mhz":3600,"millivolts":1350}],
    "slots":4,
    "networks":[{"name":"Wifi","maker":"Intel","speed":130000000}],
    "monitors":[{"name":"Odyssey","maker":"SAM","year":2026}],
    "sounds":[{"name":"Audio","maker":"Realtek"}],
    "disks":[{"number":"1","name":"ST2000","media":3,"health":0,"size":2000398934016,"wear":null,"hours":null}],
    "volumes":[{"letter":"C","health":0,"size":1000,"free":510}],
    "gpus":[{"name":"RTX","code":0,"driver":"32.0"}],
    "devices":[{"name":"Webcam","code":22}],
    "events":[]}"#;

fn healthy() -> Report {
    serde_json::from_str(HEALTHY).unwrap()
}

/// Equipo con un apagado inesperado y todo lo demás bien.
pub fn sample() -> Vec<Group> {
    let mut report = healthy();
    report.events = Some(vec![event("Microsoft-Windows-Kernel-Power", 41, 1, "0")]);
    super::assess(&report)
}

fn assess(report: &Report) -> Vec<Component> {
    let groups = super::assess(report);
    groups
        .into_iter()
        .flat_map(|group| group.components)
        .collect()
}

fn event(provider: &str, id: u32, level: u32, data: &str) -> Event {
    Event {
        provider: provider.into(),
        id,
        level,
        data: data.into(),
        time: 1_000_000,
    }
}

fn find(components: &[Component], name: &str) -> Component {
    let found = components.iter().find(|component| component.name == name);
    found.unwrap_or_else(|| panic!("falta {name}")).clone()
}

fn with_event(event: Event, name: &str) -> Component {
    let mut report = healthy();
    report.events = Some(vec![event]);
    find(&assess(&report), name)
}

#[test]
fn a_healthy_computer_has_no_problems() {
    let components = assess(&healthy());
    assert_eq!(components.len(), 12);
    for component in &components {
        assert_eq!(component.state, State::Good, "{component:?}");
    }
    let disk = find(&components, "ST2000");
    assert!(
        disk.facts
            .contains(&("Temperatura", "no disponible".into()))
    );
    assert!(
        disk.facts
            .contains(&("Desgaste", "requiere administrador".into()))
    );
}

#[test]
fn what_cannot_be_read_is_never_good() {
    let components = assess(&serde_json::from_str("{}").unwrap());
    assert_eq!(components.len(), 12);
    for component in &components {
        assert_eq!(component.state, State::Unknown, "{component:?}");
    }
    // Un disco sano según Windows sigue siéndolo, pero sin afirmar que no dio errores.
    let mut report = healthy();
    report.events = None;
    let disk = find(&assess(&report), "ST2000");
    assert!(disk.facts.contains(&("Errores", "no disponible".into())));
    report.disks.as_mut().unwrap()[0].health = 5;
    assert_eq!(find(&assess(&report), "ST2000").state, State::Unknown);
}

#[test]
fn explains_sudden_shutdowns() {
    let power = "Microsoft-Windows-Kernel-Power";
    let cut = with_event(event(power, 41, 1, "0"), "Estabilidad");
    assert_eq!(cut.state, State::Watch);
    assert_eq!(cut.summary, "Se apagó de golpe 1 vez en 30 días");
    assert!(cut.advice.contains("cortarse la luz"));
    let blue = with_event(event(power, 41, 1, "278"), "Estabilidad");
    assert!(blue.advice.contains("pantallas azules"));
}

#[test]
fn hardware_errors_reach_the_right_component() {
    let whea = "Microsoft-Windows-WHEA-Logger";
    let state = |id, level, name| with_event(event(whea, id, level, ""), name).state;
    assert_eq!(state(19, 3, "AMD Ryzen 5 5600X"), State::Watch);
    assert_eq!(state(18, 2, "AMD Ryzen 5 5600X"), State::Bad);
    assert_eq!(state(5, 4, "AMD Ryzen 5 5600X"), State::Good);
    assert_eq!(state(47, 3, "Memoria en conjunto"), State::Watch);
    assert_eq!(state(47, 3, "AMD Ryzen 5 5600X"), State::Good);

    let test = "Microsoft-Windows-MemoryDiagnostics-Results";
    assert_eq!(
        with_event(event(test, 1202, 2, ""), "Memoria en conjunto").state,
        State::Bad
    );
    assert_eq!(
        with_event(event(test, 1201, 4, ""), "Memoria en conjunto").state,
        State::Good
    );
    assert_eq!(
        with_event(event("Display", 4101, 3, ""), "RTX").state,
        State::Watch
    );

    let disk = |data| with_event(event("disk", 7, 2, data), "ST2000").state;
    assert_eq!(disk(r"\Device\Harddisk1\DR1"), State::Watch);
    // Es otro disco, aunque el número empiece igual.
    assert_eq!(disk(r"\Device\Harddisk11\DR1"), State::Good);
}

#[test]
fn disks_warn_about_failure_wear_and_heat() {
    let check = |change: fn(&mut Disk)| {
        let mut disk = healthy().disks.unwrap().remove(0);
        change(&mut disk);
        physical_disk(&disk, Some(&[])).state
    };
    assert_eq!(check(|disk| disk.health = 2), State::Bad);
    assert_eq!(check(|disk| disk.health = 1), State::Watch);
    assert_eq!(check(|disk| disk.wear = Some(95)), State::Watch);
    assert_eq!(check(|disk| disk.temperature = Some(44)), State::Good);
    assert_eq!(check(|disk| disk.temperature = Some(60)), State::Watch);
    // Un SSD aguanta más.
    assert_eq!(
        check(|disk| (disk.media, disk.temperature) = (4, Some(60))),
        State::Good
    );
}

#[test]
fn only_measured_wear_becomes_a_percentage() {
    let life = |media, wear| {
        let disk = Disk {
            media,
            wear,
            ..Disk::default()
        };
        physical_disk(&disk, Some(&[])).life
    };
    assert_eq!(life(4, Some(7)), Some(Life::Left(93.0)));
    assert_eq!(life(4, None), Some(Life::NeedsAdmin));
    // En un disco duro ese contador no significa nada.
    assert_eq!(life(3, Some(0)), Some(Life::NotMeasured));
    let components = assess(&healthy());
    assert_eq!(find(&components, "RTX").life, Some(Life::NotMeasured));
    assert_eq!(find(&components, "Unidad C:").life, None);
}

#[test]
fn batteries_lose_capacity() {
    let state = |full| {
        battery(&Battery {
            charge: Some(80.0),
            full,
            design: Some(50_000),
        })
        .state
    };
    assert_eq!(state(Some(48_000)), State::Good);
    assert_eq!(state(Some(35_000)), State::Watch);
    assert_eq!(state(Some(20_000)), State::Bad);
    assert_eq!(state(None), State::Unknown);
}

#[test]
fn describes_parts_of_any_brand() {
    let mut report = healthy();
    let cpu = &mut report.cpus.as_mut().unwrap()[0];
    (cpu.name, cpu.maker) = ("Core i5-13400F".into(), "GenuineIntel".into());
    let gpus = report.gpus.as_mut().unwrap();
    gpus.push(Gpu {
        name: "AMD Radeon RX 7600".into(),
        maker: "Advanced Micro Devices, Inc.".into(),
        memory: Some(8 << 30),
        sensors: Sensors {
            temperature: Some(90.0),
            fan_rpm: Some(1500),
        },
        ..Gpu::default()
    });
    let components = assess(&report);
    let cpu = find(&components, "Core i5-13400F");
    assert!(cpu.facts.contains(&("Fabricante", "Intel".into())));
    assert!(
        cpu.facts
            .contains(&("Núcleos", "6 físicos · 12 lógicos".into()))
    );
    let gpu = find(&components, "AMD Radeon RX 7600");
    assert_eq!(gpu.state, State::Watch);
    assert!(gpu.facts.contains(&("Memoria propia", "8.0 GB".into())));
    assert!(gpu.facts.contains(&("Ventilador", "1500 rpm".into())));
    let memory = find(&components, "Memoria en conjunto");
    assert!(
        memory
            .facts
            .contains(&("Ranuras", "1 en uso, 3 libres".into()))
    );
}

#[test]
fn notices_memory_below_its_speed() {
    let mut report = healthy();
    report.modules.as_mut().unwrap()[0].mhz = Some(2133);
    let module = find(&assess(&report), "Módulo 1");
    assert_eq!(module.state, State::Tip);
    assert_eq!(module.summary, "8.0 GB DDR4 a 2133 MHz, admite 3600");
    // Un fabricante sin identificar no se muestra.
    assert!(module.facts.iter().all(|(name, _)| *name != "Fabricante"));

    assert_eq!(rated_speed("F4-3200C16-8GVKB"), Some(3200));
    assert_eq!(rated_speed("CMK32GX5M2B6000C36"), Some(6000));
    for ambiguous in [
        "KF436C17BB/8",
        "M471A1K43CB1-CTD",
        "HMA81GS6CJR8N",
        "",
        "12345C16",
    ] {
        assert_eq!(rated_speed(ambiguous), None, "{ambiguous}");
    }
}

#[test]
fn several_problems_at_once() {
    let mut report = healthy();
    report.volumes.as_mut().unwrap()[0].free = 20;
    report.devices.as_mut().unwrap()[0].code = 28;
    report.gpus.as_mut().unwrap()[0].code = 43;
    let components = assess(&report);
    let count = |state| components.iter().filter(|c| c.state == state).count();
    assert_eq!((count(State::Bad), count(State::Watch)), (1, 2));
    let devices = find(&components, "Dispositivos");
    assert_eq!(devices.facts, [("Falla", "Webcam (código 28)".to_owned())]);
}
