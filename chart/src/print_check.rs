//! M9 printing: the annotated page's exports and the acceptance suite,
//! shared by the demo binary, the native Apple apps (through the FFI) and
//! the wasm build. Every export draws the one [AnnotatedPage] View; a
//! [Tee] painter records what each surface was asked to draw so the
//! checks can prove the PDF, the PNGs, the screen and the preview got the
//! same drawing.

use crate::board::PHOTO_PNG;
use crate::page::{ops_text, AnnotatedPage, Paper};
use stavro_application::View;
use stavro_graphics::recording::{Op, Surface};
use stavro_graphics::{
    Affine, Capability, FontId, Glyph, GlyphText, Image, Layer, Mesh, Paint, Painter, Path,
    PlacedRun, Point, Rect, Rgba, Stroke, Transform,
};
use stavro_graphics_skia::{load_image, FontBook, PdfDocument, RasterSurface};

/// The dpi every target exports PNGs at (Letter), and A4's.
pub const LETTER_DPIS: [f64; 3] = [72., 144., 300.];
pub const A4_DPIS: [f64; 1] = [144.];

/// Lay the page out on `paper` with the bundled fonts and the M5 photo.
pub fn page(paper: Paper, book: &FontBook) -> Result<AnnotatedPage, String> {
    let photo = load_image(PHOTO_PNG, 1.).ok_or("the M5 photo did not decode")?;
    AnnotatedPage::new(paper, book, photo)
}

/// Forwards every call to two painters: a real surface and the recorder.
pub struct Tee<'a, 'b>(pub &'a mut dyn Painter, pub &'b mut dyn Painter);

impl Painter for Tee<'_, '_> {
    fn supports(&self, c: Capability) -> bool {
        self.0.supports(c) && self.1.supports(c)
    }
    fn unsupported(&mut self, c: Capability) {
        self.0.unsupported(c);
        self.1.unsupported(c);
    }
    fn save(&mut self) {
        self.0.save();
        self.1.save();
    }
    fn restore(&mut self) {
        self.0.restore();
        self.1.restore();
    }
    fn transform(&mut self, t: Transform) {
        self.0.transform(t);
        self.1.transform(t);
    }
    fn clip(&mut self, r: Rect) {
        self.0.clip(r);
        self.1.clip(r);
    }
    fn fill(&mut self, r: Rect, c: Rgba) {
        self.0.fill(r, c);
        self.1.fill(r, c);
    }
    fn line(&mut self, a: Point, b: Point, w: f64, c: Rgba) {
        self.0.line(a, b, w, c);
        self.1.line(a, b, w, c);
    }
    fn glyphs(&mut self, f: FontId, size: f64, g: &[Glyph], c: Rgba) {
        self.0.glyphs(f, size, g, c);
        self.1.glyphs(f, size, g, c);
    }
    fn glyphs_with_text(&mut self, f: FontId, size: f64, g: &[Glyph], t: &GlyphText, c: Rgba) {
        self.0.glyphs_with_text(f, size, g, t, c);
        self.1.glyphs_with_text(f, size, g, t, c);
    }
    fn glyph_run(&mut self, run: &PlacedRun, c: Rgba) {
        self.0.glyph_run(run, c);
        self.1.glyph_run(run, c);
    }
    fn polyline(&mut self, p: &[Point], w: f64, c: Rgba) {
        self.0.polyline(p, w, c);
        self.1.polyline(p, w, c);
    }
    fn concat(&mut self, m: Affine) {
        self.0.concat(m);
        self.1.concat(m);
    }
    fn clip_path(&mut self, p: &Path) {
        self.0.clip_path(p);
        self.1.clip_path(p);
    }
    fn fill_path(&mut self, p: &Path, paint: &Paint) {
        self.0.fill_path(p, paint);
        self.1.fill_path(p, paint);
    }
    fn stroke_path(&mut self, p: &Path, s: &Stroke, paint: &Paint) {
        self.0.stroke_path(p, s, paint);
        self.1.stroke_path(p, s, paint);
    }
    fn draw_image(&mut self, i: &Image, src: Rect, dst: Rect, o: f64) {
        self.0.draw_image(i, src, dst, o);
        self.1.draw_image(i, src, dst, o);
    }
    fn save_layer(&mut self, l: &Layer) {
        self.0.save_layer(l);
        self.1.save_layer(l);
    }
    fn draw_mesh(&mut self, i: &Image, m: &Mesh, o: f64) {
        self.0.draw_mesh(i, m, o);
        self.1.draw_mesh(i, m, o);
    }
}

/// An export and the drawing its surface was asked for.
pub struct Export {
    pub bytes: Vec<u8>,
    pub ops: Vec<Op>,
}

fn paint_errors(e: Vec<stavro_graphics_skia::PaintError>) -> String {
    format!("paint errors: {e:?}")
}

/// One PDF page of the physical paper size with `draw` on it.
fn pdf_with(
    paper: Paper,
    book: &FontBook,
    draw: impl FnOnce(&mut dyn Painter),
) -> Result<Export, String> {
    let mut bytes = Vec::new();
    let mut rec = Surface::default();
    {
        let mut doc = PdfDocument::new(&mut bytes);
        {
            let mut page = doc.page_sized(paper.size());
            let mut painter = page.painter(book);
            let mut r = rec.painter();
            draw(&mut Tee(&mut painter, &mut r));
        }
        doc.finish().map_err(paint_errors)?;
    }
    if bytes.is_empty() {
        return Err("the PDF is empty".into());
    }
    Ok(Export {
        bytes,
        ops: rec.ops,
    })
}

