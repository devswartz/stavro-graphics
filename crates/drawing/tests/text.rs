use stavro_drawing::{text::Layout, Fonts};
#[test]
fn mixed_script_contract() {
    let mut fonts = Fonts::default();
    let mut layout = Layout::default();
    assert!(layout.push(0xd800, 1, 1024, 255).is_err());
    assert!(layout.build(&fonts, 0).is_err());
    let Some(root) = std::env::var_os("SG_TEXT_FIXTURES") else {
        return;
    };
    for file in ["latin.ttf", "hebrew.ttf"] {
        fonts
            .insert(&std::fs::read(std::path::Path::new(&root).join(file)).unwrap())
            .unwrap();
    }
    for c in "office e\u{301} שלום world".chars() {
        layout.push(c as u32, 1, 1024, 255).unwrap();
    }
    layout.build(&fonts, 120 * 64).unwrap();
    assert!(layout.cells.iter().any(|c| c[0] == 7 && c[1] == 9));
    assert!(layout.cells.iter().any(|c| c[5] == 1 && c[6] == 2));
    assert!(layout.cells.iter().any(|c| c[4] > 0));
    assert!(layout.cells.windows(2).any(|p| p[0][7] == p[1][7]));
    for (i, c) in layout.cells.iter().enumerate() {
        for side in 0..2 {
            assert_eq!(
                layout.hit(c[4], c[2] + side * c[3], side),
                Some(2 * i + side as usize)
            );
        }
    }
}
