//! A retained page slides without being drawn again, on the CPU. The same
//! checks run on GL in the demo's example `caret_gpu`.
#![forbid(unsafe_code)]

mod checks;
#[path = "../caret/fixture.rs"]
#[allow(dead_code)] // the caret's own checks
mod fixture;

use fixture::Cpu;

#[test]
fn a_sliding_page_is_never_drawn_again() {
    for scale in [1., 1.25, 2.] {
        let [whole, part, control] = checks::slides(|| Cpu::new(scale));
        println!(
            "scale {scale}\nwhole {:?}\npart {:?}",
            whole.frame, part.frame
        );
        println!("control {:?}", control.frame);
        assert!(part.frame.repainted_pixels < whole.frame.repainted_pixels);
    }
}

#[test]
fn a_page_that_arrived_asks_for_no_frame() {
    checks::settles(|| Cpu::new(1.));
}

#[test]
fn a_page_slides_over_the_next_one_on_every_path() {
    for scale in [1., 1.25] {
        checks::paths(|| Cpu::new(scale));
    }
}
