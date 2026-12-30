//! The M5 acceptance suite for images and offscreen surfaces, run headless
//! on every target (the demo binary on Linux, Windows and macOS, the native
//! macOS app through the FFI, and inside the wasm build in the browser).
//! It drives the real chart and its board with the hosts' own calls
//! ([FixtureChart::refresh_caches] before each frame) on a controlled clock,
//! with the CPU raster for pixels and offscreen surfaces.
//!
//! - **Cached equals direct**: at device scales 1, 1.25 and 2 the board with
//!   its page and annotations drawn from offscreen caches matches the board
//!   drawn directly, inside the page's rectangle, at rest and after the page
//!   has slid ([AGREE_MAX] per channel, [AGREE_OUTLIERS]). The thumbnail (the same caches
//!   scaled to 40%) is compared too and reported.
//! - **Moving a cached page avoids layout and painting**: during a whole
//!   slide (`Y`) no text is laid out, the page and annotation views are not
//!   rendered, no offscreen surface is allocated, and each frame paints the
//!   page as one image instead of its glyph runs; the same slide with the
//!   caches off (`U`) paints the page's runs on every frame.
//! - **Editing refreshes the affected content**: `W` re-renders only the
//!   annotation cache, into its recycled surface, and the new frame shows the
//!   edit (and still equals the direct render).
//! - **Resolution follows zoom at rest**: an eased zoom step reuses the caches
//!   while it runs and re-renders them once at the new scale when it ends.
//! - **Layers**: probes show the photo crop, the vignette mask fading the
//!   corners, the image mask clearing outside the brush, the multiply
//!   highlighter darkening the photo, and the shadows.
//! - **Idle**: once the slide ends the chart asks for no frames.
//! - **Reference capture**: the board at 100%, device scale 1, against the
//!   committed `assets/reference/m5-board.png` (the M4 tolerance).

use crate::board::{
    self, Board, BoardCounters, BOARD, PAGE, PAGE_AT, PHOTO_DST, SLIDE, SLIDE_TIME, THUMB,
};
use crate::chart::{ChartConfig, FixtureChart, IPAD_PORTRAIT};
use crate::paths_check::{Tolerance, REFERENCE_TOL};
use serde_json::{json, Value};
use stavro_application::{dispatch, Event};
use stavro_graphics::image::{CountingPainter, PaintCounts};
use stavro_graphics::{Affine, Painter, Rect, Rgba};
use stavro_graphics_skia::{decode_image, FontBook, OffscreenPool, Pixels, RasterSurface};
use std::cell::Cell;
use std::time::{Duration, Instant};

macro_rules! ensure {
    ($cond:expr, $($fmt:tt)+) => {
        let ok: bool = $cond;
        if !ok {
            return Err(format!($($fmt)+));
        }
    };
}

/// The committed reference capture of the board at 100%, device scale 1.
pub const REFERENCE_PNG: &[u8] = include_bytes!("../../assets/reference/m5-board.png");
/// Largest channel difference allowed between cached and direct pixels in
/// the page's rectangle (both are the same raster at the same pixel grid;
/// premultiplied rounding of the annotation layer may differ by a level).
pub const AGREE_MAX: u8 = 2;
/// Share of the page's pixels allowed to differ by more than [AGREE_MAX].
/// The cache is drawn with one scale (`device x zoom x board`) where the
/// direct pass composes the same factors in f32, one ulp apart; Skia's
/// antialiased stroker can then cover a few edge pixels of a hand-drawn
/// stroke differently (23 of 440,320 pixels at device scale 2). A moved,
/// blurred or resampled page differs in thousands.
pub const AGREE_OUTLIERS: f64 = 0.0002;
/// Device scales the agreement is checked at.
pub const DEVICE_SCALES: [f64; 3] = [1., 1.25, 2.];
/// Frame interval of the controlled clock.
const FRAME: Duration = Duration::from_millis(16);
const WHITE: Rgba = [255, 255, 255, 255];

fn chart(book: &FontBook) -> Result<FixtureChart, String> {
    FixtureChart::new(&ChartConfig::bundled(IPAD_PORTRAIT.1, 16.), book).map_err(|e| e.to_string())
}

fn board(c: &FixtureChart) -> Result<&Board, String> {
    c.board().ok_or_else(|| "the chart has no board".into())
}

