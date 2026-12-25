//! Sección Rendimiento: un dispositivo por tarjeta y el elegido en grande.

use std::collections::{HashMap, VecDeque};

use crossterm::event::KeyCode;
use ratatui::{prelude::*, widgets::*};

use crate::ui::widgets::field;
use crate::{
    activity::recording::timeline::Timeline,
    settings::theme::Look,
    system::{
        format::{format_bytes, format_duration, format_rate, percent},
        hardware::gpu::GpuInfo,
        model::{DiskInfo, HostInfo, NetworkInfo, Snapshot},
    },
    ui::widgets::{self, Click, ListState, gauge, graph, window},
};

const LENGTH: usize = 512;
const CARD_HEIGHT: u16 = 4;
/// Escala mínima de las gráficas de velocidad, para que el ruido no parezca un pico.
const MIN_RATE: f64 = 100.0 * 1024.0;

/// Valores recientes de cada medida, del más nuevo al más antiguo.
#[derive(Debug, Default)]
pub struct History {
    series: HashMap<String, VecDeque<f64>>,
    empty: VecDeque<f64>,
}

impl History {
    pub fn push(&mut self, snapshot: &Snapshot) {
        let memory = percent(snapshot.memory_used, snapshot.memory_total);
        let mut values = vec![
            ("cpu".to_owned(), f64::from(snapshot.cpu)),
            ("memory".to_owned(), f64::from(memory)),
        ];
        for gpu in &snapshot.gpus {
            let memory = percent(gpu.memory_used, gpu.memory_total);
            values.push((gpu_key(gpu), f64::from(gpu.usage)));
            values.push((gpu_memory_key(gpu), f64::from(memory)));
        }
        for disk in &snapshot.disks {
            values.push((disk_key(disk), disk.read_rate + disk.write_rate));
        }
        for network in &snapshot.networks {
            values.push((down_key(network), network.down_rate));
            values.push((up_key(network), network.up_rate));
        }
        // Se olvidan los dispositivos que se desconectaron.
        self.series
            .retain(|key, _| values.iter().any(|(other, _)| other == key));
        for (key, value) in values {
            let series = self.series.entry(key).or_default();
            series.push_front(value);
            series.truncate(LENGTH);
        }
    }

    /// Lo que había en la grabación hasta un momento dado.
    pub fn until(timeline: &Timeline, id: u64) -> Self {
        let mut history = Self::default();
        let past = timeline.frames().iter().rev().skip_while(|f| f.id > id);
        let mut recent: Vec<_> = past.take(LENGTH).collect();
        recent.reverse();
        for frame in recent {
            history.push(&frame.system);
        }
        history
    }

    pub fn get(&self, key: &str) -> &VecDeque<f64> {
        self.series.get(key).unwrap_or(&self.empty)
    }
}

fn disk_key(disk: &DiskInfo) -> String {
    format!("disk {}", disk.mount)
}

fn gpu_key(gpu: &GpuInfo) -> String {
    format!("gpu {}", gpu.id)
}

fn gpu_memory_key(gpu: &GpuInfo) -> String {
    format!("gpu memory {}", gpu.id)
}

fn down_key(network: &NetworkInfo) -> String {
    format!("down {}", network.name)
}

fn up_key(network: &NetworkInfo) -> String {
    format!("up {}", network.name)
}

fn peak(history: &VecDeque<f64>, width: u16) -> f64 {
    history
        .iter()
        .take(usize::from(width))
        .copied()
        .fold(MIN_RATE, f64::max)
}

