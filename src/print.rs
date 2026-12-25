//! Physical page geometry for print surfaces (M9).
//!
//! Page coordinates are PDF points: 72 per inch, origin at the top left,
//! y down, the same units a [Painter](crate::Painter) draws in on a PDF page.
//! A raster export at `dpi` dots per inch maps one point to `dpi / 72`
//! pixels. These are plain numbers: no renderer, window or printer is
//! involved, and a view laid out in points renders the same geometry to a
//! screen, a print preview, a PNG and a PDF.

use crate::{Point, Rect};

/// Points per inch (PDF and PostScript).
pub const POINTS_PER_INCH: f64 = 72.;
/// Millimetres per inch.
pub const MM_PER_INCH: f64 = 25.4;

/// `v` millimetres in points.
pub const fn mm(v: f64) -> f64 {
    v * POINTS_PER_INCH / MM_PER_INCH
}

/// `v` inches in points.
pub const fn inches(v: f64) -> f64 {
    v * POINTS_PER_INCH
}

/// `v` points in device pixels at `dpi`.
pub fn points_to_pixels(v: f64, dpi: f64) -> f64 {
    v * dpi / POINTS_PER_INCH
}

/// A paper size in points, portrait unless built otherwise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSize {
    /// Width in points.
    pub width: f64,
    /// Height in points.
    pub height: f64,
}

impl PageSize {
    /// US Letter, 8.5 x 11 in (612 x 792 pt).
    pub const LETTER: PageSize = PageSize {
        width: inches(8.5),
        height: inches(11.),
    };
    /// ISO A4, 210 x 297 mm (about 595.28 x 841.89 pt).
    pub const A4: PageSize = PageSize {
        width: mm(210.),
        height: mm(297.),
    };

    /// The same paper turned sideways.
    pub fn landscape(self) -> PageSize {
        PageSize {
            width: self.height,
            height: self.width,
        }
    }

    /// The whole page as a rectangle in points.
    pub fn rect(self) -> Rect {
        Rect(0., 0., self.width, self.height)
    }

    /// The pixel size of a raster of this page at `dpi`, each side rounded
    /// to the nearest whole pixel (Letter at 300 dpi is 2550 x 3300; A4 at
    /// 144 dpi is 1191 x 1684). `None` for a non-positive or non-finite dpi
    /// or a size that does not fit in `u32`.
    pub fn pixels_at(self, dpi: f64) -> Option<(u32, u32)> {
        if !(dpi.is_finite() && dpi > 0.) {
            return None;
        }
        let side = |v: f64| {
            let px = points_to_pixels(v, dpi).round();
            (px >= 1. && px <= f64::from(u32::MAX)).then_some(px as u32)
        };
        Some((side(self.width)?, side(self.height)?))
    }
}

/// Space kept clear at each edge of a page, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Margins {
    /// Top margin in points.
    pub top: f64,
    /// Right margin in points.
    pub right: f64,
    /// Bottom margin in points.
    pub bottom: f64,
    /// Left margin in points.
    pub left: f64,
}

impl Margins {
    /// The same margin on every side.
    pub const fn uniform(v: f64) -> Margins {
        Margins {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }
}

/// A paper size and its margins: where a view may draw on a page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSetup {
    /// The paper size.
    pub size: PageSize,
    /// The margins kept clear at its edges.
    pub margins: Margins,
}

impl PageSetup {
    /// The printable content rectangle in page points. Width and height
    /// never go below zero.
    pub fn content(&self) -> Rect {
        let m = self.margins;
        Rect(
            m.left,
            m.top,
            (self.size.width - m.left - m.right).max(0.),
            (self.size.height - m.top - m.bottom).max(0.),
        )
    }

    /// A setup that places a `content` box of a fixed size centred on
    /// `size`: the same layout prints on Letter and A4, moved only. `None`
    /// when the box does not fit.
    pub fn centred(size: PageSize, content: (f64, f64)) -> Option<PageSetup> {
        let (w, h) = content;
        if !(w >= 0. && h >= 0. && w <= size.width && h <= size.height) {
            return None;
        }
        let (x, y) = ((size.width - w) / 2., (size.height - h) / 2.);
        Some(PageSetup {
            size,
            margins: Margins {
                top: y,
                right: x,
                bottom: y,
                left: x,
            },
        })
    }

    /// The content box's top-left corner on the page.
    pub fn origin(&self) -> Point {
        Point(self.margins.left, self.margins.top)
    }
}

/// Dots per metre for a raster at `dpi`, rounded (the PNG `pHYs` unit).
pub fn dots_per_metre(dpi: f64) -> u32 {
    (dpi / (MM_PER_INCH / 1000.)).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units() {
        assert_eq!(inches(1.), 72.);
        assert!((mm(25.4) - 72.).abs() < 1e-12);
        assert!((mm(100.) - 283.464_566_929_133_9).abs() < 1e-9);
        assert_eq!(points_to_pixels(72., 300.), 300.);
        assert_eq!(dots_per_metre(72.), 2835);
        assert_eq!(dots_per_metre(300.), 11811);
    }

    #[test]
    fn papers() {
        assert_eq!(
            PageSize::LETTER,
            PageSize {
                width: 612.,
                height: 792.
            }
        );
        assert!((PageSize::A4.width - 595.275_590_551_181).abs() < 1e-9);
        assert!((PageSize::A4.height - 841.889_763_779_527_6).abs() < 1e-9);
        assert_eq!(PageSize::LETTER.pixels_at(72.), Some((612, 792)));
        assert_eq!(PageSize::LETTER.pixels_at(144.), Some((1224, 1584)));
        assert_eq!(PageSize::LETTER.pixels_at(300.), Some((2550, 3300)));
        assert_eq!(PageSize::A4.pixels_at(144.), Some((1191, 1684)));
        assert_eq!(PageSize::A4.pixels_at(0.), None);
        assert_eq!(PageSize::A4.pixels_at(f64::NAN), None);
        assert_eq!(PageSize::LETTER.landscape().width, 792.);
    }

    #[test]
    fn setup() {
        let s = PageSetup {
            size: PageSize::LETTER,
            margins: Margins::uniform(36.),
        };
        assert_eq!(s.content(), Rect(36., 36., 540., 720.));
        let c = PageSetup::centred(PageSize::LETTER, (500., 700.)).unwrap();
        assert_eq!(c.origin(), Point(56., 46.));
        assert_eq!(c.content(), Rect(56., 46., 500., 700.));
        assert!(PageSetup::centred(PageSize::A4, (600., 10.)).is_none());
    }
}