/// Page units per board unit at 100% (the board fills the page width).
fn board_scale(c: &FixtureChart) -> f64 {
    c.board_placement().1
}

/// Refresh the chart's caches as a host does before a frame.
fn refresh(
    c: &mut FixtureChart,
    pool: &mut OffscreenPool,
    book: &FontBook,
    device: f64,
) -> Result<board::Refreshed, String> {
    c.refresh_caches(&mut pool.raster(book), device)
        .map_err(|e| format!("offscreen: {e}"))
}

/// The board alone at the chart's zoom and `device` pixels per unit.
fn board_pixels(c: &FixtureChart, book: &FontBook, device: f64) -> Result<Pixels, String> {
    Ok(board_surface(c, book, device)?.pixels())
}

fn board_surface(c: &FixtureChart, book: &FontBook, device: f64) -> Result<RasterSurface, String> {
    let k = board_scale(c) * c.viewport().transform().scale;
    let (w, h) = (
        (BOARD.0 * k * device).ceil() as u32,
        (BOARD.1 * k * device).ceil() as u32,
    );
    let mut s = RasterSurface::new(w, h, device).ok_or("raster surface")?;
    s.clear(WHITE);
    {
        let mut p = s.painter(book);
        p.concat(Affine::scale(k, k));
        board(c)?.render(&mut p);
    }
    let errors = s.take_errors();
    ensure!(errors.is_empty(), "paint errors: {errors:?}");
    Ok(s)
}

/// Largest channel difference and differing pixels inside device rect `r`.
fn diff(a: &Pixels, b: &Pixels, r: Rect) -> (u8, usize) {
    let d = diff_over(a, b, r, 0);
    (d.0, d.1)
}

/// Largest channel difference, pixels differing, pixels differing by more
/// than `over`, and pixels compared, inside device rect `r`.
fn diff_over(a: &Pixels, b: &Pixels, r: Rect, over: u8) -> (u8, usize, usize, usize) {
    let (x0, y0) = (r.0.floor().max(0.) as u32, r.1.floor().max(0.) as u32);
    let x1 = ((r.0 + r.2).ceil() as u32).min(a.width);
    let y1 = ((r.1 + r.3).ceil() as u32).min(a.height);
    let (mut max, mut n, mut big) = (0u8, 0usize, 0usize);
    for y in y0..y1 {
        for x in x0..x1 {
            let (p, q) = (a.get(x, y), b.get(x, y));
            let m = (0..4).map(|i| p[i].abs_diff(q[i])).max().unwrap_or(0);
            max = max.max(m);
            n += usize::from(m > 0);
            big += usize::from(m > over);
        }
    }
    let total = (x1.saturating_sub(x0) * y1.saturating_sub(y0)) as usize;
    (max, n, big, total)
}

/// Cached and direct agree in `r` (see [AGREE_MAX], [AGREE_OUTLIERS]).
pub(crate) fn agrees(a: &Pixels, b: &Pixels, r: Rect) -> (bool, Value) {
    let (max, n, big, total) = diff_over(a, b, r, AGREE_MAX);
    let share = big as f64 / total.max(1) as f64;
    (
        share <= AGREE_OUTLIERS,
        json!({ "max_diff": max, "pixels_differing": n, "pixels_over_max": big,
                "share_over_max": share, "pixels": total }),
    )
}

pub(crate) fn scale_rect(r: Rect, k: f64) -> Rect {
    Rect(r.0 * k, r.1 * k, r.2 * k, r.3 * k)
}

