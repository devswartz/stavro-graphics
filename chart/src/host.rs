//! The demo chart in the library's [Session](stavro_graphics_host::Session),
//! for the hosts that own their window and paint by themselves (the desktop
//! demo). Embedded controls use [ChartArea](crate::area::ChartArea) instead.

use crate::chart::{ChartConfig, ChartError, FixtureChart};
use stavro_graphics::TextMeasure;
use std::ops::{Deref, DerefMut};

pub use stavro_graphics_host::Stats;

/// The chart plus its scheduling state. Derefs to the shared session for
/// input, frames, repaints and counters.
pub struct Session(stavro_graphics_host::Session<FixtureChart>);

impl Session {
    pub fn new(config: &ChartConfig<'_>, measure: &dyn TextMeasure) -> Result<Self, ChartError> {
        FixtureChart::new(config, measure).map(|c| Self(stavro_graphics_host::Session::new(c)))
    }

    pub fn chart(&self) -> &FixtureChart {
        self.0.view()
    }

    /// The chart itself; the caller schedules what its change needs with
    /// `absorb` or `invalidate`.
    pub fn chart_mut(&mut self) -> &mut FixtureChart {
        self.0.view_mut()
    }

    /// The part of the view the host shows (view units): text outside it is
    /// culled and keyboard zooms anchor at its centre.
    pub fn set_view(&mut self, view: stavro_graphics::Rect) {
        self.chart_mut().set_view(view);
    }

    /// Lay the page out again for a new width. Zoom and selection survive.
    pub fn resize(
        &mut self,
        config: &ChartConfig<'_>,
        measure: &dyn TextMeasure,
    ) -> Result<(), ChartError> {
        self.chart_mut().rewrap(config, measure)?;
        self.invalidate();
        Ok(())
    }

    /// Make the M8 text card editable: re-layout after each edit uses
    /// `measure` (the host's font book). Without it the card is read-only.
    pub fn set_text_measure(&mut self, measure: std::rc::Rc<dyn TextMeasure>) {
        self.chart_mut().set_text_measure(measure);
    }

    /// Bring the view's offscreen caches up to date before a draw pass at
    /// `device_scale` pixels per logical unit (M5).
    pub fn refresh_caches(
        &mut self,
        offscreen: &mut dyn stavro_graphics::Offscreen,
        device_scale: f64,
    ) -> Result<crate::board::Refreshed, stavro_graphics::OffscreenError> {
        self.chart_mut().refresh_caches(offscreen, device_scale)
    }
}

impl Deref for Session {
    type Target = stavro_graphics_host::Session<FixtureChart>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Session {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