#[derive(Clone, Copy)]
enum Device<'a> {
    Cpu,
    Memory,
    Gpu(&'a GpuInfo),
    Disk(&'a DiskInfo),
    Network(&'a NetworkInfo),
}

fn devices(snapshot: &Snapshot) -> Vec<Device<'_>> {
    [Device::Cpu, Device::Memory]
        .into_iter()
        .chain(snapshot.gpus.iter().map(Device::Gpu))
        .chain(snapshot.disks.iter().map(Device::Disk))
        .chain(snapshot.networks.iter().map(Device::Network))
        .collect()
}

#[derive(Default)]
pub struct PerformanceView {
    list: ListState,
}

impl PerformanceView {
    pub fn on_key(&mut self, code: KeyCode, snapshot: &Snapshot) {
        self.list.navigate(code, devices(snapshot).len());
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        look: &Look,
        snapshot: &Snapshot,
        history: &History,
        host: &HostInfo,
        fullscreen: bool,
    ) {
        let (gap_x, gap_y) = widgets::spacing(look);
        let devices = devices(snapshot);
        let mut main = area;
        if !fullscreen && area.width >= 70 {
            let [cards, rest] = Layout::horizontal([Constraint::Length(30), Constraint::Min(0)])
                .spacing(gap_x)
                .areas(area);
            main = rest;
            let step = CARD_HEIGHT + gap_y;
            let fit = usize::from((cards.height + gap_y) / step);
            for (row, index) in self.list.window(devices.len(), fit).enumerate() {
                let card = Rect {
                    y: cards.y + row as u16 * step,
                    height: CARD_HEIGHT,
                    ..cards
                };
                let selected = index == self.list.selected;
                let steps = index as isize - self.list.selected as isize;
                widgets::clickable(card, Click::Row(steps));
                draw_card(
                    frame,
                    card,
                    look,
                    snapshot,
                    history,
                    devices[index],
                    selected,
                );
            }
        }
        self.list.selected = self.list.selected.min(devices.len() - 1);
        match devices[self.list.selected] {
            Device::Cpu => draw_cpu(frame, main, look, snapshot, history, host),
            Device::Memory => draw_memory(frame, main, look, snapshot, history),
            Device::Gpu(gpu) => draw_gpu(frame, main, look, gpu, history),
            Device::Disk(disk) => draw_disk(frame, main, look, disk, history),
            Device::Network(network) => draw_network(frame, main, look, network, history),
        }
    }
}

fn draw_card(
    frame: &mut Frame,
    area: Rect,
    look: &Look,
    snapshot: &Snapshot,
    history: &History,
    device: Device,
    selected: bool,
) {
    let (name, value, key, scale) = match device {
        Device::Cpu => (
            "CPU".to_owned(),
            format!("{:.0}%", snapshot.cpu),
            "cpu".to_owned(),
            Some(100.0),
        ),
        Device::Memory => (
            "Memoria".to_owned(),
            format!(
                "{} · {:.0}%",
                format_bytes(snapshot.memory_used as f64),
                percent(snapshot.memory_used, snapshot.memory_total)
            ),
            "memory".to_owned(),
            Some(100.0),
        ),
        Device::Gpu(gpu) => {
            let degrees = gpu.sensors.temperature;
            let degrees = degrees.map_or_else(String::new, |value| format!(" · {value:.0} °C"));
            (
                gpu.name.clone(),
                format!("{:.0}%{degrees}", gpu.usage),
                gpu_key(gpu),
                Some(100.0),
            )
        }
        Device::Disk(disk) => (
            format!("Disco {}", disk.mount),
            format_rate(disk.read_rate + disk.write_rate),
            disk_key(disk),
            None,
        ),
        Device::Network(network) => (
            network.name.clone(),
            format!(
                "↓ {} ↑ {}",
                format_rate(network.down_rate),
                format_rate(network.up_rate)
            ),
            down_key(network),
            None,
        ),
    };
    let title = Line::from(format!(" {name} ").fg(if selected {
        look.theme.accent
    } else {
        look.theme.text
    }))
    .bold();
    let inner = window(frame, area, look, title, Line::default(), selected);
    let [text, chart] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(inner);
    frame.render_widget(Line::from(value.fg(look.theme.muted)), text);
    let series = history.get(&key);
    let max = scale.unwrap_or_else(|| peak(series, chart.width));
    graph(frame, chart, look, series, max);
}

/// Ventana grande con la gráfica arriba y los datos debajo. Devuelve el hueco de la gráfica.
fn big_window(
    frame: &mut Frame,
    area: Rect,
    look: &Look,
    title: String,
    scale: String,
    facts: Vec<Line>,
) -> Rect {
    let title = Line::from(format!(" {title} ")).bold();
    let footer = Line::from(scale.fg(look.theme.muted));
    let inner = window(frame, area, look, title, footer, true);
    let [chart, _, text] = Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(facts.len() as u16),
    ])
    .areas(inner);
    frame.render_widget(Paragraph::new(facts), text);
    chart
}