/// Run a slide (`Y`) to its end on the controlled clock, refreshing and
/// painting the board every frame into a CPU raster through a counting
/// painter. Returns frames, paint counts per frame and the time spent
/// refreshing and painting.
fn slide(
    c: &mut FixtureChart,
    pool: &mut OffscreenPool,
    book: &FontBook,
    device: f64,
    t0: Duration,
) -> Result<(u32, Vec<PaintCounts>, Duration), String> {
    let r = dispatch(c, Event::Key("y"), t0);
    ensure!(r.handled && r.next_frame, "Y did not start the slide");
    let (mut frames, mut per, mut spent) = (0u32, Vec::new(), Duration::ZERO);
    let k = board_scale(c) * c.viewport().transform().scale;
    let mut surface = RasterSurface::new(
        (BOARD.0 * k * device).ceil() as u32,
        (BOARD.1 * k * device).ceil() as u32,
        device,
    )
    .ok_or("raster surface")?;
    let mut now = t0;
    while c.animating() {
        ensure!(frames < 100, "the slide did not end");
        now += FRAME;
        dispatch(c, Event::Frame, now);
        let start = Instant::now();
        refresh(c, pool, book, device)?;
        let counts = Cell::new(PaintCounts::default());
        surface.clear(WHITE);
        {
            let mut inner = surface.painter(book);
            inner.concat(Affine::scale(k, k));
            let mut p = CountingPainter::new(&mut inner, &counts);
            board(c)?.render(&mut p);
        }
        spent += start.elapsed();
        let errors = surface.take_errors();
        ensure!(errors.is_empty(), "paint errors: {errors:?}");
        per.push(counts.get());
        frames += 1;
    }
    ensure!(
        now - t0 >= SLIDE_TIME && now - t0 < SLIDE_TIME + FRAME,
        "the slide ended after {:?}",
        now - t0
    );
    Ok((frames, per, spent))
}

/// Cached equals direct at several device scales, at rest and moved.
fn agree(book: &FontBook) -> Result<Value, String> {
    let mut cases = Vec::new();
    for device in DEVICE_SCALES {
        let mut c = chart(book)?;
        let mut pool = OffscreenPool::new();
        let k = board_scale(&c) * device;
        for moved in [false, true] {
            if moved {
                slide(&mut c, &mut pool, book, device, Duration::from_secs(2))?;
            }
            let done = refresh(&mut c, &mut pool, book, device)?;
            ensure!(
                moved || (done.page && done.annotation),
                "the first refresh did not render both caches"
            );
            ensure!(
                board(&c)?.caches().0.is_some(),
                "no page cache at device scale {device}"
            );
            let cached = board_pixels(&c, book, device)?;
            let b = board(&c)?;
            let cache_px = b.caches().0.ok_or("no page cache")?.pixel_size();
            let cache_scale = b.cache_scale();
            c.board_mut().ok_or("no board")?.set_caching(false);
            let direct = board_pixels(&c, book, device)?;
            c.board_mut().ok_or("no board")?.set_caching(true);
            let b = board(&c)?;
            let page = scale_rect(b.page_rect(), k);
            let (ok, page_diff) = agrees(&cached, &direct, page);
            let (thumb_max, thumb_n) = diff(&cached, &direct, scale_rect(THUMB, k));
            ensure!(
                ok,
                "device {device}, moved {moved}: cached and direct pages differ: {page_diff}"
            );
            cases.push(json!({
                "device_scale": device,
                "moved": moved,
                "page_px": [page.0, page.1, page.2, page.3],
                "cache_px": cache_px,
                "cache_scale": cache_scale,
                "page": page_diff,
                "thumbnail_max_diff": thumb_max,
                "thumbnail_pixels_differing": thumb_n,
            }));
            ensure!(
                (cache_scale - k).abs() < 1e-12,
                "cache scale {cache_scale} for {k} px per board unit"
            );
        }
        // Page and slide positions land on whole device pixels.
        let r = scale_rect(Rect(PAGE_AT.0 + SLIDE, PAGE_AT.1, PAGE.0, 0.), k);
        ensure!(
            [r.0, r.1, r.2].iter().all(|v| (v - v.round()).abs() < 1e-9),
            "page origin {r:?} is not pixel aligned"
        );
    }
    Ok(json!({ "max_allowed": AGREE_MAX, "outlier_share_allowed": AGREE_OUTLIERS, "cases": cases }))
}