/// The page as a one-page PDF of the paper's size.
pub fn page_pdf(page: &AnnotatedPage, book: &FontBook) -> Result<Export, String> {
    pdf_with(page.paper(), book, |p| page.render(p))
}

/// The overlay sheet for the page's paper.
pub fn overlay_pdf(page: &AnnotatedPage, book: &FontBook) -> Result<Export, String> {
    pdf_with(page.paper(), book, |p| page.render_overlay(p))
}

/// The page as a PNG at `dpi` (pixels = points x dpi / 72), carrying its
/// resolution in `pHYs`.
pub fn page_png(page: &AnnotatedPage, dpi: f64, book: &FontBook) -> Result<Export, String> {
    let mut surface =
        RasterSurface::page(page.size(), dpi).ok_or_else(|| format!("no {dpi} dpi surface"))?;
    let mut rec = Surface::default();
    {
        let mut painter = surface.painter(book);
        let mut r = rec.painter();
        page.render(&mut Tee(&mut painter, &mut r));
    }
    let errors = surface.take_errors();
    if !errors.is_empty() {
        return Err(paint_errors(errors));
    }
    let bytes = surface
        .encode_png_at_dpi(dpi)
        .ok_or("PNG encoding failed")?;
    Ok(Export {
        bytes,
        ops: rec.ops,
    })
}

/// The page's drawing as the comparison text (see [ops_text]).
pub fn page_ops(page: &AnnotatedPage) -> String {
    let mut rec = Surface::default();
    page.render(&mut rec.painter());
    ops_text(&rec.ops)
}

/// Developer tool: write the page as `<path>` (PDF when it ends in .pdf,
/// otherwise a PNG at `dpi`).
pub fn write_one(path: &str, paper: Paper, dpi: f64, book: &FontBook) -> Result<(), String> {
    let p = page(paper, book)?;
    let e = if path.ends_with(".pdf") {
        page_pdf(&p, book)?
    } else {
        page_png(&p, dpi, book)?
    };
    std::fs::write(path, e.bytes).map_err(|e| format!("{path}: {e}"))
}

// ---------------------------------------------------------------------------
// The acceptance suite (`--print-check`).

use crate::chart::{ChartConfig, FixtureChart, IPAD_PORTRAIT};
use crate::page::{Geometry, PrintPreview, CONTENT, PREVIEW_UNITS_PER_POINT, RULE_MM};
use crate::paths_check::{Tolerance, REFERENCE_TOL};
use serde_json::{json, Value};
use stavro_application::{dispatch, Event, Modifiers, Reply};
use stavro_graphics::print::{mm, PageSize};
use stavro_graphics::recording::top_level_blocks;
use stavro_graphics_skia::{decode_image, png_dpi, Pixels};
use std::time::{Duration, Instant};

macro_rules! ensure {
    ($cond:expr, $($fmt:tt)+) => {
        let ok: bool = $cond;
        if !ok {
            return Err(format!($($fmt)+));
        }
    };
}

/// The committed drawing of the page on each paper ([page_ops]), the
/// cross-target reference: every target's recording must equal it byte
/// for byte.
pub const REFERENCE_OPS_LETTER: &str =
    include_str!("../../assets/reference/m9-page-ops-letter.txt");
pub const REFERENCE_OPS_A4: &str = include_str!("../../assets/reference/m9-page-ops-a4.txt");
/// The committed reference capture: the Letter page at 72 dpi.
pub const REFERENCE_PNG: &[u8] = include_bytes!("../../assets/reference/m9-page.png");
/// The preview is captured at this device scale: at 100% a point is
/// 4/3 x 1.5 = 2 device pixels, the 144 dpi export's scale.
pub const PREVIEW_DEVICE_SCALE: f64 = 1.5;
/// The view the preview capture uses (view units). Its width puts the page
/// on whole device pixels: (1000 - 816) / 2 x 1.5 = 138.
pub const PREVIEW_VIEW: Rect = Rect(0., 0., 1000., 1150.);
/// Screen (preview) against the 144 dpi PNG: the same rasterizer and the
/// same scale, but the preview draws the page under a translation and a
/// clip; edges may differ by a level.
pub const SCREEN_TOL: Tolerance = Tolerance {
    mean: 0.01,
    strong: 8,
    strong_share: 0.,
};
/// Half-width of the band skipped around each preview margin guide.
pub const GUIDE_BAND_PX: f64 = 3.;
/// SkPDF writes the page size with few significant digits (A4's
/// 595.276 x 841.89 pt becomes 595.25 x 842, 0.04 mm off), so the
/// MediaBox is checked to a quarter point (0.09 mm).
pub const MEDIA_BOX_TOL_PT: f64 = 0.25;
/// Rule length tolerance in pixels, at every dpi.
pub const RULE_TOL_PX: f64 = 1.;
/// The rasterized regions of the page PDF: SkPDF draws a filtered layer
/// (a blur or a mask) as an image at 288 dpi.
pub const RASTER_REGIONS: [(&str, &str); 2] = [
    (
        "photo shadow",
        "a drop shadow is a Gaussian blur; PDF has no blur operator, so SkPDF rasterizes the shadow layer (288 dpi)",
    ),
    (
        "photo with soft mask and 92% opacity",
        "the M5 photo is itself a raster image; drawn through a radial soft-mask layer, SkPDF emits it as one 288 dpi image with an SMask",
    ),
];
const FRAME_DT: Duration = Duration::from_millis(16);

