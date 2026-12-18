//! Rectangles are half-open. Keep sparse updates separate, bound fragmentation.
pub type Region = [u32; 4];
pub fn area([l, t, r, b]: Region) -> u32 {
    (r - l) * (b - t)
}
pub fn merge(regions: &mut Vec<Region>, mut rect: Region, w: u32, h: u32) {
    if rect[0] >= rect[2] || rect[1] >= rect[3] {
        return;
    }
    let mut i = 0;
    while i < regions.len() {
        let a = regions[i];
        let union = [
            a[0].min(rect[0]),
            a[1].min(rect[1]),
            a[2].max(rect[2]),
            a[3].max(rect[3]),
        ];
        let overlaps = a[0] < rect[2] && rect[0] < a[2] && a[1] < rect[3] && rect[1] < a[3];
        if overlaps || area(union) * 4 <= (area(a) + area(rect)) * 5 {
            rect = union;
            regions.swap_remove(i);
            i = 0
        } else {
            i += 1
        }
    }
    regions.push(rect);
    if regions.len() > 16 || regions.iter().copied().map(area).sum::<u32>() * 5 >= w * h * 3 {
        regions.clear();
        regions.push([0, 0, w, h])
    }
}
#[test]
fn fragmentation_and_coverage() {
    let mut r = vec![];
    for x in 0..17 {
        merge(&mut r, [x * 5, 0, x * 5 + 1, 1], 100, 100)
    }
    assert_eq!(r, [[0, 0, 100, 100]]);
    r.clear();
    merge(&mut r, [0, 0, 60, 100], 100, 100);
    assert_eq!(r, [[0, 0, 100, 100]]);
}