/// Moving the cached page avoids text layout and page painting.
fn moving(book: &FontBook) -> Result<Value, String> {
    let device = 1.25;
    let mut c = chart(book)?;
    let mut pool = OffscreenPool::new();
    refresh(&mut c, &mut pool, book, device)?;
    // Warm the glyph and shader caches so the timings compare like with like.
    board_pixels(&c, book, device)?;
    let before: BoardCounters = board(&c)?.counters();
    let stats = pool.stats();
    let (frames, per, cached_time) =
        slide(&mut c, &mut pool, book, device, Duration::from_secs(2))?;
    let after = board(&c)?.counters();
    let moved_stats = pool.stats();
    ensure!(frames >= 20, "only {frames} slide frames");
    ensure!(
        after.layouts == before.layouts,
        "text was laid out while moving"
    );
    ensure!(
        after.page_renders == before.page_renders
            && after.annotation_renders == before.annotation_renders,
        "the page or annotations re-rendered while moving: {before:?} -> {after:?}"
    );
    ensure!(
        after.cached_draws - before.cached_draws == u64::from(frames)
            && after.direct_draws == before.direct_draws,
        "not every moving frame drew from the cache: {before:?} -> {after:?}"
    );
    ensure!(
        moved_stats.surfaces_created == stats.surfaces_created
            && moved_stats.renders == stats.renders,
        "offscreen work while moving: {stats:?} -> {moved_stats:?}"
    );
    // The same slide with the caches off paints the page every frame.
    dispatch(&mut c, Event::Key("u"), Duration::from_secs(3));
    let (dframes, dper, direct_time) =
        slide(&mut c, &mut pool, book, device, Duration::from_secs(4))?;
    let direct = board(&c)?.counters();
    dispatch(&mut c, Event::Key("u"), Duration::from_secs(5));
    let runs = board(&c)?.page().glyph_runs() as u64;
    let cached_runs = per.iter().map(|p| p.glyph_runs).max().unwrap_or(0);
    let direct_runs = dper.iter().map(|p| p.glyph_runs).min().unwrap_or(0);
    ensure!(
        direct_runs >= cached_runs + 2 * runs,
        "direct frames paint {direct_runs} glyph runs, cached {cached_runs} (page has {runs}, drawn twice)"
    );
    ensure!(
        direct.page_renders - after.page_renders >= 2 * u64::from(dframes),
        "direct frames did not render the page"
    );
    Ok(json!({
        "frames": frames,
        "layouts_while_moving": after.layouts - before.layouts,
        "page_renders_while_moving": after.page_renders - before.page_renders,
        "annotation_renders_while_moving": after.annotation_renders - before.annotation_renders,
        "surfaces_created_while_moving": moved_stats.surfaces_created - stats.surfaces_created,
        "glyph_runs_per_frame": { "cached": cached_runs, "direct": direct_runs, "page": runs },
        "images_per_frame": per.first().map(|p| p.images),
        "direct_page_renders": direct.page_renders - after.page_renders,
        "raster_ms_per_frame": {
            "cached": cached_time.as_secs_f64() * 1e3 / f64::from(frames),
            "direct": direct_time.as_secs_f64() * 1e3 / f64::from(dframes),
        },
    }))
}

/// Editing the annotation refreshes only its cache.
fn edit(book: &FontBook) -> Result<Value, String> {
    let device = 1.;
    let mut c = chart(book)?;
    let mut pool = OffscreenPool::new();
    refresh(&mut c, &mut pool, book, device)?;
    let k = board_scale(&c) * device;
    let before_px = board_pixels(&c, book, device)?;
    let before = board(&c)?.counters();
    let stats = pool.stats();
    let r = dispatch(&mut c, Event::Key("w"), Duration::from_secs(2));
    ensure!(r.handled && r.redraw, "W was not handled");
    let done = refresh(&mut c, &mut pool, book, device)?;
    ensure!(
        done == board::Refreshed {
            page: false,
            annotation: true
        },
        "the edit refreshed {done:?}"
    );
    let after = board(&c)?.counters();
    let after_stats = pool.stats();
    ensure!(
        after.page_renders == before.page_renders
            && after.annotation_renders == before.annotation_renders + 1
            && after.layouts == before.layouts,
        "edit cost {before:?} -> {after:?}"
    );
    ensure!(
        after_stats.surfaces_created == stats.surfaces_created
            && after_stats.surfaces_reused == stats.surfaces_reused + 1,
        "the annotation surface was not recycled: {stats:?} -> {after_stats:?}"
    );
    let page = scale_rect(board(&c)?.page_rect(), k);
    let after_px = board_pixels(&c, book, device)?;
    let (_, changed) = diff(&before_px, &after_px, page);
    ensure!(changed > 100, "the edit changed only {changed} pixels");
    c.board_mut().ok_or("no board")?.set_caching(false);
    let direct = board_pixels(&c, book, device)?;
    let (ok, agreement) = agrees(&after_px, &direct, page);
    ensure!(ok, "after the edit cached and direct differ: {agreement}");
    Ok(json!({
        "refreshed": { "page": done.page, "annotation": done.annotation },
        "pixels_changed": changed,
        "surfaces_created": after_stats.surfaces_created - stats.surfaces_created,
        "surfaces_reused": after_stats.surfaces_reused - stats.surfaces_reused,
        "live_surfaces": after_stats.live_surfaces,
        "cached_vs_direct": agreement,
    }))
}