fn paper_ops(paper: Paper) -> &'static str {
    match paper {
        Paper::Letter => REFERENCE_OPS_LETTER,
        Paper::A4 => REFERENCE_OPS_A4,
    }
}

/// Every file the suite produces, in the order they are saved.
pub struct Exports {
    pub files: Vec<(String, Vec<u8>)>,
    /// (what, paper, dpi or 0 for PDF, ms, ops text) per export.
    pub runs: Vec<ExportRun>,
}

pub struct ExportRun {
    pub name: String,
    pub paper: Paper,
    pub dpi: Option<f64>,
    pub ms: f64,
    pub ops: String,
    pub bytes: usize,
}

/// Render every export: per paper the page PDF, the overlay PDF and the
/// PNGs, the 144 dpi preview capture, and the page's ops text.
pub fn exports(book: &FontBook) -> Result<Exports, String> {
    let mut files = Vec::new();
    let mut runs = Vec::new();
    for paper in Paper::ALL {
        let p = page(paper, book)?;
        let n = paper.name();
        let mut add = |name: String, dpi: Option<f64>, f: &dyn Fn() -> Result<Export, String>| {
            let t = Instant::now();
            let e = f()?;
            let ms = t.elapsed().as_secs_f64() * 1e3;
            runs.push(ExportRun {
                name: name.clone(),
                paper,
                dpi,
                ms,
                ops: ops_text(&e.ops),
                bytes: e.bytes.len(),
            });
            files.push((name, e.bytes));
            Ok::<_, String>(())
        };
        add(format!("m9-{n}.pdf"), None, &|| page_pdf(&p, book))?;
        add(format!("m9-overlay-{n}.pdf"), None, &|| {
            overlay_pdf(&p, book)
        })?;
        let dpis: &[f64] = match paper {
            Paper::Letter => &LETTER_DPIS,
            Paper::A4 => &A4_DPIS,
        };
        for &dpi in dpis {
            add(format!("m9-{n}-{dpi}dpi.png"), Some(dpi), &|| {
                page_png(&p, dpi, book)
            })?;
        }
        files.push((format!("m9-page-ops-{n}.txt"), page_ops(&p).into_bytes()));
    }
    let mut preview = preview_capture(book, Paper::Letter)?;
    files.push(("m9-preview.png".into(), preview.encode_png()?));
    Ok(Exports { files, runs })
}

/// The print preview of the Letter page at 100%, rendered as a window
/// would at [PREVIEW_DEVICE_SCALE].
pub struct PreviewCapture {
    surface: RasterSurface,
    pub transform: Transform,
    pub ops: Vec<Op>,
}

impl PreviewCapture {
    fn encode_png(&mut self) -> Result<Vec<u8>, String> {
        self.surface
            .encode_png()
            .ok_or_else(|| "PNG encoding failed".into())
    }
}

fn preview_capture(book: &FontBook, paper: Paper) -> Result<PreviewCapture, String> {
    let p = page(paper, book)?;
    let pv = PrintPreview::new(PREVIEW_VIEW, book).map_err(|e| e.to_string())?;
    let v = PREVIEW_VIEW;
    let mut surface = RasterSurface::new(
        (v.2 * PREVIEW_DEVICE_SCALE) as u32,
        (v.3 * PREVIEW_DEVICE_SCALE) as u32,
        PREVIEW_DEVICE_SCALE,
    )
    .ok_or("preview surface")?;
    let mut rec = Surface::default();
    {
        let mut painter = surface.painter(book);
        let mut r = rec.painter();
        pv.render(&p, &mut Tee(&mut painter, &mut r));
    }
    let errors = surface.take_errors();
    ensure!(errors.is_empty(), "preview paint errors: {errors:?}");
    Ok(PreviewCapture {
        surface,
        transform: pv.transform(p.size()),
        ops: rec.ops,
    })
}

/// Find `needle` as a contiguous run of lines in `hay`.
fn contains_lines(hay: &str, needle: &str) -> bool {
    !needle.is_empty() && hay.contains(needle)
}

/// Every export of each paper sent exactly the committed drawing.
fn same_drawing(book: &FontBook, ex: &Exports) -> Result<Value, String> {
    let mut checked = Vec::new();
    for paper in Paper::ALL {
        let want = paper_ops(paper);
        let p = page(paper, book)?;
        let got = page_ops(&p);
        ensure!(
            got == want,
            "{} page ops differ from assets/reference/m9-page-ops-{}.txt (first difference at line {})",
            paper.name(),
            paper.name(),
            first_diff(&got, want)
        );
        for r in ex
            .runs
            .iter()
            .filter(|r| r.paper == paper && !r.name.contains("overlay"))
        {
            ensure!(
                r.ops == want,
                "{} drew something else than the reference (line {})",
                r.name,
                first_diff(&r.ops, want)
            );
            checked.push(r.name.clone());
        }
    }
    // The layout is the same on both papers: only the origin moves.
    let l = page(Paper::Letter, book)?;
    let a = page(Paper::A4, book)?;
    ensure!(
        l.geometry() == a.geometry(),
        "the layout changes with the paper"
    );
    Ok(json!({
        "reference_lines": [REFERENCE_OPS_LETTER.lines().count(), REFERENCE_OPS_A4.lines().count()],
        "digests": [fnv(REFERENCE_OPS_LETTER), fnv(REFERENCE_OPS_A4)],
        "exports_equal_reference": checked,
        "layout_same_on_both_papers": true,
    }))
}

