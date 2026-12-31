//! A caret over a retained document on the CPU (B01 to B04 and B06). The same
//! checks run on GL in the demo's example `caret_gpu`.
#![forbid(unsafe_code)]

#[allow(dead_code)] // the sliding page needs more of it
mod fixture;

use fixture::{Cpu, TOGGLES};

/// The numbers of a warm blink, and those of the control without the image.
#[test]
fn b01_a_warm_blink_leaves_the_document_alone() {
    for (scale, repainted) in [(1., 72), (1.25, 120), (2., 184)] {
        let [warm, control] = fixture::b01(|| Cpu::new(scale));
        println!("scale {scale}\nwarm {warm:#?}\ncontrol {control:#?}");
        let f = warm.frame;
        assert_eq!(f.replays, TOGGLES);
        assert_eq!((f.shapes, f.images), (TOGGLES / 2, TOGGLES));
        assert_eq!(f.repainted_pixels, repainted * TOGGLES);
        assert_eq!(f.presented_pixels, f.repainted_pixels);
        assert!(f.damage_pixels < f.repainted_pixels);
        // The page's image is drawn only where the frame is repainted.
        assert_eq!(f.composited_pixels, f.repainted_pixels);
        assert_eq!(warm.document, Default::default());
        let c = warm.cache;
        assert_eq!((c.hits, c.misses, c.evictions), (TOGGLES + 2, 1, 0));
        assert!(control.frame.glyph_runs >= TOGGLES);
    }
}

#[test]
fn b02_a_moved_caret_leaves_no_trail() {
    for scale in [1., 1.25, 1.5, 2.] {
        fixture::b02(|| Cpu::new(scale));
    }
}

#[test]
fn b03_an_edit_under_the_caret_shows_the_newest_text() {
    for scale in [1., 1.25, 2.] {
        fixture::b03(|| Cpu::new(scale), true);
    }
}

#[test]
fn b04_distant_places_change_in_one_frame() {
    for scale in [1., 1.25, 2.] {
        let [two, three] = fixture::b04(|| Cpu::new(scale));
        println!("scale {scale}: {two} and {three} pixels");
        let (w, h) = fixture::pixels(scale);
        // The third is joined to another, with the space between them.
        assert!(two * 2 < three && three < u64::from(w) * u64::from(h));
    }
}

#[test]
fn b06_a_stopped_timer_asks_for_no_frame() {
    fixture::b06(Cpu::new(1.));
}