/// A zoom step reuses the caches while it runs and re-renders at rest.
fn zoom(book: &FontBook) -> Result<Value, String> {
    let device = 1.;
    let mut c = chart(book)?;
    let mut pool = OffscreenPool::new();
    // A window-sized view: `J` brings the board into it (only a board in
    // view keeps its caches).
    c.set_view(Rect(0., 0., 816., 640.));
    let mut now = Duration::from_secs(1);
    dispatch(&mut c, Event::Key("j"), now);
    while c.animating() {
        now += FRAME;
        dispatch(&mut c, Event::Frame, now);
    }
    ensure!(c.board_shown(), "J did not bring the board into view");
    refresh(&mut c, &mut pool, book, device)?;
    let start = pool.stats();
    let t0 = Duration::from_secs(2);
    // `+`: an eased zoom step about the view's centre (`z` jumps).
    let r = dispatch(&mut c, Event::Key("+"), t0);
    ensure!(r.next_frame, "the zoom step did not start");
    let mut now = t0;
    let mut mid_refreshes = 0;
    let mut frames = 0;
    while c.animating() {
        ensure!(frames < 100, "the zoom did not end");
        now += FRAME;
        dispatch(&mut c, Event::Frame, now);
        let done = refresh(&mut c, &mut pool, book, device)?;
        if c.animating() {
            mid_refreshes += u32::from(done.page) + u32::from(done.annotation);
        } else {
            ensure!(
                done.page && done.annotation,
                "the rest frame did not re-render the caches at the new scale"
            );
        }
        frames += 1;
    }
    ensure!(
        mid_refreshes == 0,
        "{mid_refreshes} cache renders during the zoom step"
    );
    ensure!(frames > 3, "the zoom step took {frames} frames");
    let k = board_scale(&c) * c.viewport().transform().scale;
    ensure!(
        k > board_scale(&c) * 1.01,
        "the zoom did not change the scale"
    );
    let b = board(&c)?;
    ensure!(
        (b.cache_scale() - k).abs() < 1e-12,
        "cache scale {} at rest, want {k}",
        b.cache_scale()
    );
    let end = pool.stats();
    Ok(json!({
        "frames": frames,
        "renders_during_step": mid_refreshes,
        "renders_at_rest": end.renders - start.renders,
        "cache_scale": b.cache_scale(),
        "live_surfaces": end.live_surfaces,
    }))
}

fn luma(p: Rgba) -> f64 {
    (f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2])) / 3.
}

/// Pixel probes for the layer effects at 100%, device scale 1.
fn layers(book: &FontBook) -> Result<Value, String> {
    let c = chart(book)?;
    let k = board_scale(&c);
    let px = board_pixels(&c, book, 1.)?;
    let at = |x: f64, y: f64| px.get((x * k) as u32, (y * k) as u32);
    let d = PHOTO_DST;
    // Vignette: the corner fades toward the card, the centre is photo.
    let corner = at(d.0 + 2., d.1 + 2.);
    let centre = at(d.0 + d.2 / 2., d.1 + 30.);
    ensure!(
        luma(corner) > 235.,
        "the vignette left the photo corner at {corner:?}"
    );
    ensure!(
        luma(centre) < 235.,
        "no photo at the vignette's centre: {centre:?}"
    );
    // Image mask: outside the brush is card, inside is photo.
    let s = board::spot_dst();
    let outside = at(s.0 + 1., s.1 + 1.);
    let inside = at(s.0 + s.2 / 2., s.1 + 70.);
    ensure!(
        outside == [255, 255, 255, 255],
        "the image mask let {outside:?} through at its corner"
    );
    ensure!(
        luma(inside) < 250.,
        "the masked photo is missing: {inside:?}"
    );
    // Multiply: the highlighter keeps the photo's dark detail (darker than
    // a plain yellow stroke on white would be).
    let hl = at(s.0 + 120., s.1 + 30.);
    ensure!(
        hl[2] < 120 && hl[0] > hl[2],
        "the highlighter is not a multiply over the photo: {hl:?}"
    );
    // Shadow under the page: darker than the card beside it.
    let page = PAGE_AT;
    let shadow = at(page.0 + PAGE.0 / 2., page.1 + PAGE.1 + 2.);
    let card = at(page.0 + PAGE.0 / 2., page.1 + PAGE.1 + 9.);
    ensure!(
        luma(shadow) + 4. < luma(card),
        "no page shadow: {shadow:?} vs card {card:?}"
    );
    Ok(json!({
        "vignette": { "corner": corner, "centre": centre },
        "image_mask": { "outside": outside, "inside": inside },
        "multiply": hl,
        "shadow": { "under_page": shadow, "card": card },
    }))
}

