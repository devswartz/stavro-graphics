use stavro_drawing::{Fonts, Layers};
#[test]
fn fractional_translation() {
    let mut cache = Layers::default();
    let fonts = Fonts::default();
    let upload = [30, 1, 2, 1, 0, 0, 0, 0];
    let data = [0x000000ff, 0xffffffff, 0, 0, 0, 0, 0, 0];
    let paint = |x: i32| [36, 1, x as u32, 0, 2, 1, 255, 0];
    let b = cache
        .render(&[upload, data, paint(32)], &fonts, 3, 1, false)
        .unwrap();
    assert_eq!([b[0], b[4], b[8]], [128, 128, 255]);
    for (x, expected) in [(0, 255), (16, 191), (48, 64), (64, 0)] {
        assert_eq!(
            cache.render(&[paint(x)], &fonts, 3, 1, false).unwrap()[4],
            expected
        );
    }
    assert_eq!(
        cache.render(&[paint(-32)], &fonts, 3, 1, false).unwrap()[0],
        128
    );
}
