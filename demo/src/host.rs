//! The small amount of host logic every desktop window shares: it feeds
//! portable events to the chart, remembers whether the view asked for another
//! frame, and keeps the counters M0 asks for (frames requested, frames drawn,
//! draw times). A native host owns the window and the OS; this owns nothing
//! but the view and the numbers, so tests drive it with no display.

use crate::chart::{ChartConfig, ChartError, FixtureChart};
use stavro_graphics::{dispatch, Event, Reply, TextMeasure};
use std::time::Duration;

/// Counters a host keeps from its first frame.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Stats {
    /// Input events dispatched to the view.
    pub inputs: u64,
    /// Frame callbacks the view asked for and the host delivered. Redraws
    /// the OS asks for (expose, resize) are not counted here.
    pub frames_requested: u64,
    /// Complete draw passes presented.
    pub frames_drawn: u64,
    /// Wall time of each draw pass, in microseconds, in order.
    pub draw_micros: Vec<u64>,
}

impl Stats {
    /// `(min, median, max)` draw time in milliseconds, or `None` before the first draw.
    pub fn draw_ms(&self) -> Option<(f64, f64, f64)> {
        let mut v = self.draw_micros.clone();
        v.sort_unstable();
        let ms = |i: usize| v[i] as f64 / 1000.;
        (!v.is_empty()).then(|| (ms(0), ms(v.len() / 2), ms(v.len() - 1)))
    }
}

/// One window's view plus its scheduling state.
pub struct Session {
    chart: FixtureChart,
    wants_frame: bool,
    redraw: bool,
    pub stats: Stats,
}

impl Session {
    pub fn new(config: &ChartConfig<'_>, measure: &dyn TextMeasure) -> Result<Self, ChartError> {
        Ok(Self {
            chart: FixtureChart::new(config, measure)?,
            wants_frame: false,
            redraw: true,
            stats: Stats::default(),
        })
    }

    pub fn chart(&self) -> &FixtureChart {
        &self.chart
    }

    /// The chart itself, for hosts' legacy paths; the caller schedules what
    /// its change needs with [Session::absorb].
    pub fn chart_mut(&mut self) -> &mut FixtureChart {
        &mut self.chart
    }

    /// The part of the view the host shows (view units): text outside it is
    /// culled and keyboard zooms anchor at its centre.
    pub fn set_view(&mut self, view: stavro_graphics::Rect) {
        self.chart.set_view(view);
    }

    /// Dispatch one input sample. Its `now` is the host's monotonic time.
    pub fn input(&mut self, event: Event<'_>, now: Duration) -> Reply {
        self.stats.inputs += 1;
        let reply = dispatch(&mut self.chart, event, now);
        self.absorb(reply);
        reply
    }

    /// Lay the page out again for a new width. Zoom and selection survive.
    pub fn resize(
        &mut self,
        config: &ChartConfig<'_>,
        measure: &dyn TextMeasure,
    ) -> Result<(), ChartError> {
        self.chart.rewrap(config, measure)?;
        self.redraw = true;
        Ok(())
    }

    /// True while the view has asked for another frame. The host schedules
    /// one OS frame callback only while this holds, and none otherwise.
    pub fn wants_frame(&self) -> bool {
        self.wants_frame
    }

    /// Deliver a frame callback. A host calls this only when
    /// [Session::wants_frame]; calling it otherwise does nothing and is not
    /// counted, so the counter reports what the app itself requested.
    pub fn frame(&mut self, now: Duration) -> Reply {
        if !self.wants_frame {
            return Reply::default();
        }
        self.stats.frames_requested += 1;
        let reply = dispatch(&mut self.chart, Event::Frame, now);
        self.wants_frame = reply.next_frame;
        self.redraw |= reply.redraw;
        reply
    }

    /// Make the M8 text card editable: re-layout after each edit uses
    /// `measure` (the host's font book). Without it the card is read-only.
    pub fn set_text_measure(&mut self, measure: std::rc::Rc<dyn TextMeasure>) {
        self.chart.set_text_measure(measure);
    }

    /// Ask for a repaint for a reason the view does not know about (expose,
    /// resize, new display density).
    pub fn invalidate(&mut self) {
        self.redraw = true;
    }

    /// True once if a repaint is due; clears the flag.
    pub fn take_redraw(&mut self) -> bool {
        std::mem::take(&mut self.redraw)
    }

    /// Bring the view's offscreen caches up to date before a draw pass at
    /// `device_scale` pixels per logical unit (M5).
    pub fn refresh_caches(
        &mut self,
        offscreen: &mut dyn stavro_graphics::Offscreen,
        device_scale: f64,
    ) -> Result<crate::board::Refreshed, stavro_graphics::OffscreenError> {
        self.chart.refresh_caches(offscreen, device_scale)
    }

    /// Record one finished draw pass.
    pub fn drew(&mut self, took: Duration) {
        self.stats.frames_drawn += 1;
        self.stats.draw_micros.push(took.as_micros() as u64);
    }

    /// Schedule what `reply` asks for (a repaint, another frame).
    pub fn absorb(&mut self, reply: Reply) {
        self.redraw |= reply.redraw;
        self.wants_frame |= reply.next_frame;
    }
}

impl Session {
    /// Run one input through `f` with the chart (a routed pointer sample, a
    /// replay line, a control), counted and scheduled like [Session::input].
    pub fn apply(&mut self, f: impl FnOnce(&mut FixtureChart) -> Reply) -> Reply {
        self.stats.inputs += 1;
        let reply = f(&mut self.chart);
        self.absorb(reply);
        reply
    }
}
