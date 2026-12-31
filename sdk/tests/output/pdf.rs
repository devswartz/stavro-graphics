//! Just enough of a PDF reader for what the SDK writes: the pages, their
//! sizes, and where each rectangle, line, glyph and image of a page is put.
//! It panics on anything it does not know.

/// A page in points, with the origin at its top left corner.
#[derive(Debug, Default)]
pub struct Page {
    pub size: (f64, f64),
    /// Filled rectangles as `[x, y, w, h]`, before any clip.
    pub fills: Vec<[f64; 4]>,
    pub clips: Vec<[f64; 4]>,
    /// Stroked segments as `[x0, y0, x1, y1]`.
    pub lines: Vec<[f64; 4]>,
    pub images: Vec<[f64; 4]>,
    /// Each shown string: where its first glyph stands, and its glyphs.
    pub text: Vec<((f64, f64), Vec<u16>)>,
}

type Matrix = [f64; 6];
const UNIT: Matrix = [1., 0., 0., 1., 0., 0.];

/// `a` and then `b`.
fn then(a: Matrix, b: Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn find(bytes: &[u8], what: &str) -> Option<usize> {
    bytes.windows(what.len()).position(|w| w == what.as_bytes())
}

/// The object numbered `n`, from after its header to before `endobj`.
fn object(pdf: &[u8], n: usize) -> &[u8] {
    let head = format!("\n{n} 0 obj\n");
    let start = find(pdf, &head).expect("the object is there") + head.len();
    &pdf[start..start + find(&pdf[start..], "endobj").expect("it ends")]
}

/// The text after `key` in a dictionary, up to the first of `end`.
fn after<'a>(dictionary: &'a [u8], key: &str, end: char) -> &'a str {
    let start = find(dictionary, key).expect(key) + key.len();
    let rest = &dictionary[start..];
    let stop = rest.iter().position(|b| *b == end as u8).expect("it ends");
    std::str::from_utf8(&rest[..stop]).expect("ASCII").trim()
}

fn numbers(text: &str) -> Vec<f64> {
    text.split_whitespace()
        .map(|v| v.parse().expect("a number"))
        .collect()
}

/// The pages in order.
pub fn pages(pdf: &[u8]) -> Vec<Page> {
    let root = find(pdf, "/Type /Pages").expect("a page tree");
    let kids = after(&pdf[root..], "/Kids [", ']');
    kids.split(" R")
        .filter(|kid| !kid.trim().is_empty())
        .map(|kid| {
            let number = kid.split_whitespace().next().unwrap().parse().unwrap();
            let dictionary = object(pdf, number);
            let [_, _, w, h] = numbers(after(dictionary, "/MediaBox [", ']'))[..] else {
                panic!("a MediaBox has four numbers");
            };
            let contents = after(dictionary, "/Contents ", 'R');
            let contents = object(
                pdf,
                contents.split_whitespace().next().unwrap().parse().unwrap(),
            );
            let data = &contents[find(contents, "stream\n").unwrap() + 7..];
            let data = &data[..data.len() - "\nendstream\n".len()];
            let text = String::from_utf8(if find(contents, "FlateDecode").is_some() {
                inflate(&data[2..])
            } else {
                data.to_vec()
            })
            .expect("ASCII operators");
            walk(&text, (w, h))
        })
        .collect()
}

fn walk(content: &str, size: (f64, f64)) -> Page {
    let mut page = Page {
        size,
        ..Page::default()
    };
    let (mut ctm, mut saved) = (UNIT, Vec::new());
    let (mut line_matrix, mut args) = (UNIT, Vec::<&str>::new());
    let (mut path, mut rects) = (Vec::new(), Vec::new());
    for word in content.split_whitespace() {
        let values = || -> Vec<f64> { args.iter().map(|a| a.parse().unwrap()).collect() };
        // To the page's top left corner.
        let at = |m: Matrix, x: f64, y: f64| {
            (
                m[0] * x + m[2] * y + m[4],
                size.1 - (m[1] * x + m[3] * y + m[5]),
            )
        };
        let boxed = |x: f64, y: f64, w: f64, h: f64| {
            let (a, b) = (at(ctm, x, y), at(ctm, x + w, y + h));
            [
                a.0.min(b.0),
                a.1.min(b.1),
                (a.0 - b.0).abs(),
                (a.1 - b.1).abs(),
            ]
        };
        match word {
            "q" => saved.push(ctm),
            "Q" => ctm = saved.pop().expect("a matching q"),
            "cm" => ctm = then(values().try_into().unwrap(), ctm),
            "re" => {
                let v = values();
                rects.push(boxed(v[0], v[1], v[2], v[3]));
            }
            "m" | "l" => {
                let v = values();
                path.push(at(ctm, v[0], v[1]));
            }
            "f" => page.fills.append(&mut rects),
            "W*" | "W" => page.clips.append(&mut rects),
            "S" => {
                let [a, b] = path[..] else {
                    panic!("a stroke here is one segment");
                };
                page.lines.push([a.0, a.1, b.0, b.1]);
                path.clear();
            }
            "BT" => line_matrix = UNIT,
            "Tm" => line_matrix = values().try_into().unwrap(),
            "Td" => {
                let v = values();
                line_matrix = then([1., 0., 0., 1., v[0], v[1]], line_matrix);
            }
            "Tj" => {
                let hex = args[0].trim_matches(['<', '>']);
                // Two digits a glyph in a Type 3 font, four otherwise.
                let step = if hex.len() == 2 { 2 } else { 4 };
                let glyphs = (0..hex.len())
                    .step_by(step)
                    .map(|i| u16::from_str_radix(&hex[i..i + step], 16).unwrap())
                    .collect();
                page.text.push((at(then(line_matrix, ctm), 0., 0.), glyphs));
            }
            // An image fills the unit square.
            "Do" => page.images.push(boxed(0., 0., 1., 1.)),
            "n" | "ET" | "Tf" | "gs" | "rg" | "RG" => {}
            _ if word.starts_with(['/', '<', '-', '.']) || word.parse::<f64>().is_ok() => {
                args.push(word);
                continue;
            }
            _ => panic!("unknown operator {word:?}"),
        }
        args.clear();
    }
    page
}

