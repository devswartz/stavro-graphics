//! A document larger than its budget, in tiles, on the CPU: B05. The same
//! checks run on GL in the demo's example `caret_gpu`.
#![forbid(unsafe_code)]

mod checks;
#[path = "../caret/fixture.rs"]
#[allow(dead_code)] // the caret's own checks
mod fixture;

use fixture::Cpu;

#[test]
fn b05_a_blink_costs_nothing_again_after_eviction_and_loss() {
    for scale in [1., 1.25, 2.] {
        for rings in [false, true] {
            let (mut stage, mut compare) = (Cpu::new(scale), Cpu::new(scale));
            let [cold, evicted, lost] = checks::b05(&mut stage, &mut compare, (rings, 0), || ());
            println!("scale {scale}\ncold {cold:?}\nevicted {evicted:?}\nlost {lost:?}");
        }
    }
}

#[test]
fn a_budget_below_the_view_shows_in_the_counters() {
    for scale in [1., 1.25] {
        checks::too_small(&mut Cpu::new(scale), &mut Cpu::new(scale), 0);
    }
}
