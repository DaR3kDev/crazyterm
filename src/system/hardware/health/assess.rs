//! Decide cómo está cada pieza y qué conviene hacer.

use std::collections::BTreeMap;

use chrono::{DateTime, Local};

use super::{
    Component, Group, Life, State,
    report::{
        Battery, Board, Cpu, Device, Disk, Event, Gpu, Module, Monitor, Network, Report, Sound,
        Volume,
    },
};
use crate::system::format::{format_bytes, percent};

const HOT_HARD_DISK: i16 = 55;

const HOT_SSD: i16 = 70;

const HOT_GPU: f32 = 85.0;

const LOW_SPACE: f32 = 10.0;

/// Resúmenes que también vigilan los avisos, con el límite que elige el usuario.
pub const LOW_SPACE_SUMMARY: &str = "Solo queda el";

pub const VERY_HOT: &str = "Está muy caliente";

pub(super) fn assess(report: &Report) -> Vec<Group> {
    /// Una pieza por elemento, o el aviso de que no se pudieron leer.
    fn each<T>(
        name: &'static str,
        items: &Option<Vec<T>>,
        describe: impl Fn(&T) -> Component,
    ) -> Vec<Component> {
        match items {
            Some(items) => items.iter().map(describe).collect(),
            None => vec![unknown(name)],
        }
    }
    let events = report.events.as_deref();
    let mut memories = vec![memory(report, events)];
    match &report.modules {
        Some(modules) => memories.extend(modules.iter().enumerate().map(|(i, m)| module(i, m))),
        None => memories.push(unknown("Módulos")),
    }
    let mut storage = each("Discos", &report.disks, |disk| physical_disk(disk, events));
    storage.extend(each("Unidades", &report.volumes, volume));
    let groups = [
        (
            "Equipo",
            vec![
                stability(events),
                report
                    .board
                    .as_ref()
                    .map_or_else(|| unknown("Placa base"), board),
                report
                    .devices
                    .as_deref()
                    .map_or_else(|| unknown("Dispositivos"), devices),
            ],
        ),
        (
            "Procesador",
            each("Procesador", &report.cpus, |cpu| processor(cpu, events)),
        ),
        ("Memoria", memories),
        (
            "Gráfica",
            each("Gráfica", &report.gpus, |gpu| graphics(gpu, events)),
        ),
        ("Discos", storage),
        ("Red", each("Red", &report.networks, network)),
        ("Pantalla", each("Pantallas", &report.monitors, monitor)),
        ("Sonido", each("Sonido", &report.sounds, sound)),
        ("Batería", report.battery.iter().map(battery).collect()),
    ];
    groups
        .into_iter()
        .filter(|(_, components)| !components.is_empty())
        .map(|(name, components)| Group { name, components })
        .collect()
}

fn unknown(name: &str) -> Component {
    Component {
        life: None,
        replace: "",
        name: name.into(),
        state: State::Unknown,
        summary: "Windows no entregó este dato".into(),
        facts: Vec::new(),
        advice: "No significa que haya un problema: simplemente no se puede saber.".into(),
    }
}

fn from<'a>(events: &'a [Event], provider: &'a str) -> impl Iterator<Item = &'a Event> {
    events
        .iter()
        .filter(move |event| event.provider == provider)
}

fn whea(events: &[Event]) -> impl Iterator<Item = &Event> {
    // Los informativos (4) no son errores.
    from(events, "Microsoft-Windows-WHEA-Logger").filter(|event| (1..=3).contains(&event.level))
}

fn is_memory_error(event: &Event) -> bool {
    matches!(event.id, 46 | 47)
}

fn date(time: i64) -> String {
    DateTime::from_timestamp(time, 0).map_or_else(String::new, |at| {
        at.with_timezone(&Local).format("%d/%m %H:%M").to_string()
    })
}

fn times(count: usize) -> String {
    if count == 1 {
        "1 vez".into()
    } else {
        format!("{count} veces")
    }
}