/// DEFLATE (RFC 1951).
fn inflate(data: &[u8]) -> Vec<u8> {
    let mut at = 0;
    let mut bits = |n: u32| -> u32 {
        (0..n).fold(0, |v, i| {
            let bit = (data[at / 8] >> (at % 8)) & 1;
            at += 1;
            v | u32::from(bit) << i
        })
    };
    // A code: how many there are of each length, and the symbols in order.
    let code = |lengths: &[u8]| -> ([u16; 16], Vec<u16>) {
        let mut count = [0u16; 16];
        lengths.iter().for_each(|l| count[usize::from(*l)] += 1);
        count[0] = 0;
        let symbols = (1..16u8)
            .flat_map(|n| (0..lengths.len() as u16).filter(move |s| lengths[usize::from(*s)] == n));
        (count, symbols.collect())
    };
    let decode = |bits: &mut dyn FnMut(u32) -> u32, (count, symbols): &([u16; 16], Vec<u16>)| {
        let (mut value, mut first, mut index) = (0i32, 0i32, 0i32);
        for &n in &count[1..] {
            value |= bits(1) as i32;
            let n = i32::from(n);
            if value - first < n {
                return symbols[(index + value - first) as usize];
            }
            index += n;
            first = (first + n) << 1;
            value <<= 1;
        }
        panic!("a bad code");
    };
    let mut out = Vec::new();
    loop {
        let (last, kind) = (bits(1), bits(2));
        // Skia compresses with codes; a stored block would be new.
        assert!(kind == 1 || kind == 2, "a stored or bad block");
        let (literals, distances) = if kind == 1 {
            let mut l = [8u8; 288];
            l[144..256].fill(9);
            l[256..280].fill(7);
            (code(&l), code(&[5; 30]))
        } else {
            let (l, d, c) = (bits(5) as usize + 257, bits(5) as usize + 1, bits(4));
            let order = [
                16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
            ];
            let mut meta = [0u8; 19];
            for &i in &order[..c as usize + 4] {
                meta[i] = bits(3) as u8;
            }
            let meta = code(&meta);
            let mut lengths = Vec::new();
            while lengths.len() < l + d {
                let (value, times) = match decode(&mut bits, &meta) {
                    16 => (*lengths.last().unwrap(), 3 + bits(2)),
                    17 => (0, 3 + bits(3)),
                    18 => (0, 11 + bits(7)),
                    v => (v as u8, 1),
                };
                lengths.extend(std::iter::repeat_n(value, times as usize));
            }
            (code(&lengths[..l]), code(&lengths[l..]))
        };
        loop {
            let symbol = u32::from(decode(&mut bits, &literals));
            if symbol < 256 {
                out.push(symbol as u8);
                continue;
            }
            if symbol == 256 {
                break;
            }
            let s = symbol - 257;
            let length = match s {
                0..=7 => 3 + s,
                28 => 258,
                _ => {
                    let extra = s / 4 - 1;
                    3 + ((4 + s % 4) << extra) + bits(extra)
                }
            };
            let d = u32::from(decode(&mut bits, &distances));
            let distance = match d {
                0..=3 => 1 + d,
                _ => {
                    let extra = d / 2 - 1;
                    1 + ((2 + d % 2) << extra) + bits(extra)
                }
            };
            for _ in 0..length {
                out.push(out[out.len() - distance as usize]);
            }
        }
        if last == 1 {
            return out;
        }
    }
}