fn first_diff(a: &str, b: &str) -> usize {
    a.lines()
        .zip(b.lines())
        .position(|(x, y)| x != y)
        .unwrap_or_else(|| a.lines().count().min(b.lines().count()))
        + 1
}

/// FNV-1a 64 of a text, as hex: a short digest for the report.
pub fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// What a reopened PDF holds.
#[derive(Debug)]
pub struct PdfFacts {
    pub pages: usize,
    pub media_box: [f64; 4],
    /// (base font name, kind) for every font: kind is `embedded-subset`
    /// (Type0/CID with FontFile2/3), `type3-outlines` (glyph procedures).
    pub fonts: Vec<(String, String)>,
    /// (width, height, has soft mask) per image XObject (soft masks
    /// themselves are not counted).
    pub images: Vec<(i64, i64, bool)>,
}

fn name(o: &lopdf::Object) -> Option<String> {
    match o {
        lopdf::Object::Name(n) => Some(String::from_utf8_lossy(n).into_owned()),
        _ => None,
    }
}

/// Reopen a PDF with an independent reader (lopdf) and describe it.
pub fn reopen(bytes: &[u8]) -> Result<PdfFacts, String> {
    use lopdf::{Document, Object};
    let doc = Document::load_mem(bytes).map_err(|e| format!("the PDF does not reopen: {e}"))?;
    let pages = doc.get_pages();
    let first = *pages.values().next().ok_or("the PDF has no page")?;
    let page = doc
        .get_object(first)
        .and_then(Object::as_dict)
        .map_err(|e| format!("page: {e}"))?;
    let mb = page
        .get_deref(b"MediaBox", &doc)
        .and_then(Object::as_array)
        .map_err(|e| format!("MediaBox: {e}"))?;
    ensure!(mb.len() == 4, "MediaBox has {} numbers", mb.len());
    let mut media_box = [0.; 4];
    for (i, v) in mb.iter().enumerate() {
        media_box[i] = doc
            .dereference(v)
            .and_then(|(_, o)| o.as_float_f64())
            .map_err(|e| format!("MediaBox: {e}"))?;
    }
    let deref = |o: &Object| doc.dereference(o).map(|(_, o)| o.clone()).ok();
    let mut fonts = Vec::new();
    let mut images = Vec::new();
    let mut masks = Vec::new();
    for obj in doc.objects.values() {
        let dict = match obj {
            Object::Dictionary(d) => d,
            Object::Stream(s) => &s.dict,
            _ => continue,
        };
        let ty = dict.get(b"Type").ok().and_then(name);
        let sub = dict.get(b"Subtype").ok().and_then(name);
        if ty.as_deref() == Some("Font") {
            let base = dict
                .get(b"BaseFont")
                .ok()
                .and_then(name)
                .unwrap_or_else(|| "(unnamed)".into());
            let kind = match sub.as_deref() {
                Some("Type0") => {
                    let desc = dict
                        .get(b"DescendantFonts")
                        .ok()
                        .and_then(deref)
                        .and_then(|a| a.as_array().ok().and_then(|a| a.first().cloned()))
                        .and_then(|f| deref(&f))
                        .and_then(|f| f.as_dict().ok().cloned())
                        .and_then(|f| f.get(b"FontDescriptor").ok().and_then(deref))
                        .and_then(|d| d.as_dict().ok().cloned());
                    let embedded = desc.is_some_and(|d| {
                        d.has(b"FontFile2") || d.has(b"FontFile3") || d.has(b"FontFile")
                    });
                    let subset = base.len() > 7 && base.as_bytes()[6] == b'+';
                    match (embedded, subset) {
                        (true, true) => "embedded-subset",
                        (true, false) => "embedded",
                        _ => "not-embedded",
                    }
                }
                Some("Type3") => {
                    if dict.has(b"CharProcs") {
                        "type3-outlines"
                    } else {
                        "type3-empty"
                    }
                }
                Some("CIDFontType2" | "CIDFontType0") => continue,
                _ => {
                    let embedded = dict
                        .get(b"FontDescriptor")
                        .ok()
                        .and_then(deref)
                        .and_then(|d| d.as_dict().ok().cloned())
                        .is_some_and(|d| {
                            d.has(b"FontFile2") || d.has(b"FontFile3") || d.has(b"FontFile")
                        });
                    if embedded {
                        "embedded"
                    } else {
                        "not-embedded"
                    }
                }
            };
            fonts.push((base, kind.to_owned()));
        }
        if sub.as_deref() == Some("Image") {
            let num = |k: &[u8]| dict.get(k).ok().and_then(|o| o.as_i64().ok()).unwrap_or(0);
            if let Ok(Object::Reference(m)) = dict.get(b"SMask") {
                masks.push(*m);
            }
            images.push((num(b"Width"), num(b"Height"), dict.has(b"SMask")));
        }
    }
    // Soft masks are images too; count only the images that carry them
    // or stand alone.
    let mask_count = masks.len();
    let mut seen_masks = 0;
    for (id, obj) in &doc.objects {
        if masks.contains(id) {
            if let Object::Stream(s) = obj {
                let w = s
                    .dict
                    .get(b"Width")
                    .ok()
                    .and_then(|o| o.as_i64().ok())
                    .unwrap_or(0);
                let h = s
                    .dict
                    .get(b"Height")
                    .ok()
                    .and_then(|o| o.as_i64().ok())
                    .unwrap_or(0);
                if let Some(i) = images
                    .iter()
                    .position(|&(iw, ih, m)| iw == w && ih == h && !m)
                {
                    images.remove(i);
                    seen_masks += 1;
                }
            }
        }
    }
    ensure!(
        seen_masks == mask_count,
        "{mask_count} soft masks referenced, {seen_masks} found"
    );
    fonts.sort();
    Ok(PdfFacts {
        pages: pages.len(),
        media_box,
        fonts,
        images,
    })
}

