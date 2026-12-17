use stavro_drawing::{render, Fonts};
#[test]
fn installed_vector_protocol() {
    let mut v = vec![
        [10, 64, 64, 65536, 0, 0, 0, 0],
        [12, 0, 0, 7 * 64, 7 * 64, 0, 0, 0],
        [10, 64, 64, 65536, 0, 0, 0, 0],
        [12, 0, 0, 4 * 64, 4 * 64, 0, 0, 0],
        [20, 0, 0, 6 * 64, 6 * 64, 0, 0, 0],
        [20, 64, 64, 2 * 64, 2 * 64, 0, 0, 0],
        [17, 1, 0, 0, 0, 255, 0, 0],
        [11, 0, 0, 0, 0, 0, 0, 0],
        [20, 0, 0, 64, 64, 0, 0, 0],
        [17, 0, 0, 0, 0, 255, 0, 0],
        [11, 0, 0, 0, 0, 0, 0, 0],
    ];
    let b = render(&v, &Fonts::default(), 10, 10, false).unwrap();
    let at = |i: usize, j: usize| b[4 * (10 * j + i)];
    assert_eq!([at(1, 1), at(2, 2), at(3, 3), at(6, 5)], [0, 0, 255, 255]);
    v[6][1] = 0;
    assert_eq!(
        render(&v, &Fonts::default(), 10, 10, false).unwrap()[132],
        0
    );
    v.pop();
    assert!(render(&v, &Fonts::default(), 10, 10, false).is_err());
}
