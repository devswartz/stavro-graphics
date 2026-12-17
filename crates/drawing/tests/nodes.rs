use stavro_drawing::nodes::Nodes;
#[test]
fn nested_capture() {
    let mut tree = Nodes::default();
    let mut call = |op, id, arg, x, y, k| tree.apply(op, id, arg, x, y, 40., 30., k);
    assert_eq!(call(1, 1, 0, 20., 30., 2.), 1.);
    assert_eq!(call(1, 2, 1, 10., 5., 1.5), 2.);
    assert_eq!(call(2, 0, 0, 101., 52., 1.), 0.);
    assert_eq!(call(3, 0, 77, 55., 52., 1.), 2.);
    assert_eq!(call(10, 2, 0, 55., 52., 1.), 5.);
    assert_eq!(call(11, 2, 0, 55., 52., 1.), 4.);
    assert_eq!(call(4, 0, 78, 23., 33., 1.), 0.);
    assert_eq!(call(4, 0, 77, 400., 400., 1.), 2.);
    assert_eq!(call(6, 0, 77, 0., 0., 1.), 2.);
    assert_eq!(call(4, 0, 77, 55., 52., 1.), 0.);
    assert_eq!(call(8, 0, 0, 0., 0., 1.), 2.);
    assert_eq!(call(21, 2, 0, 0., 0., 1.), 0.);
    assert_eq!(call(1, 1, 0, 22., 33., 2.), 1.);
    assert_eq!(call(12, 2, 0, 0., 0., 1.), 42.);
    assert_eq!(call(20, 2, 0, 0., 0., 1.), 0.);
    assert!(call(1, 1, 2, 0., 0., 1.).is_nan());
}