fn pdf_checks(ex: &Exports) -> Result<Value, String> {
    let mut out = serde_json::Map::new();
    for paper in Paper::ALL {
        let size = paper.size();
        for (file, images_expected) in [
            (format!("m9-{}.pdf", paper.name()), RASTER_REGIONS.len()),
            (format!("m9-overlay-{}.pdf", paper.name()), 0),
        ] {
            let bytes = &ex
                .files
                .iter()
                .find(|(n, _)| *n == file)
                .ok_or_else(|| format!("{file} was not exported"))?
                .1;
            let f = reopen(bytes)?;
            ensure!(f.pages == 1, "{file}: {} pages", f.pages);
            let want = [0., 0., size.width, size.height];
            ensure!(
                f.media_box
                    .iter()
                    .zip(want)
                    .all(|(a, b)| (a - b).abs() <= MEDIA_BOX_TOL_PT),
                "{file}: MediaBox {:?}, want {want:?} points ± {MEDIA_BOX_TOL_PT}",
                f.media_box
            );
            ensure!(!f.fonts.is_empty(), "{file}: no fonts");
            for (font, kind) in &f.fonts {
                ensure!(
                    kind == "embedded-subset" || kind == "type3-outlines",
                    "{file}: font {font} is {kind}"
                );
            }
            ensure!(
                f.images.len() == images_expected,
                "{file}: {} raster images ({:?}), expected {images_expected}",
                f.images.len(),
                f.images
            );
            out.insert(
                file,
                json!({
                    "bytes": bytes.len(),
                    "pages": f.pages,
                    "media_box_pt": f.media_box,
                    "media_box_mm": [f.media_box[2] * 25.4 / 72., f.media_box[3] * 25.4 / 72.],
                    "fonts": f.fonts.iter().map(|(n, k)| json!([n, k])).collect::<Vec<_>>(),
                    "images": f.images.iter().map(|&(w, h, m)| json!({"px": [w, h], "soft_mask": m})).collect::<Vec<_>>(),
                }),
            );
        }
    }
    Ok(Value::Object(out))
}

/// The centres of the dark columns in pixel row `y` (darkness-weighted).
fn dark_runs(px: &Pixels, y: u32, threshold: u8) -> Vec<f64> {
    let mut out = Vec::new();
    let (mut sum, mut wsum) = (0., 0.);
    for x in 0..px.width {
        let [r, g, b, _] = px.get(x, y);
        let d = 255 - r.min(g).min(b);
        if d > threshold {
            let w = f64::from(d);
            sum += w * (f64::from(x) + 0.5);
            wsum += w;
        } else if wsum > 0. {
            out.push(sum / wsum);
            (sum, wsum) = (0., 0.);
        }
    }
    if wsum > 0. {
        out.push(sum / wsum);
    }
    out
}

/// Measure the 100 mm rule in a page raster at `dpi`: the centimetre
/// ticks are the only marks in a row 6.5 pt above the rule.
pub fn measure_rule(px: &Pixels, dpi: f64, origin: Point, g: &Geometry) -> Result<Value, String> {
    let s = dpi / 72.;
    let y = ((origin.1 + g.rule.0 .1 - 6.5) * s).floor() as u32;
    let left = (origin.0 + g.rule.0 .0 - 3.) * s;
    let right = (origin.0 + g.rule.1 .0 + 3.) * s;
    let ticks: Vec<f64> = dark_runs(px, y, 12)
        .into_iter()
        .filter(|&x| x >= left && x <= right)
        .collect();
    ensure!(
        ticks.len() == 11,
        "{dpi} dpi: {} centimetre ticks found in row {y}, expected 11",
        ticks.len()
    );
    let measured = ticks[10] - ticks[0];
    let want = RULE_MM / 25.4 * dpi;
    ensure!(
        (measured - want).abs() <= RULE_TOL_PX,
        "{dpi} dpi: the rule is {measured:.2} px, expected {want:.2} ± {RULE_TOL_PX}"
    );
    let pitch: Vec<f64> = ticks.windows(2).map(|w| w[1] - w[0]).collect();
    Ok(json!({
        "dpi": dpi,
        "measured_px": measured,
        "expected_px": want,
        "measured_mm": measured / dpi * 25.4,
        "tick_pitch_px": [pitch.iter().cloned().fold(f64::INFINITY, f64::min), pitch.iter().cloned().fold(0., f64::max)],
    }))
}

