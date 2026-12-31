//! What safe code can do with [GlShare], [GlWindow] and the images they make,
//! on real GL: whatever is moved, kept or dropped in whatever order, the
//! renderer calls GL only in the context it belongs to. A call in another
//! one frees or draws textures there by the same numbers, so every step
//! looks at the images of the window it could have damaged.

use stavro_graphics::{Image, Offscreen, Painter, Rect, Rgba};
use stavro_graphics_skia::{FontBook, GlShare, GlWindow, RasterSurface};
use winit::dpi::PhysicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

const RED: Rgba = [220, 0, 0, 255];
const GREEN: Rgba = [0, 160, 0, 255];
const BLUE: Rgba = [0, 0, 240, 255];
const SIDE: f64 = 64.;
const ALL: Rect = Rect(0., 0., SIDE, SIDE);

fn open(share: &GlShare, event_loop: &ActiveEventLoop) -> Result<GlWindow, String> {
    let attrs = Window::default_attributes()
        .with_visible(false)
        .with_inner_size(PhysicalSize::new(SIDE, SIDE));
    share.window(event_loop, attrs, false)
}

/// A GPU image, drawn by `draw`, perhaps into the pixels of `recycle`.
fn made(
    gl: &mut GlWindow,
    book: &FontBook,
    recycle: Option<Image>,
    draw: &mut dyn FnMut(&mut dyn Painter),
) -> Result<Image, String> {
    gl.surface()
        .offscreen(book)
        .paint(SIDE, SIDE, 1., recycle, draw)
        .map_err(|e| e.to_string())
}

fn is(gl: &mut GlWindow, image: &Image, colour: Rgba, what: &str) -> Result<(), String> {
    let p = gl.surface().image_pixels(image);
    let p = p.ok_or_else(|| format!("{what}: no pixels"))?;
    match p.data.as_chunks().0.iter().find(|p| **p != colour) {
        None => Ok(()),
        Some(other) => Err(format!("{what}: {other:?}, not {colour:?}")),
    }
}

fn fill(c: Rgba) -> impl FnMut(&mut dyn Painter) {
    move |p| p.fill(ALL, c)
}

/// Two shares with a window each, made in turn as a careful host would.
fn pair(event_loop: &ActiveEventLoop) -> Result<[GlWindow; 2], String> {
    let a = open(&GlShare::new(), event_loop)?;
    let b = open(&GlShare::new(), event_loop)?;
    Ok([a, b])
}

/// One window's renderer is used while the other window is the current one.
fn used_out_of_turn(event_loop: &ActiveEventLoop, book: &FontBook) -> Result<(), String> {
    let [mut a, mut b] = pair(event_loop)?;
    a.make_current()?;
    let red = made(&mut a, book, None, &mut fill(RED))?;
    let spare = made(&mut a, book, None, &mut fill(RED))?;
    b.make_current()?;
    let blue = made(&mut b, book, None, &mut fill(BLUE))?;
    let more = made(&mut b, book, None, &mut fill(BLUE))?;
    // Draw into the first window's image, then free what it has in reserve.
    let green = made(&mut a, book, Some(red), &mut fill(GREEN))?;
    is(&mut b, &blue, BLUE, "after the other window drew")?;
    is(&mut b, &more, BLUE, "after the other window drew")?;
    is(&mut a, &green, GREEN, "the other window's image")?;
    drop((green, spare));
    a.surface().release_scratch();
    is(&mut b, &blue, BLUE, "after the other window freed textures")?;
    is(&mut b, &more, BLUE, "after the other window freed textures")
}

/// One share's image drawn in the other's window.
fn drawn_elsewhere(event_loop: &ActiveEventLoop, book: &FontBook) -> Result<(), String> {
    let [mut a, mut b] = pair(event_loop)?;
    a.make_current()?;
    let red = made(&mut a, book, None, &mut fill(RED))?;
    b.make_current()?;
    let shown = made(&mut b, book, None, &mut |p| {
        p.draw_image(&red, ALL, ALL, 1.);
    })?;
    is(&mut b, &shown, RED, "the image")
}