fn draw_cpu(
    frame: &mut Frame,
    area: Rect,
    look: &Look,
    snapshot: &Snapshot,
    history: &History,
    host: &HostInfo,
) {
    // Cada núcleo ocupa 22 columnas: "12 ━━━━━━━━━━━━ 100%".
    let per_row = usize::from(area.width.saturating_sub(4) / 22).max(1);
    let mut facts: Vec<Line> = snapshot
        .cores
        .chunks(per_row)
        .enumerate()
        .map(|(row, cores)| {
            cores
                .iter()
                .enumerate()
                .flat_map(|(column, &usage)| {
                    let mut spans =
                        vec![format!("{:>2} ", row * per_row + column).fg(look.theme.muted)];
                    spans.extend(gauge(12, usage, look));
                    spans.push(format!(" {usage:>3.0}%  ").into());
                    spans
                })
                .collect()
        })
        .collect();
    let physical = host
        .physical_cores
        .map_or_else(String::new, |cores| format!("{cores} físicos · "));
    facts.extend([
        Line::default(),
        field(look, "Uso", format!("{:.0}%", snapshot.cpu)),
        field(
            look,
            "Velocidad",
            format!("{:.2} GHz", host.frequency_mhz as f64 / 1000.0),
        ),
        field(
            look,
            "Núcleos",
            format!("{physical}{} lógicos", snapshot.cores.len()),
        ),
        field(look, "Procesos", snapshot.processes.len().to_string()),
        field(look, "Encendido", format_duration(snapshot.uptime)),
    ]);
    let title = if host.cpu.is_empty() {
        "CPU".into()
    } else {
        host.cpu.clone()
    };
    let chart = big_window(frame, area, look, title, " máx. 100% ".into(), facts);
    graph(frame, chart, look, history.get("cpu"), 100.0);
}

fn usage_line(look: &Look, width: u16, used: f32) -> Line<'static> {
    let mut line = gauge(width.saturating_sub(12).min(60), used, look);
    line.push_span(format!(" {used:.0}%").fg(look.load_color(used)));
    line
}

fn draw_memory(frame: &mut Frame, area: Rect, look: &Look, snapshot: &Snapshot, history: &History) {
    let bytes = |value: u64| format_bytes(value as f64);
    let (used, total) = (snapshot.memory_used, snapshot.memory_total);
    let facts = vec![
        usage_line(look, area.width, percent(used, total)),
        Line::default(),
        field(look, "En uso", bytes(used)),
        field(look, "Disponible", bytes(total.saturating_sub(used))),
        field(look, "Total", bytes(total)),
        field(
            look,
            "Paginación",
            format!(
                "{} de {}",
                bytes(snapshot.swap_used),
                bytes(snapshot.swap_total)
            ),
        ),
    ];
    let chart = big_window(
        frame,
        area,
        look,
        "Memoria".into(),
        " máx. 100% ".into(),
        facts,
    );
    graph(frame, chart, look, history.get("memory"), 100.0);
}