fn png_checks(book: &FontBook, ex: &Exports) -> Result<Value, String> {
    let mut out = Vec::new();
    for r in ex.runs.iter().filter(|r| r.dpi.is_some()) {
        let dpi = r.dpi.unwrap_or(72.);
        let bytes = &ex
            .files
            .iter()
            .find(|(n, _)| *n == r.name)
            .ok_or("missing PNG")?
            .1;
        let px = decode_image(bytes).ok_or_else(|| format!("{} does not reopen", r.name))?;
        let want = r.paper.size().pixels_at(dpi).ok_or("bad dpi")?;
        ensure!(
            (px.width, px.height) == want,
            "{}: {}x{} px, expected {want:?}",
            r.name,
            px.width,
            px.height
        );
        let stated = png_dpi(bytes).ok_or_else(|| format!("{}: no pHYs", r.name))?;
        ensure!(
            (stated.0 - dpi).abs() < 0.05 && (stated.1 - dpi).abs() < 0.05,
            "{}: states {stated:?} dpi",
            r.name
        );
        let p = page(r.paper, book)?;
        let rule = measure_rule(&px, dpi, p.origin(), p.geometry())?;
        out.push(json!({
            "file": r.name,
            "px": [px.width, px.height],
            "dpi_stated": stated.0,
            "physical_mm": [f64::from(px.width) / dpi * 25.4, f64::from(px.height) / dpi * 25.4],
            "rule": rule,
        }));
    }
    Ok(Value::Array(out))
}

fn compare(
    a: &Pixels,
    b: &Pixels,
    ox: u32,
    oy: u32,
    tol: Tolerance,
    skip: &dyn Fn(u32, u32) -> bool,
) -> Result<Value, String> {
    let (mut sum, mut strong, mut max, mut n) = (0u64, 0usize, 0u8, 0usize);
    for y in 0..b.height {
        for x in 0..b.width {
            if skip(x, y) {
                continue;
            }
            n += 1;
            let p = a.get(x + ox, y + oy);
            let q = b.get(x, y);
            let mut m = 0;
            for c in 0..4 {
                let d = p[c].abs_diff(q[c]);
                sum += u64::from(d);
                m = m.max(d);
            }
            max = max.max(m);
            strong += usize::from(m > tol.strong);
        }
    }
    let mean = sum as f64 / (4 * n) as f64;
    let share = strong as f64 / n as f64;
    ensure!(
        mean <= tol.mean && share <= tol.strong_share,
        "mean |Δ| {mean:.3} (limit {}), {strong} pixels over {} ({:.4}%, limit {}%), max {max}",
        tol.mean,
        tol.strong,
        share * 100.,
        tol.strong_share * 100.
    );
    Ok(json!({
        "size": [b.width, b.height],
        "pixels_compared": n,
        "mean_abs_diff": mean,
        "strong_pixels": strong,
        "max_channel_diff": max,
        "tolerance": {"mean": tol.mean, "strong": tol.strong, "strong_share": tol.strong_share},
    }))
}

/// The screen preview at 100% against the 144 dpi PNG, pixel for pixel,
/// and its drawing against the reference.
fn screen_vs_png(book: &FontBook, ex: &Exports) -> Result<Value, String> {
    let mut cap = preview_capture(book, Paper::Letter)?;
    ensure!(
        contains_lines(&ops_text(&cap.ops), REFERENCE_OPS_LETTER),
        "the preview did not draw the reference page"
    );
    let t = cap.transform;
    let ox = t.offset.0 * PREVIEW_DEVICE_SCALE;
    let oy = t.offset.1 * PREVIEW_DEVICE_SCALE;
    ensure!(
        (t.scale * PREVIEW_DEVICE_SCALE - 2.).abs() < 1e-12 && ox.fract() == 0. && oy.fract() == 0.,
        "the preview page is not on whole pixels at 144 dpi ({ox}, {oy})"
    );
    let png = &ex
        .files
        .iter()
        .find(|(n, _)| n == "m9-letter-144dpi.png")
        .ok_or("no 144 dpi PNG")?
        .1;
    let want = decode_image(png).ok_or("PNG does not reopen")?;
    let got = cap.surface.pixels();
    // The preview's dashed margin guides are screen-only chrome: skip a
    // band of GUIDE_BAND_PX around each.
    let o = page(Paper::Letter, book)?.origin();
    let s = 2.;
    let (x0, x1) = (o.0 * s, (o.0 + CONTENT.0) * s);
    let (y0, y1) = (o.1 * s, (o.1 + CONTENT.1) * s);
    let near = |v: u32, at: f64| (f64::from(v) + 0.5 - at).abs() <= GUIDE_BAND_PX;
    let skip = |x: u32, y: u32| near(x, x0) || near(x, x1) || near(y, y0) || near(y, y1);
    let mut v = compare(&got, &want, ox as u32, oy as u32, SCREEN_TOL, &skip)
        .map_err(|e| format!("preview vs 144 dpi PNG: {e}"))?;
    v["page_origin_px"] = json!([ox, oy]);
    v["skipped"] = json!(format!(
        "{GUIDE_BAND_PX} px either side of the 4 margin guides (preview-only)"
    ));
    Ok(v)
}

fn chart(book: &FontBook) -> Result<FixtureChart, String> {
    let mut c = FixtureChart::new(&ChartConfig::bundled(IPAD_PORTRAIT.1, 16.), book)
        .map_err(|e| e.to_string())?;
    c.set_text_measure(std::rc::Rc::new(book.clone()));
    c.set_view(Rect(0., 0., IPAD_PORTRAIT.1, 1024.));
    Ok(c)
}

