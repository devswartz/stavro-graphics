use stavro_drawing::{Fonts, Layers};
#[test]
fn textured_triangles() {
    let mut layers = Layers::default();
    let mut render = |ops: &[_]| layers.render(ops, &Fonts::default(), 2, 2, false);
    let upload = [30, 1, 2, 2, 0, 0, 0, 0];
    let data = [0xff0000ff, 0x00ff00ff, 0x0000ffff, 0x000000ff, 0, 0, 0, 0];
    let head = [38, 1, 2, 0, 0, 0, 0, 0];
    let v = |x, y| [x, y, 128 - x, y, 255, 255, 0, 0];
    let [a, b, c, d] = [v(0, 0), v(128, 0), v(128, 128), v(0, 128)];
    let mut mesh = [head, a, b, c, d, c, a];
    let pixels = render(&[upload, data, head, a, b, c, d, c, a]).unwrap();
    assert_eq!(
        pixels,
        [0, 255, 0, 255, 255, 0, 0, 255, 0, 0, 0, 255, 0, 0, 255, 255]
    );
    for p in &mut mesh[1..] {
        p[5] = 128;
    }
    assert_eq!(render(&mesh).unwrap()[0], 127);
    assert_eq!(
        render(&[[2, 64, 0, 64, 128, 0, 0, 0], head, a, b, c, d, c, a]).unwrap()[0],
        255
    );
    assert!(render(&mesh[..6]).is_err());
    for (field, value) in [(0, u32::MAX / 2), (2, 129), (4, 256), (5, 256), (7, 1)] {
        let mut bad = mesh;
        bad[1][field] = value;
        assert!(render(&bad).is_err());
    }
    assert!(render(&[[34, 1, 0, 0, 0, 0, 0, 0], head, a, b, c, d, c, a]).is_err());
    assert!(render(&mesh).is_ok());
}