fn stability(events: Option<&[Event]>) -> Component {
    let Some(events) = events else {
        return unknown("Estabilidad");
    };
    let failures: Vec<_> = from(events, "Microsoft-Windows-Kernel-Power")
        .filter(|event| event.id == 41)
        .collect();
    let mut component = Component {
        life: None,
        replace: "",
        name: "Estabilidad".into(),
        state: State::Good,
        summary: "Sin apagados inesperados en 30 días".into(),
        facts: Vec::new(),
        advice: "Windows siempre pudo cerrarse bien.".into(),
    };
    if failures.is_empty() {
        return component;
    }
    // Windows anota el código de error si fue una pantalla azul, y 0 si no llegó a verlo.
    let blue = failures.iter().filter(|event| event.data != "0").count();
    component.state = State::Watch;
    component.summary = format!("Se apagó de golpe {} en 30 días", times(failures.len()));
    component.facts.push(("Pantallas azules", blue.to_string()));
    component.facts.extend(
        failures
            .iter()
            .take(8)
            .map(|event| ("Ocurrió", date(event.time))),
    );
    component.advice = if blue == failures.len() {
        "Fueron pantallas azules. Suelen venir de un controlador o de la memoria: actualiza los \
         controladores y pasa el diagnóstico de memoria (mdsched)."
    } else {
        "Windows no pudo cerrarse. Pasa al cortarse la luz, al mantener pulsado el botón de \
         encendido o si el equipo se congela. Si no fuiste tú ni la luz, revisa la fuente de \
         alimentación y las temperaturas."
    }
    .into();
    component
}

fn processor(cpu: &Cpu, events: Option<&[Event]>) -> Component {
    let name = match cpu.name.trim() {
        "" => "Procesador",
        name => name,
    };
    let maker = match cpu.maker.as_str() {
        "AuthenticAMD" => "AMD",
        "GenuineIntel" => "Intel",
        other => other,
    };
    let mut facts = Vec::new();
    push(&mut facts, "Fabricante", maker);
    if let (Some(cores), Some(threads)) = (cpu.cores, cpu.threads) {
        facts.push(("Núcleos", format!("{cores} físicos · {threads} lógicos")));
    }
    if let Some(mhz) = cpu.mhz {
        facts.push((
            "Velocidad base",
            format!("{:.1} GHz", f64::from(mhz) / 1000.0),
        ));
    }
    if let Some(cache @ 1..) = cpu.cache {
        facts.push(("Caché L3", format!("{} MB", cache / 1024)));
    }
    push(&mut facts, "Zócalo", &cpu.socket);
    let Some(events) = events else {
        return Component {
            facts,
            summary: "No se pudo leer si tuvo errores".into(),
            ..unknown(name)
        };
    };
    let errors: Vec<_> = whea(events)
        .filter(|event| !is_memory_error(event))
        .collect();
    let fatal = errors.iter().any(|event| event.level < 3);
    facts.push(("Temperatura", "Windows no la ofrece".into()));
    if let Some(last) = errors.first() {
        facts.push(("Último error", date(last.time)));
    }
    let (state, summary, advice) = match (errors.len(), fatal) {
        (0, _) => (
            State::Good,
            "Sin errores de hardware en 30 días".into(),
            "Windows anota los fallos que el propio procesador detecta, y no hay ninguno.",
        ),
        (count, false) => (
            State::Watch,
            format!("Corrigió errores de hardware {}", times(count)),
            "Se corrigieron solos. Si se repiten, quita el overclock y actualiza la BIOS.",
        ),
        (count, true) => (
            State::Bad,
            format!("Falló por hardware {}", times(count)),
            "Son errores que no se pudieron corregir. Quita el overclock, revisa la refrigeración \
             y, si siguen, lleva el equipo a revisar.",
        ),
    };
    Component {
        life: Some(Life::NotMeasured),
        replace: "Casi nunca se desgasta. Cámbialo si pasa del 90% a menudo con lo que haces, o si da errores.",
        name: name.into(),
        state,
        summary,
        facts,
        advice: advice.into(),
    }
}