fn draw_gpu(frame: &mut Frame, area: Rect, look: &Look, gpu: &GpuInfo, history: &History) {
    let amount = |used: u64, total: u64| {
        format!(
            "{} de {}",
            format_bytes(used as f64),
            format_bytes(total as f64)
        )
    };
    let missing = || "no disponible".to_owned();
    let mut facts = vec![
        usage_line(look, area.width, gpu.usage),
        Line::default(),
        field(look, "Uso", format!("{:.0}%", gpu.usage)),
    ];
    let own_memory = gpu.memory_total > 0;
    if own_memory {
        let memory = amount(gpu.memory_used, gpu.memory_total);
        facts.push(field(look, "Memoria", memory));
    }
    let degrees = gpu.sensors.temperature;
    let fan = gpu.sensors.fan_rpm;
    facts.extend([
        field(
            look,
            "Compartida",
            amount(gpu.shared_used, gpu.shared_total),
        ),
        field(
            look,
            "Grados",
            degrees.map_or_else(missing, |value| format!("{value:.0} °C")),
        ),
        field(
            look,
            "Ventilador",
            fan.map_or_else(missing, |rpm| format!("{rpm} rpm")),
        ),
    ]);
    let scale = " máx. 100% ".into();
    let chart = big_window(frame, area, look, gpu.name.clone(), scale, facts);
    let mut charts = vec![("Uso", gpu_key(gpu))];
    if own_memory {
        charts.push(("Memoria", gpu_memory_key(gpu)));
    }
    let areas = Layout::vertical(charts.iter().map(|_| Constraint::Fill(1)))
        .spacing(1)
        .split(chart);
    for (area, (label, key)) in areas.iter().zip(charts) {
        let [text, chart] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(*area);
        frame.render_widget(Line::from(label.fg(look.theme.muted)), text);
        graph(frame, chart, look, history.get(&key), 100.0);
    }
}

fn draw_disk(frame: &mut Frame, area: Rect, look: &Look, disk: &DiskInfo, history: &History) {
    let used = disk.total.saturating_sub(disk.available);
    let facts = vec![
        usage_line(look, area.width, percent(used, disk.total)),
        Line::default(),
        field(look, "Lectura", format_rate(disk.read_rate)),
        field(look, "Escritura", format_rate(disk.write_rate)),
        field(
            look,
            "Espacio",
            format!(
                "{} libres de {}",
                format_bytes(disk.available as f64),
                format_bytes(disk.total as f64)
            ),
        ),
        field(look, "Formato", disk.file_system.clone()),
    ];
    let series = history.get(&disk_key(disk));
    let max = peak(series, area.width.saturating_sub(4));
    let title = format!("Disco {} {}", disk.mount, disk.name);
    let scale = format!(" máx. {} ", format_rate(max));
    let chart = big_window(frame, area, look, title.trim_end().into(), scale, facts);
    graph(frame, chart, look, series, max);
}

fn draw_network(
    frame: &mut Frame,
    area: Rect,
    look: &Look,
    network: &NetworkInfo,
    history: &History,
) {
    let total = |value: u64| format_bytes(value as f64);
    let facts = vec![
        field(
            look,
            "Bajada",
            format!(
                "{} · {} en total",
                format_rate(network.down_rate),
                total(network.total_down)
            ),
        ),
        field(
            look,
            "Subida",
            format!(
                "{} · {} en total",
                format_rate(network.up_rate),
                total(network.total_up)
            ),
        ),
        field(
            look,
            "Enlace",
            network
                .link_speed
                .map_or("-".into(), |bits| format!("{} Mbps", bits / 1_000_000)),
        ),
    ];
    let (down, up) = (
        history.get(&down_key(network)),
        history.get(&up_key(network)),
    );
    let width = area.width.saturating_sub(4);
    // La misma escala en las dos gráficas, para poder compararlas.
    let max = peak(down, width).max(peak(up, width));
    let scale = format!(" máx. {} ", format_rate(max));
    let chart = big_window(frame, area, look, network.name.clone(), scale, facts);
    let [down_area, up_area] = Layout::vertical([Constraint::Fill(1), Constraint::Fill(1)])
        .spacing(1)
        .areas(chart);
    for (area, label, series) in [(down_area, "↓ Bajada", down), (up_area, "↑ Subida", up)] {
        let [text, chart] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
        frame.render_widget(Line::from(label.fg(look.theme.muted)), text);
        graph(frame, chart, look, series, max);
    }
}
