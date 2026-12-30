//! [Offscreen::render] draws what [Offscreen::paint] draws. Every other test
//! of this renderer uses the closure and needs no [View].
#![forbid(unsafe_code)]
mod common;

use common::*;
use stavro_graphics::{Image, Offscreen, Painter, Rect, View};
use stavro_graphics_skia::{image_pixels, OffscreenPool};

struct Card(LanguageAndMusic);

impl View for Card {
    fn render(&self, p: &mut dyn Painter) {
        self.0.render(p);
    }
}

#[test]
fn a_view_and_its_drawing_make_the_same_image() {
    let fonts = book();
    let card = Card(LanguageAndMusic::new(&fonts));
    let mut pool = OffscreenPool::new();
    let mut o = pool.raster(&fonts);
    let data = |image: &Image| image_pixels(image).unwrap().data;
    let viewed = o.render(&card, 420., 200., 1.25, None).unwrap();
    let mut draw = |p: &mut dyn Painter| card.0.render(p);
    let painted = o.paint(420., 200., 1.25, None, &mut draw).unwrap();
    assert_eq!(viewed.pixel_size(), painted.pixel_size());
    assert!(data(&viewed) == data(&painted));
    // Nothing drawn is a different image.
    let empty = o.paint(420., 200., 1.25, None, &mut |_| ()).unwrap();
    assert!(data(&viewed) != data(&empty));
    // `render` recycles as `paint` does. The recycled surface holds another
    // drawing first, so pixels that were left as they were would show.
    let expected = data(&viewed);
    drop((viewed, empty));
    let mut other = |p: &mut dyn Painter| p.fill(Rect(0., 0., 420., 200.), INK);
    let old = o
        .paint(420., 200., 1.25, Some(painted), &mut other)
        .unwrap();
    let again = o.render(&card, 420., 200., 1.25, Some(old)).unwrap();
    assert!(data(&again) == expected);
    let s = pool.stats();
    assert_eq!((s.surfaces_created, s.surfaces_reused), (3, 2));
}