fn settle(c: &mut FixtureChart, now: &mut Duration) -> Result<u32, String> {
    let mut n = 0;
    while c.animating() {
        ensure!(n < 400, "the chart did not come to rest");
        *now += FRAME_DT;
        dispatch(c, Event::Frame, *now);
        n += 1;
    }
    Ok(n)
}

fn record(c: &FixtureChart) -> Vec<Op> {
    let mut s = Surface::default();
    c.render(&mut s.painter());
    s.ops
}

const COMMAND: Modifiers = Modifiers {
    shift: false,
    alt: false,
    command: true,
};

/// The chart's page card and its print preview: key 9 eases to the card,
/// whose block draws the reference page under the card matrix; Ctrl/Cmd+P
/// opens the preview, which draws the same page at physical scale and
/// zooms about the anchor; A changes the paper, Escape closes; no frames
/// are asked for while idle.
fn screen_flows(book: &FontBook) -> Result<Value, String> {
    let mut c = chart(book)?;
    let mut now = Duration::from_secs(1);
    let r = dispatch(&mut c, Event::Key("9"), now);
    ensure!(r.handled, "9 was not handled");
    let frames = settle(&mut c, &mut now)?;
    let card = c.page_bounds();
    ensure!(
        c.viewport().transform().scale == 1. && c.page_shown(),
        "the page card is not shown at 100%"
    );
    let ops = record(&c);
    let blocks = top_level_blocks(&ops);
    let page_block = blocks
        .iter()
        .find(|b| contains_lines(&ops_text(&ops[b.start..b.end]), REFERENCE_OPS_LETTER))
        .ok_or("the screen did not draw the reference page")?;
    ensure!(
        matches!(ops[page_block.start + 2], Op::Concat(_)),
        "the page block is not under the card matrix"
    );
    // The chart's own block stays last (M0 parity).
    ensure!(
        blocks.last() != Some(page_block),
        "the page block is the last block"
    );
    let mut requested = 0u32;
    let mut step = |c: &mut FixtureChart, now: &mut Duration, e: Event<'_>| -> Reply {
        *now += FRAME_DT;
        let r = dispatch(c, e, *now);
        requested += u32::from(r.next_frame);
        r
    };
    // Open the preview.
    let r = step(
        &mut c,
        &mut now,
        Event::ModifiedKey {
            key: "p",
            modifiers: COMMAND,
        },
    );
    ensure!(r.handled && r.redraw, "Ctrl/Cmd+P did not open the preview");
    let pv = c.preview().ok_or("the preview is not open")?;
    ensure!(pv.zoom == 1., "the preview did not open at actual size");
    let units_per_mm = PREVIEW_UNITS_PER_POINT * mm(1.);
    let t0 = pv.transform(PageSize::LETTER);
    let pops = ops_text(&record(&c));
    ensure!(
        contains_lines(&pops, REFERENCE_OPS_LETTER),
        "the preview did not draw the reference page"
    );
    // A pinch about a point keeps it under the fingers.
    let anchor = Point(300., 400.);
    let at = t0.to_page(anchor);
    let r = step(
        &mut c,
        &mut now,
        Event::Zoom {
            anchor,
            factor: 1.5,
        },
    );
    ensure!(r.handled && r.redraw, "the preview did not zoom");
    let pv = c.preview().ok_or("the preview closed")?;
    let back = pv.transform(PageSize::LETTER).to_view(at);
    ensure!(
        (back.0 - anchor.0).abs() < 1e-9 && (back.1 - anchor.1).abs() < 1e-9,
        "the pinch anchor moved to {back:?}"
    );
    // Keyboard zoom steps and back to actual size.
    step(&mut c, &mut now, Event::Key("+"));
    let z = c.preview().map_or(0., |p| p.zoom);
    ensure!((z - 1.5 * 1.25).abs() < 1e-12, "+ zoomed to {z}");
    step(&mut c, &mut now, Event::Key("-"));
    step(&mut c, &mut now, Event::Key("0"));
    ensure!(
        c.preview().is_some_and(|p| p.zoom == 1.),
        "0 did not return to actual size"
    );
    // Pan, pointers do not ink, the paper changes.
    step(
        &mut c,
        &mut now,
        Event::Pan {
            delta: Point(0., -200.),
        },
    );
    let strokes = c.ink().strokes().len();
    let mut s = stavro_application::PointerSample::new(
        stavro_application::PointerId(9),
        stavro_application::PointerKind::Pen,
        stavro_application::PointerPhase::Down,
        Point(400., 400.),
    );
    step(&mut c, &mut now, Event::Pointer(s));
    s.phase = stavro_application::PointerPhase::Up;
    step(&mut c, &mut now, Event::Pointer(s));
    ensure!(
        c.ink().strokes().len() == strokes,
        "a pen in the preview inked the chart"
    );
    step(&mut c, &mut now, Event::Key("a"));
    ensure!(
        c.page().map(|p| p.paper()) == Some(Paper::A4),
        "A did not change the paper"
    );
    ensure!(
        contains_lines(&ops_text(&record(&c)), REFERENCE_OPS_A4),
        "the preview did not draw the A4 reference page"
    );
    step(&mut c, &mut now, Event::Key("a"));
    let r = step(&mut c, &mut now, Event::Key("Escape"));
    ensure!(
        r.redraw && c.preview().is_none(),
        "Escape did not close the preview"
    );
    // Ctrl/Cmd+P twice opens and closes.
    step(
        &mut c,
        &mut now,
        Event::ModifiedKey {
            key: "p",
            modifiers: COMMAND,
        },
    );
    step(
        &mut c,
        &mut now,
        Event::ModifiedKey {
            key: "p",
            modifiers: COMMAND,
        },
    );
    ensure!(
        c.preview().is_none(),
        "Ctrl/Cmd+P did not close the preview"
    );
    ensure!(requested == 0, "preview input asked for {requested} frames");
    let end = now;
    while now < end + Duration::from_secs(2) {
        now += FRAME_DT;
        requested += u32::from(dispatch(&mut c, Event::Frame, now).next_frame);
    }
    ensure!(
        requested == 0 && !c.animating(),
        "{requested} frames requested while idle"
    );
    Ok(json!({
        "card": [card.0, card.1, card.2, card.3],
        "ease_frames": frames,
        "preview_view_units_per_mm_at_100": units_per_mm,
        "pinch_anchor_error": 0,
        "frames_requested_idle_2s": 0,
    }))
}