/// The surfaces change places, and one goes with the other's window.
fn swapped(event_loop: &ActiveEventLoop, book: &FontBook) -> Result<(), String> {
    let [mut a, mut b] = pair(event_loop)?;
    a.make_current()?;
    let red = made(&mut a, book, None, &mut fill(RED))?;
    let spare = made(&mut a, book, None, &mut fill(RED))?;
    b.make_current()?;
    let blue = made(&mut b, book, None, &mut fill(BLUE))?;
    let more = made(&mut b, book, None, &mut fill(BLUE))?;
    std::mem::swap(a.surface(), b.surface());
    drop((red, spare));
    b.make_current()?;
    b.surface().release_scratch();
    is(&mut a, &blue, BLUE, "after the swap")?;
    is(&mut a, &more, BLUE, "after the swap")?;
    b.present()?;
    drop(b);
    is(&mut a, &blue, BLUE, "after the other window closed")?;
    a.present()
}

/// The context is gone, and an image of it is left.
fn outlived(event_loop: &ActiveEventLoop, book: &FontBook) -> Result<(), String> {
    // Dropped after its window, with another window current.
    let [mut a, mut c] = pair(event_loop)?;
    a.make_current()?;
    let red = made(&mut a, book, None, &mut fill(RED))?;
    let spare = made(&mut a, book, None, &mut fill(RED))?;
    c.make_current()?;
    let green = made(&mut c, book, None, &mut fill(GREEN))?;
    let more = made(&mut c, book, None, &mut fill(GREEN))?;
    drop((a, spare));
    is(&mut c, &green, GREEN, "after the other window went")?;
    is(&mut c, &more, GREEN, "after the other window went")?;
    drop((c, green, more));

    // No context is left: `red` is of one that is gone.
    let mut c = open(&GlShare::new(), event_loop)?;
    let green = made(&mut c, book, None, &mut fill(GREEN))?;
    let mut page = RasterSurface::new(64, 64, 1.).ok_or("no raster surface")?;
    page.painter(book).draw_image(&red, ALL, ALL, 1.);
    if page.pixels().data.iter().any(|v| *v != 0) {
        return Err("an image of a context that is gone was drawn".into());
    }
    // Reused or not, the result may be blank but must not harm the rest.
    let reused = made(&mut c, book, Some(red), &mut fill(BLUE));
    drop(reused);
    c.surface().release_scratch();
    is(&mut c, &green, GREEN, "after an image of an older context")
}

/// A lost window goes after its replacement came.
fn lost(event_loop: &ActiveEventLoop, book: &FontBook) -> Result<(), String> {
    let share = GlShare::new();
    let mut c = open(&share, event_loop)?;
    let green = made(&mut c, book, None, &mut fill(GREEN))?;
    share.lose();
    let mut d = open(&share, event_loop)?;
    let blue = made(&mut d, book, None, &mut fill(BLUE))?;
    let took_over = c.make_current().is_ok();
    drop((c, green));
    is(&mut d, &blue, BLUE, "after a lost window closed")?;
    if took_over {
        return Err("a lost window took the place of the new context".into());
    }
    d.present()
}

/// A host abandons a surface: its context counts as lost, and the next window
/// gets one that works.
fn abandoned(event_loop: &ActiveEventLoop, book: &FontBook) -> Result<(), String> {
    let mut a = open(&GlShare::new(), event_loop)?;
    let red = made(&mut a, book, None, &mut fill(RED))?;
    a.surface().abandon();
    if !a.is_lost() {
        return Err("an abandoned context does not count as lost".into());
    }
    let mut b = open(&GlShare::new(), event_loop)?;
    let blue = made(&mut b, book, None, &mut fill(BLUE))?;
    drop((a, red));
    is(&mut b, &blue, BLUE, "after the abandoned window closed")?;
    b.present()
}

pub(super) fn check(event_loop: &ActiveEventLoop, book: &FontBook) -> Result<(), String> {
    type Route = fn(&ActiveEventLoop, &FontBook) -> Result<(), String>;
    let routes: [(&str, Route); 6] = [
        ("used out of turn", used_out_of_turn),
        ("drawn elsewhere", drawn_elsewhere),
        ("swapped", swapped),
        ("outlived", outlived),
        ("lost", lost),
        ("abandoned", abandoned),
    ];
    let failed: Vec<String> = routes
        .iter()
        .filter_map(|(name, route)| Some(format!("{name}: {}", route(event_loop, book).err()?)))
        .collect();
    match failed.is_empty() {
        true => Ok(()),
        false => Err(failed.join("; ")),
    }
}
