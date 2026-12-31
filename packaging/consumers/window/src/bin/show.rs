//! Shows the badge of ../../two-libraries in a window until it is closed: one
//! library measures the label, the other draws. With `--once`, one frame.
// One call allows it: opening the window.
#![deny(unsafe_code)]

use stavro_graphics_sdk::{fonts::bundled, Damage, FontBook, TextLayout};
use stavro_graphics_window::GlfwWindow;

const PAPER: [u8; 4] = [255; 4];
/// The badge in logical units.
const SIZE: (f64, f64) = (120., 50.);

/// Draw the badge as large as fits. Returns the scale, or nothing for a
/// window without a size, as a minimized one has.
fn frame(shown: &mut GlfwWindow, fonts: &FontBook, label: &TextLayout) -> Option<f64> {
    let (w, h) = shown.size();
    let scale = (f64::from(w) / SIZE.0).min(f64::from(h) / SIZE.1);
    if scale <= 0. {
        return None;
    }
    let surface = shown.surface();
    surface.resize(w as u32, h as u32, scale).expect("a size");
    surface
        .paint(PAPER, fonts, Damage::All, |p| badge::draw(p, label))
        .expect("the frame draws");
    assert!(surface.finish(), "the frame is submitted");
    Some(scale)
}

/// Read the frame back, before it is shown: the square, the paper and the
/// label's dark pixels, which are counted.
fn check(shown: &mut GlfwWindow, scale: f64) -> usize {
    let pixels = shown.surface().pixels().expect("the frame can be read");
    let at = |x: f64, y: f64| pixels.get((x * scale) as u32, (y * scale) as u32);
    assert_eq!(at(30., 25.), badge::BLUE);
    assert_eq!(at(2., 2.), PAPER);
    let label = (240..480).flat_map(|x| (40..160).map(move |y| (x, y)));
    let dark = label.filter(|&(x, y)| at(f64::from(x) / 4., f64::from(y) / 4.)[0] < 128);
    dark.count()
}

fn main() {
    let once = std::env::args().any(|a| a == "--once");
    let mut glfw = glfw::init_no_callbacks().expect("a display");
    // SAFETY: the only window. Its surface stays in it, no image is made with
    // it, and nothing else here calls GL.
    #[allow(unsafe_code)]
    let mut shown = unsafe { GlfwWindow::open(&mut glfw, "Two libraries, one SDK") };
    let fonts = bundled::book().expect("the bundled fonts load");

    // The control: a shorter label has fewer dark pixels.
    let [long, short] = ["Colour", "C"].map(|text| {
        let label = labels::label(&fonts, text);
        let scale = frame(&mut shown, &fonts, &label).expect("a new window has a size");
        check(&mut shown, scale)
    });
    assert!(long > short && short > 0, "{long} and {short} dark samples");

    let label = labels::label(&fonts, "Colour");
    loop {
        if frame(&mut shown, &fonts, &label).is_some() {
            shown.present();
        }
        if once {
            break;
        }
        glfw.wait_events();
        if shown.should_close() {
            break;
        }
    }
    println!("two libraries shown: {long} label samples");
}