fn memory(report: &Report, events: Option<&[Event]>) -> Component {
    let mut facts = Vec::new();
    if let Some(modules) = &report.modules {
        let total: u64 = modules.iter().filter_map(|module| module.size).sum();
        facts.push(("Instalada", format_bytes(total as f64)));
        // Algunos portátiles declaran menos ranuras de las que tienen.
        let used = modules.len();
        facts.push(match report.slots.checked_sub(used) {
            Some(free) => ("Ranuras", format!("{used} en uso, {free} libres")),
            None => ("Módulos", used.to_string()),
        });
    }
    let Some(events) = events else {
        return Component {
            facts,
            summary: "No se pudo leer si tuvo errores".into(),
            ..unknown("Memoria en conjunto")
        };
    };
    let errors = whea(events).filter(|event| is_memory_error(event)).count();
    let test = from(events, "Microsoft-Windows-MemoryDiagnostics-Results").next();
    let failed = test.is_some_and(|event| matches!(event.id, 1102 | 1202));
    let result = match test {
        Some(event) if failed => format!("con errores, {}", date(event.time)),
        Some(event) => format!("sin errores, {}", date(event.time)),
        None => "no se ha hecho en 30 días".into(),
    };
    facts.push(("Diagnóstico", result));
    let (state, summary) = if failed {
        (State::Bad, "El diagnóstico encontró errores".into())
    } else if errors > 0 {
        (State::Watch, format!("Dio errores {}", times(errors)))
    } else {
        (State::Good, "Sin errores registrados en 30 días".into())
    };
    let advice = if state == State::Good {
        "La memoria común no avisa de sus propios fallos. Para comprobarla a fondo, ejecuta \
         mdsched, que reinicia el equipo."
    } else {
        "Prueba los módulos de uno en uno para saber cuál falla, y cámbialo."
    };
    Component {
        life: None,
        replace: "",
        name: "Memoria en conjunto".into(),
        state,
        summary,
        facts,
        advice: advice.into(),
    }
}

