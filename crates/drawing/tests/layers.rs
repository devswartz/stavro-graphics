use stavro_drawing::{Fonts, Layers};
#[test]
fn offscreen_reuse_and_rollback() {
    let mut layers = Layers::default();
    let fonts = Fonts::default();
    let mut paint = |ops: &[[u32; 8]]| layers.render(ops, &fonts, 2, 1, false);
    let image = [30, 1, 2, 1, 0, 0, 0, 0];
    let data = [0xff0000ff, 0x0000ffff, 0, 0, 0, 0, 0, 0];
    let save = [31, 2, 2, 1, 1, 0, 0, 0];
    let show = [33, 2, 0, 0, 2, 1, 255, 0];
    let src = [33, 1, 0, 0, 2, 1, 255, 0];
    let expected = paint(&[image, data, src]).unwrap();
    assert_eq!(expected, [255, 0, 0, 255, 0, 0, 255, 255]);
    assert_eq!(paint(&[save, src, show]).unwrap(), expected);
    assert_eq!(paint(&[show]).unwrap(), expected);
    let drop = [34, 2, 0, 0, 0, 0, 0, 0];
    assert!(paint(&[drop, show]).is_err());
    assert_eq!(paint(&[show]).unwrap(), expected);
    assert_eq!(
        paint(&[[32, 1, 0, 1, 1, 0, 0, 0], [33, 2, 0, 0, 2, 1, 128, 0]]).unwrap(),
        [127, 127, 255, 255, 127, 127, 255, 255]
    );
    paint(&[drop]).unwrap();
    assert!(paint(&[show]).is_err());
}

#[test]
fn alpha_is_premultiplied_once_and_slots_are_local() {
    let mut cache = Layers::default();
    let f = Fonts::default();
    let show = [33, 1, 0, 0, 1, 1, 255, 0];
    let result = cache
        .render(
            &[
                [31, 1, 1, 1, 1, 1, 0, 0],
                [1, 0, 0, 64, 64, 0xff000080, 0, 0],
                show,
            ],
            &f,
            1,
            1,
            false,
        )
        .unwrap();
    assert_eq!(result, [255, 127, 127, 255]);
    assert!(Layers::default().render(&[show], &f, 1, 1, false).is_err());
    assert!(cache
        .render(&[[32, 0, 0, 2, 1, 0, 0, 0], show], &f, 1, 1, false)
        .is_err());
    assert!(cache
        .render(
            &[[31, 2, 1, 1, 1, 1, 0, 0], [34, 1, 0, 0, 0, 0, 0, 0]],
            &f,
            1,
            1,
            false
        )
        .is_err());
    assert!(cache.render(&[show], &f, 612, 792, true).is_err());
    assert_eq!(cache.render(&[show], &f, 1, 1, false).unwrap(), result);
}
