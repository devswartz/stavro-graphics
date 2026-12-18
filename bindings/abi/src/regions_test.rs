use super::*;
fn node(c: u32, op: u32, id: u32, arg: u32, x: f64, y: f64, w: f64, h: f64) -> f64 {
    sg_node(c, op, id, arg, x, y, w, h, 1.)
}
fn q(c: u32, op: u32) -> u32 {
    node(c, op, 0, 0, 0., 0., 0., 0.) as u32
}
fn frame(c: u32, x: u32, show: bool, format: u32) -> Vec<u8> {
    assert_eq!(sg_begin(c, 160, 90), 0);
    assert_eq!(sg_rect(c, 0., 0., 160., 90., 0xddeeffff), 0);
    if show {
        assert_eq!(sg_rect(c, x as f64 + 3., 23., 20., 18., 0x00000055), 0);
        assert_eq!(sg_rect(c, x as f64, 20., 20., 18., 0xff2200aa), 0);
    }
    assert_eq!(sg_rect(c, 22., 20., 80., 10., 0x00aa0077), 0);
    assert_eq!(sg_finish(c, format), 0);
    with(c, vec![], |c| c.output.clone())
}
#[test]
fn moving_overlay_restores_background_and_shadow() {
    let c = sg_create(1);
    let reference = sg_create(1);
    node(c, 1, 1, 0, 10., 20., 20., 18.);
    node(c, 26, 1, 3, 0., 0., 0., 0.);
    assert_eq!(frame(c, 10, true, 96), frame(reference, 10, true, 0));
    assert_eq!(q(c, 27), 14400);
    node(c, 21, 1, 0, 0., 0., 0., 0.);
    node(c, 1, 1, 0, 112., 20., 20., 18.);
    assert_eq!(node(c, 20, 1, 0, 0., 0., 0., 0.), 0.);
    assert_eq!(frame(c, 112, true, 96), frame(reference, 112, true, 0));
    assert_eq!(q(c, 28), 2);
    assert!(q(c, 27) < 2000);
    node(c, 23, 1, 1, 0., 0., 0., 0.);
    assert_eq!(frame(c, 112, false, 96), frame(reference, 112, false, 0));
    node(c, 23, 1, 0, 0., 0., 0., 0.);
    assert_eq!(frame(c, 112, true, 96), frame(reference, 112, true, 0));
    node(c, 24, 1, 0, 0., 0., 0., 0.);
    assert_eq!(frame(c, 112, false, 96), frame(reference, 112, false, 0));
    frame(c, 112, false, 96);
    assert_eq!(q(c, 27), 0);
    sg_destroy(reference);
    sg_destroy(c);
}
#[test]
fn nested_local_damage_and_recovery() {
    let c = sg_create(1);
    node(c, 1, 1, 0, 10., 10., 20., 20.);
    sg_node(c, 1, 2, 1, 5., 5., 20., 20., 2.);
    frame(c, 14, true, 97);
    assert_eq!(node(c, 22, 2, 0, 6., 6., 8., 8.), 1.);
    frame(c, 14, true, 97);
    assert_eq!(q(c, 27), 36);
    assert_eq!((q(c, 29), q(c, 30), q(c, 31), q(c, 32)), (54, 54, 60, 60));
    node(c, 3, 0, 7, 17., 17., 0., 0.);
    node(c, 23, 1, 1, 0., 0., 0., 0.);
    assert_eq!(q(c, 9), 0);
    assert_eq!(node(c, 2, 0, 0, 17., 17., 0., 0.), 0.);
    node(c, 24, 1, 0, 0., 0., 0., 0.);
    assert!(node(c, 20, 2, 0, 0., 0., 0., 0.).is_nan());
    sg_destroy(c);
}
#[test]
fn retained_updates_skip_identical_and_repair_diagnostics() {
    use crate::surface::*;
    let c = sg_create(1);
    assert_eq!(sg_surface_target(c, 3, 160, 90), 0);
    frame(c, 10, true, 0);
    assert_eq!(update::sg_surface_update(c, 2, 0), 0);
    assert_eq!(update::sg_surface_update(c, 2, 0), 0);
    assert_eq!(sg_surface_stat(c, 11), 0);
    assert_eq!(sg_surface_stat(c, 13), 1);
    frame(c, 13, true, 0);
    assert_eq!(update::sg_surface_update(c, 2, 1), 0);
    assert_eq!(update::sg_surface_update(c, 2, 0), 0);
    assert_eq!(sg_surface_blit(c, 2, 0, 0, 160, 90, 1), 0);
    let expected = with(c, vec![], |ctx| ctx.output.clone());
    assert_eq!(sg_surface_capture(c), 0);
    with(c, (), |ctx| assert_eq!(ctx.output, expected));
    assert_eq!(sg_surface_forget(c, 2), 0);
    sg_destroy(c);
}
