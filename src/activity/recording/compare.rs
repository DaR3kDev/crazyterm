//! Qué cambió entre dos momentos de la grabación.

use std::collections::HashMap;

use chrono::{DateTime, Local, TimeDelta};

use crate::{
    activity::recording::timeline::Timeline,
    system::model::{AppUsage, usage_by_app},
};

/// La CPU salta mucho: se usa la media de los segundos anteriores.
const AVERAGE: TimeDelta = TimeDelta::seconds(10);
const MIN_CPU: f32 = 1.0;
const MIN_MEMORY: u64 = 20 << 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Moment {
    pub at: DateTime<Local>,
    pub cpu: f32,
    pub memory: u64,
}

#[derive(Debug, Clone)]
pub struct Change {
    pub name: String,
    /// `None` si no estaba abierto.
    pub before: Option<AppUsage>,
    pub after: Option<AppUsage>,
}

impl Change {
    pub fn cpu(&self) -> f32 {
        let cpu = |usage: &Option<AppUsage>| usage.as_ref().map_or(0.0, |usage| usage.cpu);
        cpu(&self.after) - cpu(&self.before)
    }

    pub fn memory(&self) -> i64 {
        let memory = |usage: &Option<AppUsage>| usage.as_ref().map_or(0, |usage| usage.memory);
        memory(&self.after).cast_signed() - memory(&self.before).cast_signed()
    }
}

#[derive(Debug, Clone)]
pub struct Comparison {
    pub before: Moment,
    pub after: Moment,
    /// Lo que más cambió, primero.
    pub changes: Vec<Change>,
    /// Apps que siguen más o menos igual.
    pub same: usize,
}

fn around(timeline: &Timeline, id: u64) -> Option<(Moment, HashMap<String, AppUsage>)> {
    let last = timeline.frame(id)?;
    let frames = timeline.frames().iter().rev();
    let frames: Vec<_> = frames
        .skip_while(|frame| frame.id > last.id)
        .take_while(|frame| last.at - frame.at < AVERAGE)
        .collect();
    let mut apps: HashMap<_, _> = usage_by_app(&last.snapshot().processes)
        .into_iter()
        .map(|app| (app.name.clone(), AppUsage { cpu: 0.0, ..app }))
        .collect();
    let count = frames.len() as f32;
    for frame in &frames {
        for used in usage_by_app(&frame.snapshot().processes) {
            if let Some(app) = apps.get_mut(&used.name) {
                app.cpu += used.cpu / count;
            }
        }
    }
    let moment = Moment {
        at: last.at,
        cpu: frames.iter().map(|frame| frame.system.cpu).sum::<f32>() / count,
        memory: last.system.memory_used,
    };
    Some((moment, apps))
}

pub fn compare(timeline: &Timeline, before: u64, after: u64) -> Option<Comparison> {
    let (before, mut old) = around(timeline, before)?;
    let (moment, new) = around(timeline, after)?;
    let mut changes: Vec<_> = new
        .into_iter()
        .map(|(name, usage)| Change {
            before: old.remove(&name),
            after: Some(usage),
            name,
        })
        .collect();
    changes.extend(old.into_iter().map(|(name, usage)| Change {
        name,
        before: Some(usage),
        after: None,
    }));
    let all = changes.len();
    changes.retain(|change| {
        change.before.is_none()
            || change.after.is_none()
            || change.cpu().abs() >= MIN_CPU
            || change.memory().unsigned_abs() >= MIN_MEMORY
    });
    // Un punto de CPU pesa como 100 MB.
    let weight = |change: &Change| {
        f64::from(change.cpu().abs()) + change.memory().unsigned_abs() as f64 / 1e8
    };
    changes.sort_by(|a, b| {
        weight(b)
            .total_cmp(&weight(a))
            .then_with(|| a.name.cmp(&b.name))
    });
    Some(Comparison {
        before,
        after: moment,
        same: all - changes.len(),
        changes,
    })
}
