//! The browser side of the web host (wasm32-unknown-emscripten only).
//!
//! The page (`static/app.js`) queues input as text lines and exposes a few
//! functions on `window.stavro`. A requestAnimationFrame loop drains the
//! queue in order, runs the fade while it is animating, draws the chart on
//! a CPU Skia `RasterSurface` at the device pixel ratio and hands the RGBA
//! pixels to the page. When nothing is pending the loop pauses; the page
//! resumes it on the next input. All of it is safe Rust through the
//! `emscripten-functions` wrappers.

use emscripten_functions::emscripten::{
    get_now, pause_main_loop, run_script, run_script_string, set_main_loop,
};
use stavro_graphics::View;
use stavro_graphics_skia::RasterSurface;
use stavro_graphics_web::host::Host;

/// Canvas colour outside the page (the native apps use the same).
const BACKGROUND: [u8; 4] = [226, 224, 220, 255];

fn fail(message: &str) {
    let quoted = serde_json::to_string(message).unwrap_or_else(|_| "\"?\"".into());
    run_script(format!("stavro.fail({quoted})"));
}

struct Loop {
    host: Host,
    surface: Option<RasterSurface>,
    dirty: bool,
    /// Last ink state sent to the page's toolbar.
    ink_state: String,
}

impl Loop {
    fn tick(&mut self) {
        let lines = run_script_string("stavro.take()").unwrap_or_default();
        for line in lines.lines().filter(|l| !l.is_empty()) {
            if line == "ink-summary" {
                // Test hook: the committed ink, as every target compares it.
                let v = stavro_graphics_demo::replay::ink_summary(&self.host.chart);
                run_script(format!("stavro.summary({v})"));
                continue;
            }
            match self.host.input(line) {
                Ok(reply) => self.dirty |= reply.redraw,
                Err(e) => fail(&e),
            }
        }
        let state = self.host.ink_state();
        if state != self.ink_state {
            run_script(format!("stavro.ink({state})"));
            self.ink_state = state;
        }
        if self.host.chart.animating() {
            self.dirty |= self.host.frame(get_now()).redraw;
        }
        if self.dirty {
            self.dirty = false;
            if let Err(e) = self.draw() {
                fail(&e);
            }
        }
        if !self.host.chart.animating() {
            // Idle until the page queues more input (stavro.push resumes).
            pause_main_loop();
            run_script("stavro.paused(() => MainLoop.resume())");
        }
    }

    fn draw(&mut self) -> Result<(), String> {
        let (w, h) = self.host.pixel_size();
        if !matches!(&self.surface, Some(s) if s.width() == w && s.height() == h) {
            self.surface = None;
            self.surface = Some(
                RasterSurface::new(w, h, self.host.dpr)
                    .ok_or_else(|| format!("cannot allocate a {w} x {h} surface"))?,
            );
        }
        let surface = self.surface.as_mut().expect("surface was just created");
        surface.clear(BACKGROUND);
        self.host
            .chart
            .render(&mut surface.painter(&self.host.book));
        let errors = surface.take_errors();
        if !errors.is_empty() {
            let text: Vec<String> = errors.iter().map(|e| e.to_string()).collect();
            return Err(text.join("; "));
        }
        let pixels = surface.pixels();
        // The page copies the bytes out of wasm memory before this returns.
        let address = pixels.data.as_ptr() as usize;
        run_script(format!(
            "stavro.blit(HEAPU8, {address}, {}, {}, {})",
            pixels.width,
            pixels.height,
            self.host.chart.page_size().0
        ));
        Ok(())
    }
}

pub fn run() {
    let size = run_script_string("stavro.size()").unwrap_or_default();
    let v: Vec<f64> = size
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    let host = match v.as_slice() {
        [w, h, dpr] => Host::new(*w, *h, *dpr),
        _ => Err(format!("bad canvas size {size:?}")),
    };
    let host = match host {
        Ok(host) => host,
        Err(e) => return fail(&e),
    };
    let page = host.chart.page_size();
    run_script(format!("stavro.ready({}, {})", page.0, page.1));
    let mut state = Loop {
        host,
        surface: None,
        dirty: true,
        ink_state: String::new(),
    };
    set_main_loop(move || state.tick(), 0, true);
}
