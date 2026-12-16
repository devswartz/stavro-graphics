//! M7 backend tests: textured meshes on the CPU raster (the same
//! `draw_vertices` call runs on Ganesh GL in the web build). No window or GPU.
#![forbid(unsafe_code)]
mod common;

use common::*;
use stavro_graphics::{Image, Mesh, MeshError, Offscreen, Painter, Point, Rect, Rgba, View};
use stavro_graphics_skia::{OffscreenPool, PaintError, Pixels, RasterSurface};

const WHITE: Rgba = [255, 255, 255, 255];
const RED: Rgba = [200, 30, 30, 255];
const BLUE: Rgba = [30, 30, 200, 255];

fn draw(w: u32, h: u32, scale: f64, f: impl FnOnce(&mut dyn Painter)) -> (Pixels, Vec<PaintError>) {
    let fonts = book();
    let mut s = RasterSurface::new(w, h, scale).unwrap();
    s.clear(WHITE);
    f(&mut s.painter(&fonts));
    let errors = s.take_errors();
    (s.pixels(), errors)
}

fn near(a: Rgba, b: Rgba, tol: u8) -> bool {
    (0..4).all(|i| a[i].abs_diff(b[i]) <= tol)
}

/// Left half red, right half blue, 64 x 32 units.
struct Halves;

impl View for Halves {
    fn render(&self, p: &mut dyn Painter) {
        p.fill(Rect(0., 0., 32., 32.), RED);
        p.fill(Rect(32., 0., 32., 32.), BLUE);
    }
}

fn halves(scale: f64) -> Image {
    let fonts = book();
    let mut pool = OffscreenPool::new();
    pool.raster(&fonts)
        .render(&Halves, 64., 32., scale, None)
        .unwrap()
}

#[test]
fn an_identity_grid_matches_draw_image() {
    for scale in [1., 1.25, 2.] {
        let image = halves(scale);
        let dst = Rect(10., 10., 64., 32.);
        let (pw, ph) = ((90. * scale) as u32, (60. * scale) as u32);
        let (a, e1) = draw(pw, ph, scale, |p| {
            p.draw_image(&image, image.bounds(), dst, 1.)
        });
        let (b, e2) = draw(pw, ph, scale, |p| {
            p.draw_mesh(&image, &Mesh::grid(image.bounds(), dst, 8, 4), 1.)
        });
        assert!(e1.is_empty() && e2.is_empty(), "{e1:?} {e2:?}");
        let (w, h) = (a.width, a.height);
        let mut differ = 0;
        for y in 0..h {
            for x in 0..w {
                if !near(a.get(x, y), b.get(x, y), 2) {
                    differ += 1;
                }
            }
        }
        // Only the anti-aliased outline may differ (vertices are not
        // anti-aliased); the interior is pixel for pixel the same.
        let outline = 2 * (64. * scale + 32. * scale) as usize + 8;
        assert!(differ <= outline, "scale {scale}: {differ} pixels differ");
        let at = |x: f64, y: f64| ((x * scale) as u32, (y * scale) as u32);
        let (x, y) = at(20., 25.);
        assert_eq!(b.get(x, y), RED, "scale {scale}");
        let (x, y) = at(60., 25.);
        assert_eq!(b.get(x, y), BLUE, "scale {scale}");
    }
}

#[test]
fn mirrored_texcoords_flip_and_colours_shade() {
    let image = halves(1.);
    // Swap left and right texture coordinates: the back of a page.
    let mut m = Mesh::grid(image.bounds(), Rect(0., 0., 64., 32.), 1, 1);
    m.texcoords = vec![
        Point(64., 0.),
        Point(0., 0.),
        Point(64., 32.),
        Point(0., 32.),
    ];
    m.colors = Some(vec![[128, 128, 128, 255]; 4]);
    let (px, e) = draw(64, 32, 1., |p| p.draw_mesh(&image, &m, 1.));
    assert!(e.is_empty(), "{e:?}");
    // Blue on the left, shaded to half brightness.
    assert!(
        near(px.get(8, 16), [15, 15, 100, 255], 2),
        "{:?}",
        px.get(8, 16)
    );
    assert!(
        near(px.get(56, 16), [100, 15, 15, 255], 2),
        "{:?}",
        px.get(56, 16)
    );
    // Opacity fades the whole mesh over the white background.
    m.colors = None;
    let (px, _) = draw(64, 32, 1., |p| p.draw_mesh(&image, &m, 0.5));
    assert!(
        near(px.get(56, 16), [228, 143, 143, 255], 2),
        "{:?}",
        px.get(56, 16)
    );
}

#[test]
fn bad_meshes_and_foreign_images_are_reported_not_skipped() {
    let image = halves(1.);
    let foreign = Image::new(4, 4, 1., ());
    let good = Mesh::grid(image.bounds(), Rect(0., 0., 20., 20.), 2, 2);
    let mut bad = good.clone();
    bad.indices.push(0);
    let (px, e) = draw(20, 20, 1., |p| {
        p.draw_mesh(&foreign, &good, 1.);
        p.draw_mesh(&image, &bad, 1.);
        p.draw_mesh(&image, &good, f64::NAN);
    });
    assert_eq!(
        e,
        vec![
            PaintError::ForeignImage,
            PaintError::InvalidMesh(MeshError::NotTriangles),
            PaintError::NonFinite("mesh opacity"),
        ]
    );
    assert_eq!(px.get(5, 5), WHITE, "nothing drawn");
}

#[test]
fn meshes_print_to_pdf() {
    let fonts = book();
    let image = halves(2.);
    let mut out = Vec::new();
    {
        let mut doc = stavro_graphics_skia::PdfDocument::new(&mut out);
        {
            let mut page = doc.page(100., 60.);
            let mut p = page.painter(&fonts);
            p.draw_mesh(
                &image,
                &Mesh::grid(image.bounds(), Rect(10., 10., 64., 32.), 4, 2),
                1.,
            );
        }
        doc.finish().expect("no paint errors");
    }
    assert!(out.starts_with(b"%PDF"));
}
