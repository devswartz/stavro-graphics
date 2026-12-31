//! The SDK's caret fixture (`sdk/tests/caret`) on OpenGL: B01 to B04 and B06,
//! its sliding page (`sdk/tests/slide`), its recording and its tiles with a lost
//! context (B05, `sdk/tests/recording` and `sdk/tests/tiles`), and partial frames
//! against full ones over a resize, a new scale and a lost context.
//!
//! `cargo run -p stavro-graphics-demo --example caret_gpu`
//!
//! It prints the counters of a blink and of a slide; a failed check panics. A pass on a
//! software driver (Mesa llvmpipe under Xvfb) says nothing about real hardware.
#![forbid(unsafe_code)]

#[cfg(any(windows, target_os = "linux"))]
#[path = "../../sdk/tests/caret/fixture.rs"]
#[allow(dead_code)] // the CPU's stage
mod fixture;

#[cfg(any(windows, target_os = "linux"))]
#[path = "../../sdk/tests/slide/checks.rs"]
mod slide;

#[cfg(any(windows, target_os = "linux"))]
#[path = "../../sdk/tests/recording/checks.rs"]
mod recording;

#[cfg(any(windows, target_os = "linux"))]
#[path = "../../sdk/tests/tiles/checks.rs"]
mod tiles;

#[cfg(any(windows, target_os = "linux"))]
mod gpu {
    use super::fixture::{self, Meters, Scene, Stage, DESK, FRACTIONAL, TEXT, VIEW};
    use super::{recording, slide, tiles};
    use stavro_graphics_sdk::fonts::bundled;
    use stavro_graphics_sdk::{Damage, FontBook, Offscreen, Painter, Rect};
    use stavro_graphics_skia::{GlShare, GlWindow};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use winit::application::ApplicationHandler;
    use winit::dpi::PhysicalSize;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::window::{Window, WindowId};

    const SCALES: [f64; 3] = [1., 1.25, 2.];
    /// How far a tile's blurred shadow may be from one drawn directly.
    const SLACK: u8 = 4;

    /// What every stage draws at: the scale, and pixels added to the view.
    type Size = Rc<Cell<(f64, u32)>>;
    type Shared = Rc<RefCell<Option<GlWindow>>>;

    /// One window, shared by the stages of a check that follow each other.
    struct Gpu {
        window: Shared,
        fonts: FontBook,
        size: Size,
        /// Repaint everything, whatever the damage.
        whole: bool,
        screen: Vec<u8>,
        meters: Meters,
    }

    impl Gpu {
        fn with<R>(&self, f: impl FnOnce(&mut GlWindow) -> R) -> R {
            let mut window = self.window.borrow_mut();
            let window = window.as_mut().expect("a window");
            window.make_current().expect("its context is current");
            let (scale, more) = self.size.get();
            let (w, h) = fixture::pixels(scale);
            window.resize(w + more, h + more, scale).expect("a size");
            f(window)
        }
    }

    impl Stage for Gpu {
        fn scale(&self) -> f64 {
            self.size.get().0
        }
        fn offscreen(&mut self, use_it: &mut dyn FnMut(&mut dyn Offscreen)) {
            self.with(|window| {
                let surface = window.surface();
                surface.set_offscreen_meter(Some(self.meters.document.clone()));
                use_it(&mut surface.offscreen(&self.fonts));
            });
        }
        fn frame(&mut self, damage: Damage, draw: &mut dyn FnMut(&mut dyn Painter)) {
            let damage = if self.whole { Damage::All } else { damage };
            let pixels = self.with(|window| {
                let surface = window.surface();
                surface.set_meter(Some(self.meters.frame.clone()));
                surface
                    .paint(DESK, &self.fonts, damage, |p| draw(p))
                    .expect("the frame draws");
                assert!(surface.finish(), "the GPU finishes the frame");
                let pixels = surface.pixels().expect("the frame can be read");
                window.present().expect("the frame is presented");
                pixels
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

    /// Partial frames of a scene that changes in every way are those of a
    /// full redraw, also after a resize, at a new scale and on a new context.
    fn varied(gpu: &dyn Fn(bool) -> Gpu, size: &Size, renew: &dyn Fn()) {
        let mut scene = Scene::new(gpu(false), FRACTIONAL, true);
        let same = |scene: &Scene<Gpu>, what: &str| {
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
            let step = |scene: &mut Scene<Gpu>, damage: Damage, name: &str| {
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

    fn check(event_loop: &ActiveEventLoop) -> Result<(), String> {
        let share = GlShare::new();
        // One window for the frames in part, one for those to compare with.
        let mut windows: [Shared; 2] = Default::default();
        for w in &mut windows {
            let attrs = Window::default_attributes()
                .with_title("Stavro Graphics caret checks")
                .with_inner_size(PhysicalSize::new(VIEW.0 * 2., VIEW.1 * 2.));
            *w.borrow_mut() = Some(share.window(event_loop, attrs, false)?);
        }
        if let Some(gl) = &*windows[0].borrow() {
            println!("GL: {:?}", gl.info());
        }
        let fonts = bundled::book().map_err(|e| format!("bundled fonts: {e}"))?;
        let size: Size = Rc::new(Cell::new((1., 0)));
        let gpu = |window: &Shared, whole: bool| Gpu {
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
        // A real loss: both windows get a context of a new share group.
        let renew = || {
            share.lose();
            let old = windows.each_ref().map(|w| {
                let gl = w.borrow_mut().take().expect("a window");
                gl.window().clone()
            });
            for (w, old) in windows.iter().zip(old) {
                let gl = share.attach(event_loop, old, false);
                *w.borrow_mut() = Some(gl.expect("a new context"));
            }
        };
        for scale in SCALES {
            size.set((scale, 0));
            recording::replays(|| gpu(&windows[0], false));
            recording::rebuilds(gpu(&windows[0], false));
            let pair = || (gpu(&windows[0], false), gpu(&windows[1], true));
            for rings in [false, true] {
                let (mut stage, mut compare) = pair();
                let [cold, evicted, lost] =
                    tiles::b05(&mut stage, &mut compare, (rings, SLACK), renew);
                println!(
                    "scale {scale}: B05 cold {cold:?}\n  evicted {evicted:?}\n  lost {lost:?}"
                );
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
        Ok(())
    }

    #[derive(Default)]
    struct App(Option<Result<(), String>>);

    impl ApplicationHandler for App {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.0.is_none() {
                self.0 = Some(check(event_loop));
                event_loop.exit();
            }
        }
        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    }

    pub fn run() -> Result<(), String> {
        let event_loop = EventLoop::new().map_err(|e| format!("event loop: {e}"))?;
        let mut app = App::default();
        event_loop
            .run_app(&mut app)
            .map_err(|e| format!("event loop: {e}"))?;
        app.0.ok_or("the window never opened")?
    }
}

fn main() -> Result<(), String> {
    #[cfg(any(windows, target_os = "linux"))]
    return gpu::run();
    #[cfg(not(any(windows, target_os = "linux")))]
    Err("the desktop GPU renderer is for Windows and Linux".into())
}
