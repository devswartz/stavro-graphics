use std::fmt::Write;
/// One Letter page. Glyphs are paths and every alpha value is an explicit graphic state.
pub fn document(content: String) -> Vec<u8> {
    let stream = format!("1 0 0 -1 0 792 cm\n{content}");
    let mut states = String::new();
    for a in 0..=255 {
        let _ = writeln!(
            states,
            "/A{a} << /Type /ExtGState /ca {:.6} >>",
            a as f64 / 255.
        );
    }
    let shades = content
        .lines()
        .filter_map(|line| line.strip_prefix("%shade "))
        .collect::<Vec<_>>()
        .join(" ");
    if !shades.is_empty() {
        write!(states, ">> /Shading << {shades}").unwrap();
    }
    let objects=[
  "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
  "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".to_owned(),
  format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /ExtGState << {states} >> >> /Contents 4 0 R >>"),
  format!("<< /Length {} >>\nstream\n{stream}endstream",stream.len())
 ];
    let mut out = String::from("%PDF-1.5\n");
    let mut xref = String::from("xref\n0 5\n0000000000 65535 f \n");
    for (i, obj) in objects.iter().enumerate() {
        let _ = writeln!(xref, "{:010} 00000 n ", out.len());
        let _ = writeln!(out, "{} 0 obj\n{obj}\nendobj", i + 1);
    }
    let pos = out.len();
    let _ = writeln!(
        out,
        "{xref}trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{pos}\n%%EOF"
    );
    out.into_bytes()
}
