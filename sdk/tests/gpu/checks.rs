//! The caret, sliding page, recording and tile checks on OpenGL: B01 to B06,
//! and partial frames against full ones over a resize, a new scale and a lost
//! context. The program that includes this file opens the windows: the demo's
//! example `caret_gpu` in a checkout, `packaging/consumers/window` with the
//! compiled SDK.
//!
//! It prints the counters of a blink and of a slide; a failed check panics. A
//! pass on a software driver (Mesa llvmpipe under Xvfb) says nothing about
//! real hardware.

use crate::fixture::{self, Meters, Scene, Stage, DESK, FRACTIONAL, TEXT};
use crate::{recording, slide, tiles};
use stavro_graphics_sdk::fonts::bundled;
use stavro_graphics_sdk::{Damage, FontBook, GlSurface, Offscreen, Painter, Rect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A window with a surface, at least twice [fixture::VIEW] in pixels.
pub trait Target {
    /// Make its context current, with the surface at this size and scale.
    fn current(&mut self, width: u32, height: u32, scale: f64) -> &mut GlSurface;
    /// Send the frame to the screen.
    fn present(&mut self);
}

const SCALES: [f64; 3] = [1., 1.25, 2.];
/// How far a tile's blurred shadow may be from one drawn directly.
const SLACK: u8 = 4;

/// What every stage draws at: the scale, and pixels added to the view.
type Size = Rc<Cell<(f64, u32)>>;
type Shared<T> = Rc<RefCell<Option<T>>>;

/// One window, shared by the stages of a check that follow each other.
struct Gpu<T> {
    window: Shared<T>,
    fonts: FontBook,
    size: Size,
    /// Repaint everything, whatever the damage.
    whole: bool,
    screen: Vec<u8>,
    meters: Meters,
}

impl<T: Target> Gpu<T> {
    fn with<R>(&self, f: impl FnOnce(&mut GlSurface) -> R) -> R {
        let mut window = self.window.borrow_mut();
        let window = window.as_mut().expect("a window");
        let (scale, more) = self.size.get();
        let (w, h) = fixture::pixels(scale);
        f(window.current(w + more, h + more, scale))
    }
}

impl<T: Target> Stage for Gpu<T> {
    fn scale(&self) -> f64 {
        self.size.get().0
    }
    fn offscreen(&mut self, use_it: &mut dyn FnMut(&mut dyn Offscreen)) {
        self.with(|surface| {
            surface.set_offscreen_meter(Some(self.meters.document.clone()));
            use_it(&mut surface.offscreen(&self.fonts));
        });
    }
    fn frame(&mut self, damage: Damage, draw: &mut dyn FnMut(&mut dyn Painter)) {
        let damage = if self.whole { Damage::All } else { damage };
        let pixels = self.with(|surface| {
            surface.set_meter(Some(self.meters.frame.clone()));
            surface
                .paint(DESK, &self.fonts, damage, |p| draw(p))
                .expect("the frame draws");
            assert!(surface.finish(), "the GPU finishes the frame");
            surface.pixels().expect("the frame can be read")
        });
        if let Some(window) = &mut *self.window.borrow_mut() {
            window.present();
        }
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
    fn current(&self) {
        self.with(|_| ());
    }
}

/// Partial frames of a scene that changes in every way are those of a
/// full redraw, also after a resize, at a new scale and on a new context.
fn varied<T: Target>(gpu: &dyn Fn(bool) -> Gpu<T>, size: &Size, renew: &dyn Fn()) {
    let mut scene = Scene::new(gpu(false), FRACTIONAL, true);
    let same = |scene: &Scene<Gpu<T>>, what: &str| {
        scene.matches(gpu(true), true, TEXT, what);
    };
    scene.show(Damage::All);
    // The kept frame starts with the first partial one.
    scene.show_caret(true);
    same(&scene, "first partial frame");
    for round in 0..4 {
        let what = ["start", "resized", "scale 1.5", "new context"][round];
        match round {
            1 => size.set((1., 37)),
            2 => {
                size.set((1.5, 0));
                scene.forget();
            }
            3 => {
                // The images go before their context.
                scene.forget();
                renew();
            }
            _ => {}
        }
        if round > 0 {
            // The first frame is whole, whatever damage it is given.
            scene.show(Damage::NONE);
            same(&scene, what);
        }
        scene.reset();
        let step = |scene: &mut Scene<Gpu<T>>, damage: Damage, name: &str| {
            scene.show(damage);
            same(scene, &format!("{what}: {name}"));
        };
        for to in [3, 60, 20 + round] {
            let old = scene.caret_damage();
            scene.caret = to;
            let damage = old.union(scene.caret_damage());
            step(&mut scene, damage, "caret");
        }
        let mark = Rect(40.5, 90.2, 30., 20.);
        scene.marks.push(mark);
        let damage = scene.mark_damage(mark);
        step(&mut scene, damage, "mark");
        step(&mut scene, Damage::NONE, "nothing");
        scene.marks.clear();
        step(&mut scene, damage, "mark gone");
        let old = scene.page_damage();
        scene.place.at.offset.0 += 7.3;
        let damage = old.union(scene.page_damage());
        step(&mut scene, damage, "page moved");
        let r = scene.report();
        assert_eq!(r.document, Default::default());
        assert_eq!(r.frame.replays, 6, "{what}: nothing drawn for nothing");
        assert_eq!(r.frame.presented_pixels % 7, 0);
        assert!(r.frame.repainted_pixels < r.frame.presented_pixels / 2);
    }
    // Damage that forgets where the caret was must be caught.
    scene.caret = 70;
    scene.show(scene.caret_damage());
    let (wrong, _) = scene.unlike(gpu(true), true, TEXT);
    assert!(wrong > 0, "the control passes");
    println!("varied frames match; the control has {wrong} wrong pixels");
}

/// Every check, on two windows: one for the frames in part, one for those to
/// compare with. `renew` loses their contexts and gives back windows with new ones.
pub fn all<T: Target>(windows: [T; 2], renew: impl Fn([T; 2]) -> [T; 2]) {
    let windows = windows.map(|w| Rc::new(RefCell::new(Some(w))));
    let fonts = bundled::book().expect("the bundled fonts load");
    let size: Size = Rc::new(Cell::new((1., 0)));
    let gpu = |window: &Shared<T>, whole: bool| Gpu {
        window: window.clone(),
        fonts: fonts.clone(),
        size: size.clone(),
        whole,
        screen: Vec::new(),
        meters: Meters::default(),
    };
    // A stage made while another still draws is one to compare with.
    let stage = || match Rc::strong_count(&windows[0]) {
        1 => gpu(&windows[0], false),
        _ => gpu(&windows[1], true),
    };
    for scale in SCALES {
        size.set((scale, 0));
        let [warm, control] = fixture::b01(stage);
        let [before, _] = fixture::b01(|| gpu(&windows[1], true));
        println!("scale {scale}: B01 {:?}", warm.frame);
        println!("  before, whole frames {:?}", before.frame);
        println!("  document {:?}", warm.document);
        println!("  control {:?}", control.frame);
        let (a, b) = (warm.frame, before.frame);
        assert!(a.repainted_pixels * 100 < b.repainted_pixels);
        assert!(a.composited_pixels * 100 < b.composited_pixels);
        assert_eq!(a.replays, b.replays);
        // Whole frames, the hosts' default, keep no copy; [fixture::b01]
        // holds them to no document work too.
        assert_eq!(b.copied_pixels, 0);
        assert!(a.copied_pixels > 0);
        fixture::b02(stage);
        // An image is filtered on the GPU, so it is compared with images.
        fixture::b03(stage, false);
        fixture::b04(stage);
        fixture::b06(stage());
        println!("scale {scale}: B01, B02, B03, B04 and B06 pass");
        let [whole, part, control] = slide::slides(stage);
        println!("scale {scale}: slide, whole {:?}", whole.frame);
        println!("  in part {:?}", part.frame);
        println!("  document {:?}", part.document);
        println!("  control {:?}", control.frame);
        slide::settles(stage);
        slide::paths(stage);
    }
    let renew = || {
        let old = windows.each_ref();
        let new = renew(old.map(|w| w.borrow_mut().take().expect("a window")));
        for (w, new) in windows.iter().zip(new) {
            *w.borrow_mut() = Some(new);
        }
    };
    for scale in SCALES {
        size.set((scale, 0));
        recording::replays(|| gpu(&windows[0], false));
        recording::rebuilds(gpu(&windows[0], false));
        let pair = || (gpu(&windows[0], false), gpu(&windows[1], true));
        for rings in [false, true] {
            let (mut stage, mut compare) = pair();
            let [cold, evicted, lost] = tiles::b05(&mut stage, &mut compare, (rings, SLACK), renew);
            println!("scale {scale}: B05 cold {cold:?}\n  evicted {evicted:?}\n  lost {lost:?}");
        }
        let (mut stage, mut compare) = pair();
        tiles::too_small(&mut stage, &mut compare, SLACK);
        println!("scale {scale}: recording and B05 pass");
    }
    size.set((1., 0));
    varied(
        &|whole| gpu(&windows[usize::from(whole)], whole),
        &size,
        &renew,
    );
}