/// Añade el dato solo si Windows lo conoce.
fn push(facts: &mut Vec<(&'static str, String)>, name: &'static str, value: &str) {
    let value = value.trim();
    let filler = ["", "unknown", "default string", "to be filled by o.e.m."];
    if !filler.contains(&value.to_lowercase().as_str()) {
        facts.push((name, value.into()));
    }
}

/// Velocidad anunciada en el modelo, como el 3600 de "CMK16GX4M2D3600C18".
/// Solo reconoce el formato inequívoco: cuatro cifras, una C y la latencia.
pub(super) fn rated_speed(part: &str) -> Option<u32> {
    let bytes = part.as_bytes();
    (0..bytes.len().saturating_sub(5)).find_map(|start| {
        let digits = &bytes[start..start + 4];
        let alone = start == 0 || !bytes[start - 1].is_ascii_digit();
        let latency = bytes[start + 4] == b'C' && bytes[start + 5].is_ascii_digit();
        if !alone || !latency || !digits.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let speed = std::str::from_utf8(digits).ok()?.parse().ok()?;
        (1600..=9999).contains(&speed).then_some(speed)
    })
}

fn module(index: usize, module: &Module) -> Component {
    let kind = match module.kind {
        Some(20) => "DDR",
        Some(21) => "DDR2",
        Some(24) => "DDR3",
        Some(26) => "DDR4",
        Some(27) => "LPDDR",
        Some(28) => "LPDDR2",
        Some(29) => "LPDDR3",
        Some(30) => "LPDDR4",
        Some(34) => "DDR5",
        Some(35) => "LPDDR5",
        _ => "",
    };
    let size = module
        .size
        .map_or_else(String::new, |size| format_bytes(size as f64));
    let speed = module.mhz.filter(|mhz| *mhz > 0);
    let at = speed.map_or_else(String::new, |mhz| format!("a {mhz} MHz"));
    let words = [size.as_str(), kind, at.as_str()];
    let words: Vec<_> = words.into_iter().filter(|word| !word.is_empty()).collect();
    let mut summary = words.join(" ");

    let mut facts = Vec::new();
    push(&mut facts, "Fabricante", &module.maker);
    push(&mut facts, "Modelo", &module.part);
    push(&mut facts, "Tamaño", &size);
    push(&mut facts, "Tipo", kind);
    if let Some(mhz) = speed {
        facts.push(("Velocidad", format!("{mhz} MHz")));
    }
    let rated = rated_speed(&module.part);
    if let Some(rated) = rated {
        facts.push(("Según su modelo", format!("{rated} MHz")));
    }
    if let Some(millivolts @ 1..) = module.millivolts {
        facts.push((
            "Voltaje",
            format!("{:.2} V", f64::from(millivolts) / 1000.0),
        ));
    }
    push(
        &mut facts,
        "Ranura",
        &format!("{} {}", module.bank, module.slot),
    );

    // Los valores se redondean de forma distinta: 3600 puede figurar como 3594 o 3600.
    let slow = match (rated, speed) {
        (Some(rated), Some(speed)) if speed + 100 < rated => Some(rated),
        _ => None,
    };
    let (state, advice) = if let Some(rated) = slow {
        summary = format!("{summary}, admite {rated}");
        (
            State::Tip,
            "Funciona por debajo de la velocidad que indica su modelo. Se activa en la BIOS con \
             el perfil XMP, DOCP o EXPO, si la placa y el procesador lo admiten. Si el equipo se \
             vuelve inestable, vuelve a desactivarlo.",
        )
    } else {
        (State::Good, "Windows lo reconoce y lo está usando.")
    };
    Component {
        life: Some(Life::NotMeasured),
        replace: "Suele durar más que el equipo. Cámbiala si el diagnóstico da errores; amplíala si sueles pasar del 80% de uso.",
        name: format!("Módulo {}", index + 1),
        state,
        summary,
        facts,
        advice: advice.into(),
    }
}

fn board(board: &Board) -> Component {
    let mut facts = Vec::new();
    push(&mut facts, "Fabricante", &board.maker);
    push(&mut facts, "Modelo", &board.name);
    push(&mut facts, "Versión de BIOS", &board.bios);
    push(&mut facts, "Fecha de BIOS", &board.date);
    let year = board.date.get(..4).unwrap_or("fecha desconocida");
    Component {
        life: Some(Life::NotMeasured),
        replace: "Cámbiala si falla o si no admite el procesador que quieres.",
        name: "Placa base".into(),
        state: State::Good,
        summary: format!("{}, BIOS de {year}", board.name.trim()),
        facts,
        advice: "Actualizar la BIOS solo merece la pena si arregla un problema que tengas o añade \
                 algo que necesites."
            .into(),
    }
}

fn network(network: &Network) -> Component {
    let mut facts = Vec::new();
    push(&mut facts, "Fabricante", &network.maker);
    let summary = match network.speed {
        Some(speed) => {
            let mbps = speed as f64 / 1e6;
            let speed = if mbps >= 1000.0 {
                format!("{:.1} Gbps", mbps / 1000.0)
            } else {
                format!("{mbps:.0} Mbps")
            };
            facts.push(("Velocidad", speed.clone()));
            format!("Conectada a {speed}")
        }
        None => "Sin conexión".into(),
    };
    Component {
        life: None,
        replace: "",
        name: network.name.clone(),
        state: State::Good,
        summary,
        facts,
        advice: "Es la velocidad del enlace con tu router, no la de tu internet.".into(),
    }
}

fn monitor(monitor: &Monitor) -> Component {
    let maker = match monitor.maker.as_str() {
        "SAM" => "Samsung",
        "GSM" => "LG",
        "DEL" => "Dell",
        "HWP" | "HPN" => "HP",
        "ACR" => "Acer",
        "AUS" => "ASUS",
        "BNQ" => "BenQ",
        "LEN" => "Lenovo",
        "PHL" => "Philips",
        other => other,
    };
    let mut facts = Vec::new();
    push(&mut facts, "Fabricante", maker);
    if let Some(year @ 1990..) = monitor.year {
        facts.push(("Fabricado en", year.to_string()));
    }
    Component {
        life: None,
        replace: "",
        name: match monitor.name.trim() {
            "" => "Pantalla integrada".into(),
            name => name.into(),
        },
        state: State::Good,
        summary: format!("{maker}, conectada"),
        facts,
        advice: "La resolución y los hercios que usa aparecen en la gráfica.".into(),
    }
}

fn sound(sound: &Sound) -> Component {
    let mut facts = Vec::new();
    push(&mut facts, "Fabricante", &sound.maker);
    Component {
        life: None,
        replace: "",
        name: sound.name.clone(),
        state: State::Good,
        summary: "Reconocido por Windows".into(),
        facts,
        advice: "Si no se oye, comprueba que sea la salida elegida en Windows.".into(),
    }
}

pub(super) fn physical_disk(disk: &Disk, events: Option<&[Event]>) -> Component {
    let (kind, hot) = match disk.media {
        3 => ("disco duro", HOT_HARD_DISK),
        4 => ("SSD", HOT_SSD),
        _ => ("disco", HOT_HARD_DISK),
    };
    // El registro nombra el disco como \Device\Harddisk1\DR1.
    let device = format!(r"\Harddisk{}\", disk.number);
    let errors = events.map(|events| {
        from(events, "disk")
            .filter(|event| (1..=3).contains(&event.level) && event.data.contains(&device))
            .count()
    });
    let too_hot = disk.temperature.is_some_and(|degrees| degrees >= hot);
    let worn = disk.wear.is_some_and(|wear| wear >= 90);
    let backup = "Haz una copia de lo importante cuanto antes";
    let (state, summary, advice) = match disk.health {
        2 => (
            State::Bad,
            "Windows dice que está fallando".into(),
            format!("{backup} y cambia el disco."),
        ),
        1 => (
            State::Watch,
            "Windows avisa de un posible fallo".into(),
            format!("{backup} y vigila si empeora."),
        ),
        _ if errors.is_some_and(|count| count > 0) => (
            State::Watch,
            format!("Dio errores {} en 30 días", times(errors.unwrap_or(0))),
            format!("{backup}. A veces es solo el cable: prueba a cambiarlo."),
        ),
        _ if worn => (
            State::Watch,
            "Le queda poca vida útil".into(),
            format!("{backup} y piensa en cambiarlo."),
        ),
        _ if too_hot => (
            State::Watch,
            "Está demasiado caliente".into(),
            "El calor acorta su vida. Revisa la ventilación y el polvo.".into(),
        ),
        0 => (
            State::Good,
            "Windows no detecta fallos".into(),
            "Aun así, un disco puede fallar sin avisar: ten siempre una copia.".into(),
        ),
        _ => (
            State::Unknown,
            "El disco no informa de su estado".into(),
            "Es normal en memorias USB y en algunos discos externos.".into(),
        ),
    };
    let (life, replace) = match (disk.media, disk.wear) {
        (_, Some(wear)) if disk.media != 3 => (
            Life::Left(100_u32.saturating_sub(wear) as f32),
            "Cámbialo al acercarse al 10%, o antes si da errores.",
        ),
        (3, _) => (
            Life::NotMeasured,
            "Un disco duro no mide su desgaste. Cámbialo al primer error, y vigílalo a partir de unos 5 años de uso.",
        ),
        _ => (
            Life::NeedsAdmin,
            "Cámbialo al acercarse al 10%, o antes si da errores.",
        ),
    };
    let admin = || "requiere administrador".to_owned();
    Component {
        life: Some(life),
        replace,
        name: disk.name.trim().into(),
        state,
        summary,
        facts: vec![
            (
                "Tipo",
                format!("{kind} de {}", format_bytes(disk.size as f64)),
            ),
            ("Conexión", disk.bus.clone()),
            ("Firmware", disk.firmware.trim().into()),
            ("Temperatura", degrees(disk.temperature)),
            (
                "Desgaste",
                disk.wear.map_or_else(admin, |wear| format!("{wear}%")),
            ),
            (
                "Uso",
                disk.hours
                    .map_or_else(admin, |hours| format!("{hours} horas")),
            ),
            (
                "Errores",
                errors.map_or_else(|| "no disponible".into(), |count| count.to_string()),
            ),
        ],
        advice,
    }
}

fn degrees(value: Option<impl std::fmt::Display>) -> String {
    value.map_or_else(|| "no disponible".into(), |value| format!("{value:.0} °C"))
}

fn volume(volume: &Volume) -> Component {
    let free = percent(volume.free, volume.size);
    let (state, summary, advice) = match volume.health {
        2 => (
            State::Bad,
            "Sus archivos necesitan reparación".into(),
            format!(
                "Haz una copia y ejecuta chkdsk {}: /f como administrador.",
                volume.letter
            ),
        ),
        1 => (
            State::Watch,
            "Windows recomienda revisarla".into(),
            format!("Ejecuta chkdsk {}: para ver qué encuentra.", volume.letter),
        ),
        _ if free < LOW_SPACE => (
            State::Watch,
            format!("{LOW_SPACE_SUMMARY} {free:.0}% libre"),
            "Con tan poco espacio fallan las actualizaciones y todo va más lento.".into(),
        ),
        0 => (
            State::Good,
            format!("Sin errores, {free:.0}% libre"),
            "El sistema de archivos está bien.".into(),
        ),
        _ => return unknown(&format!("Unidad {}:", volume.letter)),
    };
    Component {
        life: None,
        replace: "",
        name: format!("Unidad {}:", volume.letter),
        state,
        summary,
        facts: vec![
            ("Libre", format_bytes(volume.free as f64)),
            ("Total", format_bytes(volume.size as f64)),
        ],
        advice,
    }
}

fn graphics(gpu: &Gpu, events: Option<&[Event]>) -> Component {
    // 4101: el controlador dejó de responder y Windows lo reinició.
    let resets = events.map(|events| from(events, "Display").filter(|e| e.id == 4101).count());
    let (state, summary, advice) = if !matches!(gpu.code, 0 | 22) {
        (
            State::Bad,
            format!("No funciona bien (código {})", gpu.code),
            "Reinstala su controlador desde la web del fabricante.",
        )
    } else if resets.is_some_and(|count| count > 0) {
        (
            State::Watch,
            format!(
                "Dejó de responder {} en 30 días",
                times(resets.unwrap_or(0))
            ),
            "Actualiza el controlador. Si sigue, vigila su temperatura y quita el overclock.",
        )
    } else if gpu
        .sensors
        .temperature
        .is_some_and(|degrees| degrees >= HOT_GPU)
    {
        (
            State::Watch,
            VERY_HOT.into(),
            "Revisa los ventiladores y el polvo.",
        )
    } else {
        (
            State::Good,
            "Funciona sin errores".into(),
            if resets.is_some() {
                "Windows no ha tenido que reiniciar su controlador."
            } else {
                "Windows la da por buena, pero no se pudo leer si su controlador falló."
            },
        )
    };
    let mut facts = Vec::new();
    push(&mut facts, "Fabricante", &gpu.maker);
    if let Some(memory @ 1..) = gpu.memory {
        facts.push(("Memoria propia", format_bytes(memory as f64)));
    }
    facts.push(("Temperatura", degrees(gpu.sensors.temperature)));
    if let Some(rpm) = gpu.sensors.fan_rpm {
        facts.push(("Ventilador", format!("{rpm} rpm")));
    }
    if let (Some(width), Some(height), Some(hertz)) = (gpu.width, gpu.height, gpu.hertz) {
        facts.push(("Imagen", format!("{width}×{height} a {hertz} Hz")));
    }
    facts.push((
        "Reinicios",
        resets.map_or_else(|| "no disponible".into(), |count| count.to_string()),
    ));
    push(&mut facts, "Controlador", &gpu.driver);
    Component {
        life: Some(Life::NotMeasured),
        replace: "Cámbiala si no mueve lo que usas o si la imagen falla. Lo primero en gastarse son los ventiladores.",
        name: gpu.name.clone(),
        state,
        summary,
        facts,

        advice: advice.into(),
    }
}

pub(super) fn battery(battery: &Battery) -> Component {
    let mut facts = Vec::new();
    if let Some(charge) = battery.charge {
        facts.push(("Carga", format!("{charge:.0}%")));
    }
    let (Some(full), Some(design @ 1..)) = (battery.full, battery.design) else {
        return Component {
            facts,
            ..unknown("Batería")
        };
    };
    let left = percent(full, design).min(100.0);
    let (state, advice) = match left {
        80.0.. => (State::Good, "Conserva casi toda su capacidad."),
        50.0.. => (
            State::Watch,
            "Dura menos que cuando era nueva. Todavía es utilizable.",
        ),
        _ => (
            State::Bad,
            "Ha perdido más de la mitad de su capacidad: conviene cambiarla.",
        ),
    };
    facts.push(("Capacidad", format!("{full} de {design} mWh")));
    Component {
        life: Some(Life::Left(left)),
        replace: "Cámbiala por debajo del 50%, o cuando no te dure lo que necesitas.",
        name: "Batería".into(),
        state,
        summary: format!("Conserva el {left:.0}% de su capacidad"),
        facts,
        advice: advice.into(),
    }
}

fn devices(all: &[Device]) -> Component {
    // 22: lo desactivó el usuario. 45: no está conectado. Ninguno es un fallo.
    let mut failing: BTreeMap<&str, u32> = BTreeMap::new();
    for device in all.iter().filter(|device| !matches!(device.code, 22 | 45)) {
        let name = if device.name.is_empty() {
            "Dispositivo desconocido"
        } else {
            &device.name
        };
        failing.insert(name, device.code);
    }
    let good = failing.is_empty();
    Component {
        life: None,
        replace: "",
        name: "Dispositivos".into(),
        state: if good { State::Good } else { State::Watch },
        summary: match failing.len() {
            0 => "Todos funcionan".into(),
            1 => "1 dispositivo con problemas".into(),
            count => format!("{count} dispositivos con problemas"),
        },
        facts: failing
            .iter()
            .map(|(name, code)| ("Falla", format!("{name} (código {code})")))
            .collect(),
        advice: if good {
            "Windows no señala problemas en ninguno de los conectados."
        } else {
            "Suele arreglarse instalando su controlador desde el Administrador de dispositivos."
        }
        .into(),
    }
}
