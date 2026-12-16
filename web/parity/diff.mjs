// Compares the desktop and web layout dumps (web/src/parity.rs).
//
//   node diff.mjs <desktop.json> <web.json> [report.json]
//
// Tolerances (docs/WEB.md):
//   - Text, line breaks, glyph IDs, font IDs, colours, op order and counts,
//     the selected word: exact.
//   - Draw-op geometry (M6): every number in a recorded op (fills, lines,
//     clips, transforms, glyph positions, path points, image and layer
//     rects, the desk's child placements) is exact; any non-zero
//     difference fails.
//   - The M7 book case is draw ops too, so exact: mesh positions,
//     texture coordinates, indices, the curl's shading and shadow paths
//     and gradients, and the recorded page pictures. The curl's
//     trigonometry differs in the last bits between maths libraries; the
//     demo snaps every curl-derived number to 1/1024 unit, so they agree.
//   - The M8 paragraph case is exact throughout: line ranges, glyph IDs
//     and positions, grapheme boxes, every caret rectangle, chord
//     anchors and the text card's draw ops (caret, selection rectangles).
//   - Layout geometry outside the ops (baselines, anchors, word boxes,
//     text bounds, staff): |desktop - web| <= 0.01 logical units (1/100 pt;
//     far below one device pixel at any density).
// Prints the largest difference per category and exits 1 on any failure.
import fs from "node:fs";

const [a, b, reportFile] = process.argv.slice(2);
if (!a || !b) {
  console.error("usage: node diff.mjs <desktop.json> <web.json> [report.json]");
  process.exit(2);
}
const TOL = 0.01;
const desktop = JSON.parse(fs.readFileSync(a, "utf8"));
const web = JSON.parse(fs.readFileSync(b, "utf8"));

// Category of a numeric path, for the report.
function category(p) {
  if (/^\$\.paragraph\.geometry\./.test(p)) return "paragraph geometry (M8)";
  if (/^\$\.paragraph\./.test(p)) return "paragraph draw ops (M8)";
  if (/^\$\.desk\./.test(p)) return "desk (M6: nested views)";
  if (/^\$\.book\.passes\[\d+\]\.ops\[\d+\]\[4\]\.positions/.test(p)) return "book mesh positions (M7)";
  if (/^\$\.book\./.test(p)) return "book (M7: page curl)";
  if (/^\$?\.?ink\[/.test(p) || /\.ink\[/.test(p)) return "ink replay (page units)";
  if (/\.lines\[\d+\]\.baselines/.test(p)) return "baselines";
  if (/\.chords\[\d+\]\.at/.test(p)) return "chord anchors";
  if (/\.staff\.(quarter|half)\.origin/.test(p)) return "notehead origins";
  if (/\.staff\.(quarter|half)\.stem/.test(p)) return "stems";
  if (/\.staff\./.test(p)) return "staff lines";
  if (/\.words\[/.test(p)) return "word boxes";
  if (/\.text\[/.test(p)) return "text bounds";
  if (/\.ops\[\d+\]\[1\]\.(path|paint|stroke)/.test(p)) return "paths (M4: verbs, paints, strokes)";
  if (/\.ops\[\d+\]\[3\]\[\d+\]\[[12]\]/.test(p)) return "glyph positions";
  if (/\.ops\[/.test(p)) return "draw ops (fill/line/clip/map)";
  return "page and transform";
}

const max = {};
const failures = [];
let compared = 0;
// Fields compared exactly: every number in a draw op (geometry, font and
// glyph IDs) and the desk's placements, chord line and byte, codepoints,
// pixel sizes.
function textOp(p) {
  return textOps.has(p.replace(/\[1\]$/, ""));
}
const textOps = new Set();
function exact(p) {
  return /\.ops\[/.test(p)
    || /^\$\.book\.pictures\[/.test(p)
    || /^\$\.paragraph\./.test(p)
    || /\.placements\[/.test(p)
    || /\.(line|byte|codepoint)$/.test(p)
    || /\.pixels\[\d\]$/.test(p);
}
function walk(x, y, p) {
  if (typeof x === "number" && typeof y === "number") {
    compared++;
    const integer = exact(p) || (textOp(p) && /\[1\]$/.test(p));
    const d = Math.abs(x - y);
    const c = category(p);
    max[c] = Math.max(max[c] ?? 0, d);
    if (integer ? d !== 0 : !(d <= TOL)) failures.push(`${p}: desktop ${x} web ${y}`);
    return;
  }
  if (Array.isArray(x) && Array.isArray(y)) {
    if (x.length !== y.length) return failures.push(`${p}: length desktop ${x.length} web ${y.length}`);
    // Colours are 4 integers at the end of fill/line/text ops: exact.
    const isOp = /\.ops\[\d+\]$/.test(p);
    if (isOp && x[0] === "text") textOps.add(p);
    x.forEach((v, i) => {
      if (isOp && Array.isArray(v) && v.length === 4 && v.every(Number.isInteger) && i === x.length - 1) {
        if (JSON.stringify(v) !== JSON.stringify(y[i])) failures.push(`${p}[${i}] colour: desktop ${v} web ${y[i]}`);
        compared += 4;
        return;
      }
      walk(v, y[i], `${p}[${i}]`);
    });
    return;
  }
  if (x && y && typeof x === "object" && typeof y === "object") {
    const keys = new Set([...Object.keys(x), ...Object.keys(y)]);
    for (const k of keys) {
      if (k === "target") continue;
      if (!(k in x) || !(k in y)) failures.push(`${p}.${k}: missing on ${k in x ? "web" : "desktop"}`);
      else walk(x[k], y[k], `${p}.${k}`);
    }
    return;
  }
  compared++;
  if (x !== y) failures.push(`${p}: desktop ${JSON.stringify(x)} web ${JSON.stringify(y)}`);
}

if (desktop.target !== "desktop" || web.target !== "web") failures.push("inputs must be a desktop dump then a web dump");
walk(desktop, web, "$");

const lineBreaks = desktop.cases.map((c, i) => {
  const same = JSON.stringify(c.chart.lines.map((l) => l.text)) === JSON.stringify(web.cases[i]?.chart.lines.map((l) => l.text));
  return `${c.case}: ${c.chart.lines.length} lines ${same ? "identical" : "DIFFER"}`;
});
const glyphs = desktop.cases.reduce((n, c) => n + c.chart.ops.filter((o) => o[0] === "text").reduce((m, o) => m + o[3].length, 0), 0);
console.log(`cases: ${desktop.cases.map((c) => c.case).join(", ")}; density: ${desktop.density.map((c) => c.case).join(", ")}`);
console.log(`line breaks: ${lineBreaks.join("; ")}`);
console.log(`compared ${compared} values (${glyphs} positioned glyphs); draw ops exact, layout tolerance ${TOL} logical units, exact for text/IDs/colours`);
for (const [k, v] of Object.entries(max).sort()) console.log(`  max |Δ| ${k.padEnd(30)} ${v.toExponential(2)}`);
const report = { tolerance: TOL, compared, glyphs, max, failures: failures.slice(0, 50), failureCount: failures.length, lineBreaks };
if (reportFile) fs.writeFileSync(reportFile, JSON.stringify(report, null, 2));
if (failures.length) {
  console.error(`PARITY FAILED: ${failures.length} difference(s)`);
  for (const f of failures.slice(0, 50)) console.error("  " + f);
  process.exit(1);
}
console.log("PARITY OK");