/// No frames are asked for once the board is still.
fn idle(book: &FontBook) -> Result<Value, String> {
    let mut c = chart(book)?;
    let t0 = Duration::from_secs(2);
    dispatch(&mut c, Event::Key("y"), t0);
    let mut now = t0;
    while c.animating() {
        now += FRAME;
        dispatch(&mut c, Event::Frame, now);
    }
    let end = now;
    let mut requested = 0;
    while now < end + Duration::from_secs(2) {
        now += FRAME;
        requested += u32::from(dispatch(&mut c, Event::Frame, now).next_frame);
    }
    ensure!(requested == 0, "{requested} frames requested while idle");
    ensure!(
        (board(&c)?.slide() - SLIDE).abs() < 1e-12,
        "the slide rests at {}",
        board(&c)?.slide()
    );
    Ok(json!({ "frames_requested_idle_2s": requested }))
}

/// The board at 100%, device scale 1, with warm caches.
fn reference_surface(book: &FontBook) -> Result<RasterSurface, String> {
    let mut c = chart(book)?;
    let mut pool = OffscreenPool::new();
    refresh(&mut c, &mut pool, book, 1.)?;
    board_surface(&c, book, 1.)
}

/// The reference capture as PNG (developer tool and CI comparison file).
pub fn board_png(book: &FontBook) -> Result<Vec<u8>, String> {
    reference_surface(book)?
        .encode_png()
        .ok_or_else(|| "PNG encoding failed".into())
}

fn reference(book: &FontBook) -> Result<Value, String> {
    let want = decode_image(REFERENCE_PNG).ok_or("the reference PNG does not decode")?;
    let start = Instant::now();
    let got = reference_surface(book)?.pixels();
    let took = start.elapsed();
    let Tolerance {
        mean,
        strong,
        strong_share,
    } = REFERENCE_TOL;
    ensure!(
        (want.width, want.height) == (got.width, got.height),
        "reference is {}x{}, render is {}x{}",
        want.width,
        want.height,
        got.width,
        got.height
    );
    let (mut sum, mut n_strong, mut max) = (0u64, 0usize, 0u8);
    for (a, b) in got.data.chunks(4).zip(want.data.chunks(4)) {
        let mut m = 0;
        for c in 0..4 {
            let d = a[c].abs_diff(b[c]);
            sum += u64::from(d);
            m = m.max(d);
        }
        max = max.max(m);
        n_strong += usize::from(m > strong);
    }
    let n = (got.width * got.height) as f64;
    let mad = sum as f64 / (n * 4.);
    let share = n_strong as f64 / n;
    ensure!(
        mad <= mean && share <= strong_share,
        "board differs from the reference: mean {mad:.3}, {share:.4} of pixels by more than {strong}"
    );
    Ok(json!({
        "size": [got.width, got.height],
        "mean_abs_diff": mad,
        "strong_share": share,
        "max_diff": max,
        "render_ms": took.as_secs_f64() * 1e3,
    }))
}

pub fn run(book: &FontBook) -> Result<Value, String> {
    Ok(json!({
        "schema": 1,
        "agree": agree(book)?,
        "moving": moving(book)?,
        "edit": edit(book)?,
        "zoom": zoom(book)?,
        "layers": layers(book)?,
        "idle": idle(book)?,
        "reference": reference(book)?,
        "pass": true,
    }))
}