/// The geometry the hands-on overlay compares, reported in page points
/// and millimetres (Letter).
fn geometry_report(book: &FontBook) -> Result<Value, String> {
    let p = page(Paper::Letter, book)?;
    let g = p.geometry();
    let o = p.origin();
    let at = |x: f64, y: f64| json!([o.0 + x, o.1 + y]);
    let s = &g.staff;
    // The stems join at the anchors: the quarter's stem's right edge
    // and the half's left edge.
    Ok(json!({
        "content_pt": [CONTENT.0, CONTENT.1],
        "origin_pt": [o.0, o.1],
        "rule_pt": [at(g.rule.0 .0, g.rule.0 .1), at(g.rule.1 .0, g.rule.1 .1)],
        "rule_length_pt": g.rule.1 .0 - g.rule.0 .0,
        "rule_length_mm": (g.rule.1 .0 - g.rule.0 .0) * 25.4 / 72.,
        "chord_anchors": g.anchors.iter().map(|a| json!({"chord": a.name, "x_pt": o.0 + a.x, "chord_baseline_pt": o.1 + a.chord_baseline, "text_baseline_pt": o.1 + a.text_baseline})).collect::<Vec<_>>(),
        "verse_lines": g.verse_lines.iter().map(|l| json!({"range": [l.range.start, l.range.end], "baseline_pt": o.1 + l.baseline, "width_pt": l.right - l.left})).collect::<Vec<_>>(),
        "paragraph_lines": g.paragraph_lines.iter().map(|l| json!({"range": [l.range.start, l.range.end], "baseline_pt": o.1 + l.baseline, "width_pt": l.right - l.left})).collect::<Vec<_>>(),
        "stems_pt": s.stems.iter().map(|r| json!([o.0 + r.0, o.1 + r.1, r.2, r.3])).collect::<Vec<_>>(),
        "noteheads_pt": s.heads.iter().map(|h| at(h.0, h.1)).collect::<Vec<_>>(),
        "ink_strokes": g.ink.iter().map(|(k, pts)| json!({"kind": format!("{k:?}"), "points": pts.len()})).collect::<Vec<_>>(),
    }))
}

fn reference(book: &FontBook) -> Result<Value, String> {
    let want = decode_image(REFERENCE_PNG).ok_or("the reference PNG does not decode")?;
    let p = page(Paper::Letter, book)?;
    let png = page_png(&p, 72., book)?;
    let got = decode_image(&png.bytes).ok_or("PNG does not reopen")?;
    ensure!(
        (want.width, want.height) == (got.width, got.height),
        "reference is {}x{}, render is {}x{}",
        want.width,
        want.height,
        got.width,
        got.height
    );
    compare(&got, &want, 0, 0, REFERENCE_TOL, &|_, _| false)
        .map_err(|e| format!("page vs reference: {e}"))
}

/// The page as the reference capture (Letter, 72 dpi).
pub fn reference_png(book: &FontBook) -> Result<Vec<u8>, String> {
    Ok(page_png(&page(Paper::Letter, book)?, 72., book)?.bytes)
}

fn timings(ex: &Exports) -> Value {
    Value::Array(
        ex.runs
            .iter()
            .map(|r| json!({"file": r.name, "ms": r.ms, "bytes": r.bytes}))
            .collect(),
    )
}

/// Run every check on the exports; the report carries `"pass": true`.
pub fn run(book: &FontBook, ex: &Exports) -> Result<Value, String> {
    Ok(json!({
        "schema": 1,
        "drawing": same_drawing(book, ex)?,
        "pdf": pdf_checks(ex)?,
        "png": png_checks(book, ex)?,
        "screen_vs_png_144": screen_vs_png(book, ex)?,
        "screen": screen_flows(book)?,
        "geometry": geometry_report(book)?,
        "rasterized_regions": RASTER_REGIONS.iter().map(|(r, why)| json!({"region": r, "why": why})).collect::<Vec<_>>(),
        "export_ms": timings(ex),
        "reference": reference(book)?,
        "pass": true,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use stavro_graphics_skia::fonts::bundled;

    #[test]
    fn m9_acceptance_passes() {
        let book = bundled::book().unwrap();
        let ex = exports(&book).unwrap();
        let v = run(&book, &ex).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(v["pass"], true);
    }
}
