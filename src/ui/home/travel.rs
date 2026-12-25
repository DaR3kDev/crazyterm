//! Volver a un momento de la grabación.

use chrono::TimeDelta;
use ratatui::prelude::*;

use super::{Home, Tone};
use crate::{
    settings::customize::Section,
    ui::sections::{performance::History, processes},
};

impl Home {
    /// Muestra un momento de la grabación, o el presente.
    pub(super) fn show(&mut self, moment: Option<u64>) {
        let frame = match moment {
            Some(id) => self.timeline.frame(id),
            None => self.timeline.latest(),
        };
        let Some(frame) = frame else {
            return;
        };
        self.moment = moment.map(|_| frame.id);
        self.snapshot = frame.snapshot();
        self.history = History::until(&self.timeline, frame.id);
        self.update_alive();
        self.processes.rebuild(&self.snapshot);
    }

    pub(super) fn update_alive(&mut self) {
        let latest = self.timeline.latest().filter(|_| self.moment.is_some());
        self.processes.alive = latest.map(|frame| {
            let processes = frame.snapshot().processes;
            processes.iter().map(processes::key).collect()
        });
    }

    pub(super) fn travel(&mut self, by: TimeDelta) {
        let back = by < TimeDelta::zero();
        let from = match (self.moment, self.timeline.latest()) {
            (Some(id), _) => id,
            (None, Some(latest)) if back => latest.id,
            _ => return,
        };
        let moment = self.timeline.step(from, by).map(|frame| frame.id);
        self.show(moment);
    }

    /// Vuelve al momento clave del suceso elegido y enseña los procesos de entonces.
    pub(super) fn revisit(&mut self) {
        let Some(peak) = self.story.current(&self.insights).map(|event| event.peak) else {
            return;
        };
        let recorded = self.timeline.frames().front();
        if recorded.is_none_or(|first| first.at > peak) {
            let text = "Ese momento ya no está en la grabación";
            self.status = Some((text.into(), Tone::Warning));
            return;
        }
        let moment = self.timeline.at(peak).map(|frame| frame.id);
        self.show(moment);
        self.section = Section::Processes;
    }

    /// Va al momento de la grabación dibujado en esa columna. La última es el presente.
    pub(super) fn jump(&mut self, area: Rect, x: u16) {
        let (Some(first), Some(last)) = (self.timeline.frames().front(), self.timeline.latest())
        else {
            return;
        };
        let columns = i32::from(area.width) - 1;
        let column = i32::from(x.saturating_sub(area.x));
        let at = first.at + (last.at - first.at) * column / columns.max(1);
        let moment = self.timeline.at(at).map(|frame| frame.id);
        self.show(moment.filter(|_| column < columns));
    }
}
