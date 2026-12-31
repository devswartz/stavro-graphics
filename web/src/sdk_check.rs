//! The SDK's fixtures on WebGL 2: B01 to B04 and B06, recordings, and B05,
//! tiles that are evicted and then lost with the context (`sdk/tests/caret`,
//! `recording` and `tiles`; the demo's example `caret_gpu` runs them on
//! OpenGL). A browser takes a context away and gives it back between frames,
//! so B05 is cut there: [SdkCheck::start] and [SdkCheck::finish].

#[path = "../../sdk/tests/caret/fixture.rs"]
#[allow(dead_code)] // the CPU's stage
pub mod fixture;
#[path = "../../sdk/tests/recording/checks.rs"]
mod recording;
#[path = "../../sdk/tests/tiles/checks.rs"]
#[allow(dead_code)] // B05 in one piece
mod tiles;

use emscripten_functions::emscripten::run_script;
use fixture::{Meters, Stage, DESK};
use serde_json::{json, Value};
use stavro_graphics_chart::perf_check::work_json;
use stavro_graphics_sdk::fonts::bundled;
use stavro_graphics_sdk::{Damage, FontBook, GlSurface, Offscreen, Painter};
use std::cell::RefCell;
use tiles::{Cost, Started};

const SCALES: [f64; 3] = [1., 1.25, 2.];
/// How far a tile's blurred shadow may be from one drawn directly, as in
/// `caret_gpu`.
const SLACK: u8 = 4;

/// The canvas, shared by the stages that take turns on it.
struct Gl<'a, 's> {
    surface: &'a RefCell<&'s mut GlSurface>,
    fonts: &'a FontBook,
    scale: f64,
    /// Repaint everything, whatever the damage: the page's default.
    whole: bool,
    screen: Vec<u8>,
    meters: Meters,
}

impl Gl<'_, '_> {
    fn with<R>(&self, f: impl FnOnce(&mut GlSurface) -> R) -> R {
        let mut surface = self.surface.borrow_mut();
        let (w, h) = fixture::pixels(self.scale);
        if (w, h) != (surface.width(), surface.height()) {
            run_script(format!("stavro.sizeCanvas({w}, {h})"));
        }
        surface.resize(w, h, self.scale).expect("a size");
        f(&mut surface)
    }
}

impl Stage for Gl<'_, '_> {
    fn scale(&self) -> f64 {
        self.scale
    }
    fn offscreen(&mut self, use_it: &mut dyn FnMut(&mut dyn Offscreen)) {
        self.with(|s| {
            s.set_offscreen_meter(Some(self.meters.document.clone()));
            use_it(&mut s.offscreen(self.fonts));
        });
    }
    fn frame(&mut self, damage: Damage, draw: &mut dyn FnMut(&mut dyn Painter)) {
        let damage = if self.whole { Damage::All } else { damage };
        let pixels = self.with(|s| {
            s.set_meter(Some(self.meters.frame.clone()));
            s.paint(DESK, self.fonts, damage, |p| draw(p))
                .expect("the frame draws");
            assert!(s.flush(), "the frame is submitted");
            s.pixels().expect("the frame can be read")
        });
        let presented = u64::from(pixels.width) * u64::from(pixels.height);
        self.meters
            .frame
            .record(|w| w.presented_pixels += presented);
        self.screen = pixels.data;
    }
    fn screen(&self) -> &[u8] {
        &self.screen
    }
    fn meters(&self) -> &Meters {
        &self.meters
    }
}

fn cost(c: &Cost) -> Value {
    json!({ "painted": c.painted, "evictions": c.evictions, "direct": c.direct,
            "page_replays": c.page_replays })
}

/// The tiled documents whose tiles were dropped, by scale.
pub struct SdkCheck(Vec<(f64, Started)>);

impl SdkCheck {
    /// Everything up to the loss. The images are gone when it returns.
    pub fn start(surface: &mut GlSurface) -> (SdkCheck, Value) {
        let fonts = bundled::book().expect("the bundled fonts load");
        let surface = RefCell::new(surface);
        let mut waiting = Vec::new();
        let mut rows = Vec::new();
        for scale in SCALES {
            let stage = |whole| Gl {
                surface: &surface,
                fonts: &fonts,
                scale,
                whole,
                screen: Vec::new(),
                meters: Meters::default(),
            };
            let [whole, _] = fixture::b01(|| stage(true));
            let [part, control] = fixture::b01(|| stage(false));
            assert_eq!(whole.frame.copied_pixels, 0, "a whole frame keeps none");
            assert!(part.frame.copied_pixels > 0);
            assert!(part.frame.repainted_pixels * 100 < whole.frame.repainted_pixels);
            fixture::b02(|| stage(false));
            // An image is filtered on the GPU, so it is compared with images.
            fixture::b03(|| stage(false), false);
            fixture::b04(|| stage(false));
            fixture::b06(stage(false));
            recording::replays(|| stage(false));
            recording::rebuilds(stage(false));
            tiles::too_small(&mut stage(false), &mut stage(true), SLACK);
            for rings in [false, true] {
                let started = Started::new(&mut stage(false), &mut stage(true), (rings, SLACK));
                waiting.push((scale, started));
            }
            rows.push(json!({
                "scale": scale,
                "whole": work_json(&whole.frame),
                "whole_document": work_json(&whole.document),
                "partial": work_json(&part.frame),
                "partial_document": work_json(&part.document),
                "control": work_json(&control.frame),
            }));
        }
        let surface = surface.into_inner();
        surface.set_meter(None);
        surface.set_offscreen_meter(None);
        (SdkCheck(waiting), json!({ "pass": true, "blinks": rows }))
    }

    /// The rest, on the context that came after the loss.
    pub fn finish(self, surface: &mut GlSurface) -> Value {
        let fonts = bundled::book().expect("the bundled fonts load");
        let surface = RefCell::new(surface);
        let mut rows = Vec::new();
        for (scale, started) in self.0 {
            let [mut stage, mut compare] = [false, true].map(|whole| Gl {
                surface: &surface,
                fonts: &fonts,
                scale,
                whole,
                screen: Vec::new(),
                meters: Meters::default(),
            });
            let [cold, evicted, lost] = started.finish(&mut stage, &mut compare);
            rows.push(json!({ "scale": scale, "cold": cost(&cold),
                              "evicted": cost(&evicted), "lost": cost(&lost) }));
        }
        let surface = surface.into_inner();
        surface.set_meter(None);
        surface.set_offscreen_meter(None);
        json!({ "pass": true, "tiles": rows })
    }
}
