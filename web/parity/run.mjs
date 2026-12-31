// Runs the packaged web build in headless Chromium.
//
//   node run.mjs <site dir> <web dump.json> [screenshot dir]
//
// 1. Loads parity.html: the wasm build prints the shared layout dump
//    (web/src/parity.rs), saved to <web dump.json> for diff.mjs.
// 2. Smoke-tests index.html on each renderer (WebGL 2 and CPU) at
//    devicePixelRatio 1 and 1.25: it renders, a
//    click on a word runs the selection fade and settles, ctrl-wheel zooms,
//    and a resize re-wraps, with no errors on the page.
// 3. Ink (M1) with real browser input through CDP: mouse, pen (force and
//    tilt) and touch PointerEvents, a stroke that leaves the canvas and
//    comes back (pointer capture), a tap dot, focus loss mid-stroke, a
//    second touch, the 100%/125% attachment, and the latency from a
//    pointer sample to its presented frame. Also on both renderers.
// 4. Renderer parity: the same states drawn by WebGL 2 and by the CPU
//    raster, read back through the test-only capture hook and compared
//    pixel by pixel (tolerances in docs/WEB.md).
// 5. Motion (M2) on each renderer: five overlapping M presses sum to
//    exactly +500 and settle with completions fired and storage freed,
//    reversed input returns to 0, a paused drag makes no frames, a throw is
//    caught without a jump, and two idle seconds request no animation frame.
// 6. Viewport (M3) on each renderer: the shared acceptance suite in wasm,
//    ctrl-wheel zoom about a fixed cursor, exact 1.1^5, arrow scrolls while
//    zoomed, a pixel-wheel pan, a touch pinch about its midpoint, a touch
//    flick caught by a touch-down, and no animation frame in 2 idle seconds.
// 7. Paths (M4) on each renderer: the shared vector path suite in wasm
//    (joins, holes, nested restore, scaling, M0 glyphs, the reference
//    capture), G eases to the gallery and settles, its frame times, and no
//    animation frame in 2 idle seconds. The gallery is also a state of the
//    renderer parity comparison (4).
// 8. Images (M5) on each renderer: the shared image/offscreen suite in
//    wasm, then G and J ease to the image board, whose page caches render
//    once; Y slides the cached page with no text layout, no page painting,
//    no offscreen render and (WebGL 2) no readback; W edits the annotation
//    and refreshes only its cache into a recycled surface; frame times,
//    input latency and no animation frame in 2 idle seconds. The board is
//    also a state of the renderer parity comparison (4).
// 9. Nested views (M6) on each renderer: the shared nested-view suite in
//    wasm, then G, J and D ease to the desk; a click focuses the chart
//    pane and ArrowDown scrolls it, not the document; a real mouse stroke
//    lands on the drawing and refreshes only its cache; a drag the drawing
//    captures crosses into the chart pane and focus loss cancels it
//    cleanly; F slides the page with no child re-render, no offscreen
//    render and no readback; frame times, input latency and no animation
//    frame in 2 idle seconds. The desk is also a state of the renderer
//    parity comparison (4).
// 10. Page curl (M7) on each renderer: the shared page curl suite in wasm,
//    then K eases to the book; a real mouse grabs the right page's edge
//    and the grabbed point follows every move, holds still (no frame)
//    during a pause and follows the reversal; released past the spine the
//    turn completes; A turns it back; no page re-render, no offscreen
//    render and (WebGL 2) no readback during the turns; frame times, input
//    latency and no animation frame in 2 idle seconds. The book at rest and
//    mid-curl are also states of the renderer parity comparison (4).
// 11. Rich text (M8) on each renderer at devicePixelRatio 1, 1.25 and 2:
//    the shared rich text suite in wasm and the full paragraph geometry
//    (saved for the cross-target comparison), then 8 eases to the text
//    card; a real mouse click between two characters places the caret
//    there; arrows, Shift+ArrowDown, End (upstream at the wrap) and Home
//    (downstream) through real key presses; a mouse drag selects across
//    the wrapped right-to-left block; typing an ink-shortcut letter inserts
//    it (the ink tool is unchanged) and Ctrl/Cmd+Z undoes it; Escape leaves
//    the text; Chromium's own composition (preedit, commit, cancel) and a
//    candidate box beside it; frame times, input latency and no animation
//    frame in 2 idle seconds. The card at rest and with the drag selection are also states
//    of the renderer parity comparison (4).
// 12. Printing (M9) on each renderer: the shared print suite inside the
//    wasm build, Ctrl+P, the preview keys and the page downloads.
// 13. Performance (M10) on each renderer: the shared --perf-check suite on
//    the page's renderer, including WebGL context loss and restore, with
//    its report saved as m10-perf-web-<renderer>.json.
// 14. Native application integration (M11) on each renderer: the shared
//    integration check in wasm, the toolbar of HTML controls, Tab order and
//    key routing, the ARIA mirror (accessibility snapshot, axe-core), the
//    create/dispose loop, a device pixel ratio change, frame times, input
//    latency and no animation frame in 2 idle seconds.
// Beside 2: a browser without WebGL 2 falls back to the CPU, and a WebGL
//    context the browser takes away (WEBGL_lose_context, on five states
//    and during a stroke) comes back with the same pixels, ink and zoom, while a second
//    area keeps drawing.
//
// The checks that need an animation under way or count its frames (6: the
// flick; 7, 8, 9: the ease and the slides; 14: the first ease) pace the
// engine's clock by animation frames (pacedClock below), so a loaded machine
// does not fail them; each has a negative control. Checks of real time stay
// real: the M10 and M11 frame budgets need a machine that is not overloaded.
//
// STAVRO_RENDERERS (default "gl cpu") picks the renderers; "gl" fails if the
// page fell back to the CPU. Chromium gets SwiftShader for WebGL 2 unless
// STAVRO_CHROMIUM_ARGS overrides the flags.
import { chromium } from "playwright";
import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import AxeBuilder from "@axe-core/playwright";

const [site, outFile, shots] = process.argv.slice(2);
if (!site || !outFile) {
  console.error("usage: node run.mjs <site dir> <web dump.json> [screenshot dir]");
  process.exit(2);
}
const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm", ".json": "application/json" };
const root = path.resolve(site);
const server = http.createServer((req, res) => {
  const name = decodeURIComponent(new URL(req.url, "http://x").pathname);
  const file = path.join(root, name === "/" ? "index.html" : name);
  if (!file.startsWith(root + path.sep) || !fs.existsSync(file)) {
    res.writeHead(404).end();
    return;
  }
  res.writeHead(200, { "content-type": types[path.extname(file)] || "application/octet-stream" });
  fs.createReadStream(file).pipe(res);
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}`;

function check(ok, what) {
  if (!ok) throw new Error("smoke test failed: " + what);
  console.log("  ok  " + what);
}

// A paced engine clock, for checks that need an animation to be under way or
// to have drawn a number of frames. An ease lasts 200 to 400 ms of real time,
// and a loaded machine can spend all of it on two frames, or on the way from
// here to the page: a correct product result but a failed check. While paced,
// the engine's time stands still between animation frames and advances by
// `step` ms with each one, for `total` ms at most, so an ease draws the frames
// it draws on an unloaded 60 Hz display, whatever the load. Only the engine's
// clock and the event timestamps it reads are paced. The page's own
// performance.now(), which times frames and input latency, stays real.
const ENGINE_CLOCK = /var _emscripten_get_now\s*=\s*\(\)\s*=>\s*performance\.now\(\)/;
const FRAME_MS = 1000 / 60;
async function pacedClock(page) {
  const js = fs.readFileSync(path.join(root, "stavro-graphics-web.js"), "utf8");
  if (!ENGINE_CLOCK.test(js)) throw new Error("the engine's clock was not found in stavro-graphics-web.js, so the test cannot pace it");
  await page.route("**/stavro-graphics-web.js", (r) => r.fulfill({ contentType: "text/javascript", body: js.replace(ENGINE_CLOCK, "var _emscripten_get_now=()=>window.__engine.now()") }));
  await page.addInitScript(() => {
    const real = performance.now.bind(performance);
    const e = { at: null, step: 0, left: 0, now: () => (e.at === null ? real() : e.at) };
    window.__engine = e;
    const raf = window.requestAnimationFrame.bind(window);
    let frame = -1;
    window.requestAnimationFrame = (cb) => raf((t) => {
      if (e.at !== null && t !== frame) {
        const d = Math.min(e.step, e.left);
        e.at += d;
        e.left -= d;
      }
      frame = t;
      cb(t);
    });
    // No event is ahead of the engine; a stamp from before the pacing stays.
    const stamp = Object.getOwnPropertyDescriptor(Event.prototype, "timeStamp");
    Object.defineProperty(Event.prototype, "timeStamp", { ...stamp, get() { return Math.min(stamp.get.call(this), e.now()); } });
  });
}
const pace = (page, step = FRAME_MS, total = Infinity) => page.evaluate(([step, total]) => {
  Object.assign(window.__engine, { at: window.__engine.now(), step, left: total ?? Infinity });
}, [step, total]);
// The engine has used up the paced time and stands still, frames or not.
const paceSpent = (page) => page.waitForFunction(() => window.__engine.left === 0, null, { timeout: 30000 });
// Back to real time, once that has caught up: the engine's time never runs back.
const unpace = async (page) => {
  await page.evaluate(() => { window.__engine.left = 0; });
  await page.waitForFunction(() => performance.now() >= window.__engine.at, null, { timeout: 30000 });
  await page.evaluate(() => { window.__engine.at = null; });
};
// Longer than any ease: the engine passes a whole one in a single frame, so
// it jumps. The negative control for the checks that count an ease's frames.
const JUMP_MS = 1000;

const stats = (v) => {
  const a = [...v].sort((x, y) => x - y);
  const f = (x) => Math.round(x * 100) / 100;
  return a.length ? { n: a.length, min: f(a[0]), median: f(a[a.length >> 1]), max: f(a[a.length - 1]) } : { n: 0 };
};
// Input latency split: the page's first user input (it may pay one-off
// warm-up costs) apart from the steady state, plus every sample in order.
const latency = (v, kinds) => ({
  first_ms: v.length ? Math.round(v[0] * 100) / 100 : null,
  steady_ms: stats(v.slice(1)),
  samples_ms: v.map((x, i) => `${kinds[i]} ${Math.round(x * 10) / 10}`),
});
// Nearest-rank percentile, the rule chart/src/perf_check.rs `percentile` uses
// for the M10 frame budgets (null when there is no sample).
const percentile = (v, p) => {
  const a = [...v].filter(Number.isFinite).sort((x, y) => x - y);
  if (!a.length) return null;
  const k = Math.min(a.length, Math.max(1, Math.ceil((p / 100) * a.length)));
  return Math.round(a[k - 1] * 100) / 100;
};
// docs/M10-BUDGETS.md frame median / p95 / p99 (ms) per web renderer. An
// embedded area (docs/M11-BUDGETS.md) is judged against these unchanged.
const WEB_FRAME_BUDGET = { gl: { median: 16, p95: 50, p99: 100 }, cpu: { median: 120, p95: 200, p99: 300 } };
const metrics = {};
// Pixel tolerances for WebGL 2 against the CPU raster (docs/WEB.md). Both
// renderers draw the same painter calls with Skia; Ganesh and the CPU
// rasterizer differ only in anti-aliasing coverage at shape and glyph edges.
// A pixel is "flat" when its 3 x 3 neighbourhood in the CPU frame has one
// colour; every other pixel is an "edge" pixel.
const FLAT_TOL = 1; // max channel difference allowed in flat regions
const EDGE_TOL = 48; // an edge pixel beyond this channel difference is "off"
const EDGE_OFF_MAX = 0.005; // at most this fraction of edge pixels may be off
// The M4 gallery is almost all curved, dashed and gradient path edges, where
// Ganesh's path coverage and the CPU's differ most (0.40% / 0.54% / 0.34% at
// DPR 1 / 1.25 / 2 in CI). Its flat pixels must still match exactly, so a
// moved, missing or wrongly filled shape still fails.
const EDGE_OFF_MAX_PATHS = 0.01;
// The M5 board adds a resampled photo and blurred shadows (GPU and CPU
// filter them slightly differently), under the same budget as the gallery.
// The M6 desk holds a zoomed page, strokes and the preview's small type
// under the same budget.
// The M8 text card is small type in five scripts plus emoji outlines, all
// glyph edges, under the same budget.
const edgeOffMax = (state) => (["gallery", "board", "desk", "book", "curl", "text", "textsel"].includes(state) ? EDGE_OFF_MAX_PATHS : EDGE_OFF_MAX);

// The canvases share a width; their heights can differ by the header's
// wrap (the status line names the renderer), so the rows both frames have
// are compared. The chart is laid out from the width alone.
function comparePixels(gl, cpu, maxOff = EDGE_OFF_MAX) {
  if (gl.width !== cpu.width) {
    return { sameSize: false, gl: [gl.width, gl.height], cpu: [cpu.width, cpu.height] };
  }
  const w = cpu.width;
  const h = Math.min(gl.height, cpu.height);
  const a = gl.data, b = cpu.data;
  const r = { sameSize: true, size: [w, h], gl: [gl.width, gl.height], cpu: [cpu.width, cpu.height], pixels: w * h, differing: 0, maxDelta: 0, flat: 0, flatMaxDelta: 0, edge: 0, edgeMaxDelta: 0, edgeOff: 0, edgeMeanDelta: 0 };
  let edgeSum = 0;
  const px = (x, y) => b.readUInt32LE((y * w + x) * 4);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const o = (y * w + x) * 4;
      let d = 0;
      for (let t = 0; t < 4; t++) d = Math.max(d, Math.abs(a[o + t] - b[o + t]));
      const c = px(x, y);
      let flat = true;
      for (let j = Math.max(0, y - 1); flat && j <= Math.min(h - 1, y + 1); j++) {
        for (let i = Math.max(0, x - 1); i <= Math.min(w - 1, x + 1); i++) if (px(i, j) !== c) { flat = false; break; }
      }
      if (d) r.differing += 1;
      r.maxDelta = Math.max(r.maxDelta, d);
      if (flat) {
        r.flat += 1;
        r.flatMaxDelta = Math.max(r.flatMaxDelta, d);
      } else {
        r.edge += 1;
        edgeSum += d;
        r.edgeMaxDelta = Math.max(r.edgeMaxDelta, d);
        if (d > EDGE_TOL) r.edgeOff += 1;
      }
    }
  }
  r.edgeMeanDelta = r.edge ? Math.round((edgeSum / r.edge) * 100) / 100 : 0;
  r.edgeOffFraction = r.edge ? Math.round((r.edgeOff / r.edge) * 1e5) / 1e5 : 0;
  r.pass = r.flatMaxDelta <= FLAT_TOL && r.edgeOffFraction <= maxOff;
  r.edgeOffMax = maxOff;
  return r;
}

// Draw the same states on both renderers and compare the captured frames.
async function rendererParity(lamp, ox, oy, scale) {
  const out = { tolerance: { flatMaxDelta: FLAT_TOL, edgeTol: EDGE_TOL, edgeOffMax: EDGE_OFF_MAX, edgeOffMaxGallery: EDGE_OFF_MAX_PATHS }, cases: [] };
  for (const dpr of [1, 1.25, 2]) {
    console.log(`renderer parity (WebGL 2 vs CPU) at devicePixelRatio ${dpr}`);
    const frames = {};
    for (const renderer of ["gl", "cpu"]) {
      const context = await browser.newContext({ viewport: { width: 816, height: 900 }, deviceScaleFactor: dpr });
      const page = await context.newPage();
      await page.goto(`${base}/index.html?renderer=${renderer}`);
      await ready(page);
      await checkRenderer(page, renderer);
      const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 30000 });
      const css = await page.evaluate(() => document.getElementById("chart").getBoundingClientRect().toJSON());
      const f = {};
      f.chart = await capture(page);
      const whole = f.chart.width * f.chart.height;
      await page.mouse.click(css.x + ox + (lamp[0] + lamp[2] / 2) * scale, css.y + oy + (lamp[1] + lamp[3] / 2) * scale);
      await page.waitForFunction(() => !document.body.dataset.idle || document.body.dataset.error, null, { timeout: 5000 }).catch(() => {});
      await settle();
      if (renderer === "cpu") {
        const px = await page.evaluate(() => window.stavro.metrics().blitPixels);
        check(px > 0 && px < whole / 10, `selecting a word copies ${px} of ${whole} pixels to the canvas`);
      }
      f.selected = await capture(page);
      // Ink through the replay lines: a pen stroke with rising pressure and
      // a highlighter stroke, at 125%.
      await page.keyboard.press("z");
      await settle();
      await page.evaluate(([x0, y0]) => {
        const l = ["control pen 1"];
        for (let i = 0; i <= 10; i++) l.push(`pointer 7 pen ${i ? (i === 10 ? "up" : "move") : "down"} ${x0 + 24 * i} ${y0 + 9 * Math.sin(i)} ${2 + i * 8}${i === 10 ? "" : ` p=${(0.1 + 0.08 * i).toFixed(2)}`}`);
        l.push("control highlighter 100");
        for (let i = 0; i <= 6; i++) l.push(`pointer 8 mouse ${i ? (i === 6 ? "up" : "move") : "down"} ${x0 + 30 * i} ${y0 + 60} ${120 + i * 8}`);
        window.stavro.replay(l.join("\n"));
      }, [ox + 80, oy + 200]);
      await settle();
      f.ink125 = await capture(page);
      // M4: ease to the vector path gallery under the page.
      await page.keyboard.press("g");
      await page.waitForFunction(() => !document.body.dataset.idle || document.body.dataset.error, null, { timeout: 5000 }).catch(() => {});
      await settle();
      f.gallery = await capture(page);
      // M5: on to the image board below it (page caches, photo, layers).
      await page.keyboard.press("j");
      await page.waitForFunction(() => !document.body.dataset.idle || document.body.dataset.error, null, { timeout: 5000 }).catch(() => {});
      await settle();
      f.board = await capture(page);
      // M6: on to the desk of nested views below the board.
      await page.keyboard.press("d");
      await page.waitForFunction(() => !document.body.dataset.idle || document.body.dataset.error, null, { timeout: 5000 }).catch(() => {});
      await settle();
      f.desk = await capture(page);
      // M7: on to the book below the desk, at rest and mid-curl (the right
      // page held by a real mouse, its front, back and shadows showing).
      await page.keyboard.press("k");
      await page.waitForFunction(() => !document.body.dataset.idle || document.body.dataset.error, null, { timeout: 5000 }).catch(() => {});
      await settle();
      f.book = await capture(page);
      const b = (await page.evaluate(() => window.stavro.requestCurl())).book;
      const [gx, gy] = [css.x + b.points.grab[0], css.y + b.points.grab[1]];
      await page.mouse.move(gx, gy);
      await page.mouse.down();
      await page.mouse.move(gx - 0.6 * (b.points.grab[0] - b.points.spine[0]), gy - 20, { steps: 6 });
      await settle();
      f.curl = await capture(page);
      await page.mouse.up();
      // M8: on to the text card below the book, at rest and with a real
      // mouse selection across the wrapped right-to-left block.
      await settle();
      await page.keyboard.press("8");
      await page.waitForFunction(() => !document.body.dataset.idle || document.body.dataset.error, null, { timeout: 5000 }).catch(() => {});
      await settle();
      f.text = await capture(page);
      const tp = (await page.evaluate(() => window.stavro.requestText())).probes;
      await page.mouse.move(css.x + tp.drag_from.at[0], css.y + tp.drag_from.at[1]);
      await page.mouse.down();
      await page.mouse.move(css.x + tp.drag_to.at[0], css.y + tp.drag_to.at[1], { steps: 6 });
      await page.mouse.up();
      await settle();
      f.textsel = await capture(page);
      frames[renderer] = f;
      await context.close();
    }
    for (const state of Object.keys(frames.gl)) {
      const r = { devicePixelRatio: dpr, state, ...comparePixels(frames.gl[state], frames.cpu[state], edgeOffMax(state)) };
      out.cases.push(r);
      console.log("  " + JSON.stringify(r));
    }
  }
  return out;
}

const IDLE_MS = 2000;

const RENDERERS = (process.env.STAVRO_RENDERERS || "gl cpu").split(" ").filter(Boolean);
// Headless CI runners have no GPU: ANGLE's SwiftShader gives a software
// WebGL 2 that renders the same everywhere.
const chromiumArgs = process.env.STAVRO_CHROMIUM_ARGS != null
  ? process.env.STAVRO_CHROMIUM_ARGS.split(" ").filter(Boolean)
  : ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"];
const browser = await chromium.launch({ args: chromiumArgs });
const ready = (page) => page.waitForFunction(() => document.body.dataset.error || (document.body.dataset.ready && document.body.dataset.idle), null, { timeout: 180000 });
async function checkRenderer(page, r) {
  const got = await page.evaluate(() => [document.body.dataset.renderer, document.body.dataset.rendererWhy || "", document.getElementById("status").textContent]);
  check(got[0] === r, `renderer is ${got[0]}${got[1] ? ` (${got[1]})` : ""}: "${got[2]}"`);
}
// The frame read back through the page's test-only capture hook, as RGBA.
// A capture is a whole new frame: on the CPU renderer the canvas, which got
// only what each frame repainted, must already show the same pixels.
async function capture(page) {
  const b64 = await page.evaluate(async () => {
    const canvas = document.getElementById("chart");
    const shown = document.body.dataset.renderer === "cpu" && canvas.getContext("2d").getImageData(0, 0, canvas.width, canvas.height).data;
    const c = await window.stavro.requestCapture();
    let off = shown && shown.length !== c.data.length ? -1 : 0;
    if (shown) for (let i = 0; i < shown.length; i++) if (shown[i] !== c.data[i]) off++;
    if (off) throw new Error(`the canvas differs from a whole frame (${off} bytes)`);
    let s = "";
    for (let i = 0; i < c.data.length; i += 0x8000) s += String.fromCharCode.apply(null, c.data.subarray(i, i + 0x8000));
    return JSON.stringify({ width: c.width, height: c.height, data: btoa(s) });
  });
  const c = JSON.parse(b64);
  return { width: c.width, height: c.height, data: Buffer.from(c.data, "base64") };
}
let failed = false;
try {
  // 1. The layout dump from the wasm build.
  {
    const page = await browser.newPage();
    page.on("pageerror", (e) => console.error("page error:", e.message));
    const t0 = Date.now();
    await page.goto(`${base}/parity.html`);
    await page.waitForFunction(() => window.parity.done, null, { timeout: 180000 });
    const { lines, error } = await page.evaluate(() => window.parity);
    if (error) throw new Error("wasm parity run: " + error);
    const dump = JSON.parse(lines.join("\n"));
    fs.writeFileSync(outFile, JSON.stringify(dump));
    console.log(`web dump: ${dump.cases.length} cases + ${dump.density.length} density cases in ${Date.now() - t0} ms -> ${outFile}`);
    await page.close();
  }

  // 2. The interactive page.
  const dump = JSON.parse(fs.readFileSync(outFile, "utf8"));
  const host = dump.density[0].chart; // the host at 816 CSS px wide
  const lamp = host.words.find((w) => w.text === dump.word).rects[0];
  const [ox, oy, scale] = host.transform;
  for (const renderer of RENDERERS) for (const dpr of [1, 1.25]) {
    console.log(`index.html on ${renderer} at devicePixelRatio ${dpr}`);
    const context = await browser.newContext({ viewport: { width: 816, height: 900 }, deviceScaleFactor: dpr });
    const page = await context.newPage();
    // Count every requestAnimationFrame request the page makes (idle check).
    await page.addInitScript(() => {
      window.__raf = 0;
      const orig = window.requestAnimationFrame.bind(window);
      window.requestAnimationFrame = (cb) => { window.__raf += 1; return orig(cb); };
    });
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.goto(`${base}/index.html?renderer=${renderer}`);
    await ready(page);
    const state = () => page.evaluate(() => ({
      error: document.body.dataset.error || null,
      frames: Number(document.body.dataset.frames || 0),
      idle: !!document.body.dataset.idle,
      w: document.getElementById("chart").width,
      css: document.getElementById("chart").getBoundingClientRect().toJSON(),
    }));
    const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 30000 });
    // Mean colour of the word's box, in canvas pixels, from a test capture
    // (a forced redraw and readback; the interactive path never reads back).
    const meanOver = () => page.evaluate(async ([x, y, w, h, k]) => {
      const c = await window.stavro.requestCapture();
      const [x0, y0] = [Math.round(x * k), Math.round(y * k)];
      const [W, H] = [Math.max(1, Math.round(w * k)), Math.max(1, Math.round(h * k))];
      const m = [0, 0, 0];
      for (let j = y0; j < y0 + H; j++) for (let i = x0; i < x0 + W; i++) for (let t = 0; t < 3; t++) m[t] += c.data[(j * c.width + i) * 4 + t];
      return m.map((v) => v / (W * H));
    }, [ox + lamp[0] * scale, oy + lamp[1] * scale, lamp[2] * scale, lamp[3] * scale, dpr]);

    let s = await state();
    check(!s.error, `renders without error (${s.error || "none"})`);
    await checkRenderer(page, renderer);
    check(s.frames >= 1, `drew ${s.frames} frame(s)`);
    check(s.w === Math.ceil(s.css.width * dpr), `canvas is ${s.w} px for ${s.css.width} CSS px at ratio ${dpr}`);
    if (shots) await page.screenshot({ path: path.join(shots, `web-${renderer}-dpr${dpr}.png`) });

    const before = await meanOver();
    await settle();
    s = await state(); // after the capture's own frame
    await page.mouse.click(s.css.x + ox + (lamp[0] + lamp[2] / 2) * scale, s.css.y + oy + (lamp[1] + lamp[3] / 2) * scale);
    await page.waitForFunction(() => !document.body.dataset.idle || document.body.dataset.error, null, { timeout: 5000 }).catch(() => {});
    await settle();
    const s2 = await state();
    const after = await meanOver();
    await settle();
    check(s2.frames - s.frames >= 3, `the click ran the fade over ${s2.frames - s.frames} frames and settled`);
    check(before[2] - after[2] > 15, `"${dump.word}" is highlighted (mean blue ${before[2].toFixed(1)} -> ${after[2].toFixed(1)})`);
    if (shots) await page.screenshot({ path: path.join(shots, `web-${renderer}-dpr${dpr}-selected.png`) });

    // Several separate zoom inputs, each settled, give latency samples.
    const s25 = await state();
    for (let i = 0; i < 5; i++) {
      const n = Number(await page.evaluate(() => document.body.dataset.frames));
      await page.keyboard.down("Control");
      await page.mouse.wheel(0, i % 2 ? 40 : -40);
      await page.keyboard.up("Control");
      await page.waitForFunction((k) => Number(document.body.dataset.frames) > k, n, { timeout: 5000 });
      await settle();
    }
    const s3 = await state();
    check(s3.frames > s25.frames, "ctrl-wheel zoom redrew");

    await page.setViewportSize({ width: 488, height: 900 });
    await page.waitForFunction((n) => Number(document.body.dataset.frames) > n, s3.frames, { timeout: 5000 });
    await settle();
    const s4 = await state();
    check(!s4.error && s4.w === Math.ceil(s4.css.width * dpr), `resized to ${s4.css.width} CSS px and redrew`);
    if (shots) await page.screenshot({ path: path.join(shots, `web-${renderer}-dpr${dpr}-narrow.png`) });
    // Idle: nothing may request a frame for two seconds after the last repaint.
    await settle();
    const idle0 = await page.evaluate(() => ({ raf: window.__raf, frames: Number(document.body.dataset.frames) }));
    await page.waitForTimeout(IDLE_MS);
    const idle1 = await page.evaluate(() => ({ raf: window.__raf, frames: Number(document.body.dataset.frames) }));
    const m = await page.evaluate(() => window.stavro.metrics());
    const mb = (b) => (b == null ? null : Math.round(b / 1048.576) / 1000);
    metrics[`${renderer}-dpr${dpr}`] = {
      renderer: m.renderer,
      devicePixelRatio: dpr,
      frames: m.frames,
      frame_ms: stats(m.frameMs),
      input_latency_ms: stats(m.latencyMs),
      input_latency: latency(m.latencyMs, m.latencyKinds),
      wasm_heap_mb: mb(m.wasmHeapBytes),
      js_heap_used_mb: mb(m.jsHeapUsedBytes),
      gpu_resource_mb: mb(m.gpuResourceBytes),
      idle_seconds: IDLE_MS / 1000,
      idle_raf_requests: idle1.raf - idle0.raf,
      idle_frames_drawn: idle1.frames - idle0.frames,
    };
    console.log("  web metrics " + JSON.stringify(metrics[`${renderer}-dpr${dpr}`]));
    check(idle1.raf === idle0.raf && idle1.frames === idle0.frames, `idle: ${idle1.raf - idle0.raf} requestAnimationFrame requests and ${idle1.frames - idle0.frames} frames in ${IDLE_MS / 1000} s`);
    check(m.latencyMs.length >= 5, `measured input latency over ${m.latencyMs.length} events`);
    check(errors.length === 0, `no page errors (${errors.join("; ") || "none"})`);
    await context.close();
  }
  // 3. Ink with real input.
  for (const renderer of RENDERERS) for (const dpr of [1, 1.25]) {
    console.log(`ink on ${renderer} at devicePixelRatio ${dpr}`);
    const context = await browser.newContext({ viewport: { width: 816, height: 900 }, deviceScaleFactor: dpr, hasTouch: true });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.goto(`${base}/index.html?renderer=${renderer}`);
    await ready(page);
    await checkRenderer(page, renderer);
    const cdp = await context.newCDPSession(page);
    const css = await page.evaluate(() => document.getElementById("chart").getBoundingClientRect().toJSON());
    const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 30000 });
    const summary = async () => { await settle(); return page.evaluate(() => window.stavro.requestSummary()); };
    // Page point -> client point at the current transform.
    const toClient = (t, [x, y]) => [css.x + t[0] + x * t[2], css.y + t[1] + y * t[2]];
    const mouse = async (type, [x, y], extra = {}) => cdp.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1, ...extra });
    const pen = async (type, [x, y], force) => mouse(type, [x, y], { pointerType: "pen", force, tiltX: 20, tiltY: -10 });
    const t100 = [ox, oy, scale];
    const touch = (type, pts) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: pts.map(([x, y], id) => ({ x, y, id })) });

    await page.click('[data-command="pen.pen"]');
    await page.waitForFunction(() => document.body.dataset.tool === "pen", null, { timeout: 5000 });
    // Mouse stroke that leaves the canvas through the toolbar and comes back.
    const path1 = [[100, 200], [140, 210], [180, 230], [220, 260]];
    await mouse("mousePressed", toClient(t100, path1[0]));
    await mouse("mouseMoved", toClient(t100, path1[1]));
    await mouse("mouseMoved", [css.x + 300, css.y - 30]); // above the canvas
    await mouse("mouseMoved", toClient(t100, path1[2]));
    await mouse("mouseReleased", toClient(t100, path1[3]));
    // A click (no movement) leaves a dot.
    await mouse("mousePressed", toClient(t100, [400, 300]));
    await mouse("mouseReleased", toClient(t100, [400, 300]));
    // Pen with rising force.
    await pen("mousePressed", toClient(t100, [100, 420]), 0.1);
    for (let i = 1; i <= 8; i++) await pen("mouseMoved", toClient(t100, [100 + 30 * i, 420]), 0.1 + 0.1 * i);
    await pen("mouseReleased", toClient(t100, [340, 420]), 0);
    let ink = await summary();
    check(ink.strokes.length === 3, `mouse stroke, dot and pen stroke committed (${ink.strokes.length})`);
    const [m1, dot, p1] = ink.strokes;
    check(m1.device === "Mouse" && m1.points.length >= 5, `mouse stroke kept ${m1.points.length} samples including the one outside`);
    check(m1.points.some((p) => p[1] < 0), "a captured sample outside the canvas is part of the stroke");
    check(dot.points.length === 1, "a click leaves a one-point dot");
    const pressures = p1.points.map((p) => p[2]);
    check(p1.device === "Pen" && pressures.every((p) => typeof p === "number"), `pen samples carry pressure (${pressures.join(", ")})`);
    check(pressures[pressures.length - 1] > pressures[0] + 0.5, "pressure rises along the pen stroke");
    check(Math.abs(p1.points[0][0] - 100) < 0.6 && Math.abs(p1.points[0][1] - 420) < 0.6, `pen ink lands on its page point (${p1.points[0].slice(0, 2)})`);

    // Focus loss mid-stroke cancels it.
    await mouse("mousePressed", toClient(t100, [500, 500]));
    await mouse("mouseMoved", toClient(t100, [540, 520]));
    await page.evaluate(() => window.dispatchEvent(new Event("blur")));
    await mouse("mouseMoved", toClient(t100, [580, 540]));
    await mouse("mouseReleased", toClient(t100, [580, 540]));
    ink = await summary();
    check(ink.strokes.length === 3 && !ink.open, "focus loss cancelled the open stroke");

    // 125%: the committed ink keeps its page points, and new ink at 125%
    // lands on the page point under the pointer.
    await page.keyboard.press("z");
    await settle();
    const before = ink.strokes.map((s) => s.points);
    ink = await summary();
    check(ink.zoom === 1.25 && JSON.stringify(ink.strokes.map((s) => s.points)) === JSON.stringify(before), "ink keeps its page points at 125%");
    const t125 = [ox, oy, 1.25];
    await mouse("mousePressed", toClient(t125, [150, 150]));
    await mouse("mouseMoved", toClient(t125, [170, 160]));
    await mouse("mouseReleased", toClient(t125, [190, 170]));
    ink = await summary();
    const z = ink.strokes[3].points[0];
    check(Math.abs(z[0] - 150) < 0.6 && Math.abs(z[1] - 150) < 0.6, `ink drawn at 125% lands on its page point (${z})`);
    // Touch: a stroke after a pen was seen does not ink (palm rule); a
    // touch drag in that state pans like the Select tool.
    await touch("touchStart", [toClient(t125, [200, 400])]);
    await touch("touchMove", [toClient(t125, [260, 400])]);
    await touch("touchEnd", []);
    ink = await summary();
    check(ink.strokes.length === 4, "touch after a pen does not ink (palm rejection)");

    if (shots) await page.screenshot({ path: path.join(shots, `web-${renderer}-ink-dpr${dpr}.png`) });

    // A fresh page for touch ink: a second contact cancels the first.
    await page.reload();
    await page.waitForFunction(() => document.body.dataset.ready && document.body.dataset.idle, null, { timeout: 180000 });
    await page.click('[data-command="pen.pen"]');
    await touch("touchStart", [toClient(t100, [100, 300])]);
    for (let i = 1; i <= 5; i++) await touch("touchMove", [toClient(t100, [100 + 20 * i, 300])]);
    await touch("touchEnd", []);
    await touch("touchStart", [toClient(t100, [100, 400])]);
    await touch("touchMove", [toClient(t100, [140, 400])]);
    await touch("touchStart", [toClient(t100, [140, 400]), toClient(t100, [300, 500])]);
    await touch("touchMove", [toClient(t100, [180, 400]), toClient(t100, [320, 500])]);
    await touch("touchEnd", []);
    ink = await summary();
    check(ink.strokes.length === 1 && ink.strokes[0].device === "Touch" && ink.strokes[0].points.length >= 5, `touch inks; a second contact cancels (${ink.strokes.length} stroke)`);
    check(ink.strokes[0].points.every((p) => p.length === 2), "touch takes the no-pressure path");

    // Latency: separate pen strokes, each settled.
    for (let k = 0; k < 6; k++) {
      await pen("mousePressed", toClient(t100, [100, 500 + 10 * k]), 0.5);
      for (let i = 1; i <= 4; i++) {
        await pen("mouseMoved", toClient(t100, [100 + 25 * i, 500 + 10 * k]), 0.5);
        await settle();
      }
      await pen("mouseReleased", toClient(t100, [200, 500 + 10 * k]), 0);
      await settle();
    }
    const m = await page.evaluate(() => window.stavro.metrics());
    metrics[`${renderer}-ink-dpr${dpr}`] = {
      renderer: m.renderer,
      devicePixelRatio: dpr,
      pointer_lines: m.pointerLines,
      coalesced_extra_samples: m.coalescedExtra,
      predicted_lines: m.predictedLines,
      ink_input_latency_ms: stats(m.inkLatencyMs),
      frame_ms: stats(m.frameMs),
      wasm_heap_mb: Math.round(m.wasmHeapBytes / 1048.576) / 1000,
      gpu_resource_mb: m.gpuResourceBytes == null ? null : Math.round(m.gpuResourceBytes / 1048.576) / 1000,
    };
    console.log("  ink metrics " + JSON.stringify(metrics[`${renderer}-ink-dpr${dpr}`]));
    check(m.inkLatencyMs.length >= 20, `measured ink latency over ${m.inkLatencyMs.length} frames`);
    check(errors.length === 0, `no page errors (${errors.join("; ") || "none"})`);
    await context.close();
  }
  // Fallback: a browser without WebGL 2 draws on the CPU and says why.
  if (RENDERERS.includes("gl")) {
    console.log("fallback without WebGL 2");
    const context = await browser.newContext({ viewport: { width: 816, height: 900 } });
    const page = await context.newPage();
    await page.addInitScript(() => { delete window.WebGL2RenderingContext; });
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    await page.goto(`${base}/index.html`);
    await ready(page);
    await checkRenderer(page, "cpu");
    const f = await page.evaluate(() => [Number(document.body.dataset.frames || 0), document.body.dataset.error || null]);
    check(f[0] >= 1 && !f[1] && errors.length === 0, `the CPU fallback drew ${f[0]} frame(s) without errors`);
    await context.close();
  }
  // Context loss: the browser takes the WebGL context away without being
  // asked by the page (a driver reset, too many contexts, sleep) and gives
  // it back. Each state must return with exactly the pixels it had.
  if (RENDERERS.includes("gl")) {
    console.log("WebGL context loss and recovery");
    const context = await browser.newContext({ viewport: { width: 816, height: 900 } });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    // Chromium itself logs the loss at warning level; an error is ours.
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.goto(`${base}/index.html?renderer=gl`);
    await ready(page);
    await checkRenderer(page, "gl");
    const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 30000 });
    const state = async () => { await settle(); return page.evaluate(async () => JSON.stringify([await window.stavro.requestSummary(), await window.stavro.requestViewport()])); };
    const lose = async () => {
      await page.evaluate(() => {
        window.__lose = document.getElementById("chart").getContext("webgl2").getExtension("WEBGL_lose_context");
        window.__lose.loseContext();
      });
      await page.waitForFunction(() => document.querySelector(".area").dataset.gl === "lost", null, { timeout: 10000 });
    };
    const restore = async () => {
      const n = await page.evaluate(() => { const r = window.stavro.stats().glRecoveries; window.__lose.restoreContext(); return r; });
      await page.waitForFunction((r) => window.stavro.stats().glRecoveries > r || document.body.dataset.error, n, { timeout: 10000 });
      await settle();
    };
    const stroke = (id, y) => page.evaluate(([i, y0]) => {
      const l = ["control pen 1"];
      for (let k = 0; k <= 10; k++) l.push(`pointer ${i} pen ${k ? (k === 10 ? "up" : "move") : "down"} ${200 + 24 * k} ${y0 + 9 * Math.sin(k)} ${2 + k * 8}${k === 10 ? "" : ` p=${(0.1 + 0.08 * k).toFixed(2)}`}`);
      window.stavro.replay(l.join("\n"));
    }, [id, y]);
    // A second area with its own context, which must not notice.
    const other = await page.evaluate(() => window.stavro.createArea());
    await page.waitForFunction((i) => window.stavro.metrics(i).frames > 0, other, { timeout: 30000 });
    await settle();
    const otherPixels = () => page.evaluate(async (i) => {
      const c = await window.stavro.requestCapture(i);
      return Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", c.data)), (b) => b.toString(16).padStart(2, "0")).join("");
    }, other);
    const other0 = await otherPixels();

    await stroke(21, 260);
    await settle();
    const press = async (key) => { await page.evaluate(() => document.getElementById("chart").focus()); await page.keyboard.press(key); };
    await press("z");
    await settle();
    // Input while the context is gone is kept and drawn when it returns.
    const f0 = await capture(page);
    const n0 = JSON.parse(await state())[0].strokes.length;
    await lose();
    await stroke(22, 330);
    const text = await page.evaluate(() => document.getElementById("status").textContent);
    check(/lost the WebGL context/.test(text), `the page says so while it waits ("${text}")`);
    await restore();
    const n1 = JSON.parse(await state())[0].strokes.length;
    const f1 = await capture(page);
    check(n1 === n0 + 1 && !f1.data.equals(f0.data), `a stroke made during the loss is there after it (${n0} -> ${n1} strokes)`);
    const keys = [["ink at 125%", null], ["gallery", "g"], ["image board", "j"], ["desk", "d"], ["document", "7"]];
    const rows = [];
    for (const [name, key] of keys) {
      if (key) {
        await press(key);
        await page.waitForFunction(() => !document.body.dataset.idle || document.body.dataset.error, null, { timeout: 5000 }).catch(() => {});
      }
      const s0 = await state();
      const before = await capture(page);
      await lose();
      await restore();
      const after = await capture(page);
      const s1 = await state();
      const same = before.width === after.width && before.height === after.height && before.data.equals(after.data);
      const blank = before.data.every((b, i) => b === before.data[i % 4]);
      rows.push({ state: name, identical: same });
      check(same && !blank, `${name}: the frame after the loss is the frame before it (${before.width}x${before.height}, byte for byte${blank ? ", but blank" : ""})`);
      check(s0 === s1, `${name}: the ink and the viewport survive the loss`);
    }
    check((await otherPixels()) === other0, "the second area's context and pixels are untouched");
    const st = await page.evaluate(() => window.stavro.stats());
    check(st.glLosses === keys.length + 1 && st.glRecoveries === st.glLosses, `${st.glLosses} losses, ${st.glRecoveries} recoveries`);
    metrics["context-loss-gl"] = { losses: st.glLosses, recoveries: st.glRecoveries, states: rows };
    check(errors.length === 0, `no page errors (${errors.join("; ") || "none"})`);
    await context.close();
  }
  // Partial WebGL frames (`GlSurface::paint`), which the page draws only when
  // asked: the frame that partial repaints built up is the one a whole
  // repaint draws, byte for byte, also after a resize and on a new context. A frame that misses its damage must
  // show, or the comparison proves nothing.
  const differ = [];
  if (RENDERERS.includes("gl")) for (const dpr of [1, 1.25]) {
    console.log(`partial WebGL frames at devicePixelRatio ${dpr}`);
    const context = await browser.newContext({ viewport: { width: 816, height: 900 }, deviceScaleFactor: dpr });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.goto(`${base}/index.html?renderer=gl`);
    await ready(page);
    await checkRenderer(page, "gl");
    const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 30000 });
    const push = (text) => page.evaluate((t) => window.stavro.replay(t), text);
    const work = () => page.evaluate(() => window.stavro.metrics().work.frame);
    let id = 40;
    const stroke = async (y) => {
      id += 1;
      const l = ["control pen 1"];
      for (let k = 0; k <= 10; k++) l.push(`pointer ${id} pen ${k ? (k === 10 ? "up" : "move") : "down"} ${200 + 12 * k} ${y + 5 * Math.sin(k)} ${2 + k * 8}${k === 10 ? "" : " p=0.50"}`);
      await push(l.join("\n"));
      await settle();
    };
    // The kept frame, put back with nothing drawn.
    const keptFrame = async () => {
      await push("damage-off");
      const c = await capture(page);
      const w = await work();
      await push("damage-on");
      await settle();
      return [c, w];
    };
    // How many pixels differ, by how much at most, where, and the first few.
    const different = (a, b) => {
      if (a.width !== b.width || a.height !== b.height) return { pixels: -1 };
      const d = { pixels: 0, max: 0, box: [a.width, a.height, 0, 0], first: [] };
      for (let i = 0; i < a.data.length; i += 4) {
        if (a.data.readUInt32LE(i) === b.data.readUInt32LE(i)) continue;
        const [x, y] = [(i / 4) % a.width, Math.floor(i / 4 / a.width)];
        const [p, q] = [a, b].map((c) => [...c.data.subarray(i, i + 4)]);
        d.pixels += 1;
        d.max = Math.max(d.max, ...p.map((v, k) => Math.abs(v - q[k])));
        d.box = [Math.min(d.box[0], x), Math.min(d.box[1], y), Math.max(d.box[2], x), Math.max(d.box[3], y)];
        if (d.first.length < 4) d.first.push([x, y, p, q]);
      }
      return d;
    };
    const rows = [];
    // The default: whole frames, and no copy of them kept. The strokes below
    // are the control: they copy, and take the memory.
    const gpuBytes = () => page.evaluate(() => window.stavro.metrics().gpuResourceBytes);
    await settle();
    await stroke(140);
    await stroke(165);
    const plain = await work();
    const plainBytes = await gpuBytes();
    check(plain.presented_pixels > 0 && plain.repainted_pixels === plain.presented_pixels && plain.copied_pixels === 0, `by default a stroke repaints all ${plain.repainted_pixels} pixels and copies ${plain.copied_pixels}`);
    await push("partial-on");
    await stroke(190);
    const keptBytes = await gpuBytes();
    check(keptBytes >= plainBytes + 4 * plain.presented_pixels, `only partial frames keep a copy (${plainBytes} -> ${keptBytes} bytes on the GPU)`);
    for (const [i, state] of ["start", "resized", "new context"].entries()) {
      if (i === 1) {
        const n = await page.evaluate(() => window.stavro.metrics().frames);
        await page.setViewportSize({ width: 780, height: 860 });
        await page.waitForFunction((f) => window.stavro.metrics().frames > f, n, { timeout: 30000 });
      } else if (i === 2) {
        await page.evaluate(() => {
          window.__lose = document.getElementById("chart").getContext("webgl2").getExtension("WEBGL_lose_context");
          window.__lose.loseContext();
        });
        await page.waitForFunction(() => document.querySelector(".area").dataset.gl === "lost", null, { timeout: 10000 });
        await page.evaluate(() => window.__lose.restoreContext());
        await page.waitForFunction(() => window.stavro.stats().glRecoveries > 0 || document.body.dataset.error, null, { timeout: 10000 });
      }
      await settle();
      // The same places in every state, so that a place is not taken for one.
      for (const y of [200, 330, 460]) {
        const at = `${state}, y ${y}`;
        await stroke(y); // drawn whole, and kept
        await stroke(y + 25);
        const part = await work();
        const [kept, put] = await keptFrame();
        const whole = await capture(page);
        const full = await work();
        const again = different(whole, await capture(page));
        const pixels = whole.width * whole.height;
        const blank = whole.data.every((b, j) => b === whole.data[j % 4]);
        check(part.presented_pixels === pixels && full.repainted_pixels === pixels, `${at}: the counters know the canvas (${whole.width}x${whole.height})`);
        check(part.replays === 1 && part.repainted_pixels > 0 && part.repainted_pixels * 20 < pixels && part.copied_pixels === part.repainted_pixels + pixels, `${at}: a stroke repaints ${part.repainted_pixels} of ${pixels} pixels and copies ${part.copied_pixels}`);
        check(put.replays === 0 && put.glyph_runs === 0 && put.repainted_pixels === 0 && put.copied_pixels === pixels, `${at}: the kept frame is put back without drawing`);
        const wrong = different(kept, whole);
        console.log(`      ${at}: partial against whole ${JSON.stringify(wrong)}, whole against whole ${JSON.stringify(again)}`);
        // The control: a stroke whose damage is lost.
        await stroke(y + 50);
        await push("damage-off");
        await stroke(y + 75);
        const [stale] = await keptFrame();
        const missed = different(stale, await capture(page));
        check(missed.pixels > 0 && !blank, `${at}: a stroke whose damage is lost shows (${missed.pixels} pixels differ)`);
        rows.push({ state, y, partial: part, kept: put, whole: full, differing: wrong, whole_again: again, control_differing: missed.pixels });
      }
    }
    differ.push(...rows.filter((r) => r.differing.pixels !== 0).map((r) => `${r.state} y ${r.y} at ${dpr}`));
    metrics[`partial-gl-dpr${dpr}`] = rows;
    check(errors.length === 0, `no page errors (${errors.join("; ") || "none"})`);
    await context.close();
  }
  check(differ.length === 0, `partial WebGL frames are whole frames, byte for byte (not: ${differ.join(", ") || "none"})`);
  // The SDK's own fixtures on WebGL (web/src/sdk_check.rs): the caret, the
  // recording, and tiles after evictions and on a new context. They compare
  // pixels and counters with their own controls; one that fails panics.
  if (RENDERERS.includes("gl")) {
    console.log("the SDK's recording and tiles on WebGL");
    const context = await browser.newContext({ viewport: { width: 816, height: 900 } });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("crash", () => errors.push("the page crashed"));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.goto(`${base}/index.html?renderer=gl`);
    await ready(page);
    await checkRenderer(page, "gl");
    const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 30000 });
    const run = async (name) => {
      await page.evaluate((n) => { window.__sdk = null; window.stavro.hook(n).then((v) => { window.__sdk = v; }); }, name);
      const t0 = Date.now();
      const seconds = () => ((Date.now() - t0) / 1000).toFixed(1);
      try {
        await page.waitForFunction(() => window.__sdk || document.body.dataset.error, null, { timeout: 300000 });
        const [v, error] = await page.evaluate(() => [window.__sdk, document.body.dataset.error]);
        console.log(`  ${name} took ${seconds()} s${error ? `, page error: ${error}` : ""}`);
        return v;
      } catch (e) {
        // The check blocks the page, so a timeout is reported only once the
        // page is free again: a check that then has its result was slow.
        console.error(`  ${name} gave up after ${seconds()} s; page errors: ${errors.join("; ") || "none"}`);
        const state = page.evaluate(() => ({ finished: !!window.__sdk, error: document.body.dataset.error || null, gl: document.querySelector(".area").dataset.gl || null })).catch((x) => x.message);
        const blocked = new Promise((r) => setTimeout(r, 5000, "no answer in 5 s"));
        console.error("  page state: " + JSON.stringify(await Promise.race([state, blocked])));
        throw e;
      }
    };
    await settle();
    const page0 = await capture(page);
    const first = await run("sdk-check");
    check(first && first.pass && first.blinks.length === 3, "caret, recording and tiles up to the loss");
    for (const b of (first && first.blinks) || []) {
      check(b.whole_document.replays === 0 && b.whole.copied_pixels === 0 && b.control.replays + b.control.glyph_runs > b.whole.replays + b.whole.glyph_runs, `scale ${b.scale}: a warm caret blinks in whole frames without drawing the document or keeping a copy`);
      check(b.partial_document.replays === 0 && b.partial.copied_pixels > 0 && b.partial.repainted_pixels * 100 < b.whole.repainted_pixels, `scale ${b.scale}: in part it repaints ${b.partial.repainted_pixels} of ${b.whole.repainted_pixels} pixels`);
    }
    await settle();
    await page.evaluate(() => {
      window.__lose = document.getElementById("chart").getContext("webgl2").getExtension("WEBGL_lose_context");
      window.__lose.loseContext();
    });
    await page.waitForFunction(() => document.querySelector(".area").dataset.gl === "lost", null, { timeout: 10000 });
    await page.evaluate(() => window.__lose.restoreContext());
    await page.waitForFunction(() => window.stavro.stats().glRecoveries > 0 || document.body.dataset.error, null, { timeout: 10000 });
    await settle();
    const second = await run("sdk-check-lost");
    check(second && second.pass && second.tiles.length === 6, "tiles are painted again on the new context");
    for (const t of (second && second.tiles) || []) {
      check(t.evicted.evictions > 0 && t.evicted.painted > 0 && t.lost.painted > 0, `scale ${t.scale}: ${t.evicted.evictions} tiles evicted, ${t.evicted.painted} painted again, ${t.lost.painted} after the loss`);
    }
    await settle();
    check(page0.data.equals((await capture(page)).data), "the page draws its own frame again");
    metrics["sdk-gl"] = { first, second };
    check(errors.length === 0, `no page errors (${errors.join("; ") || "none"})`);
    await context.close();
  }
  // 4. Renderer parity: WebGL 2 against the CPU raster, pixel by pixel.
  if (RENDERERS.includes("gl") && RENDERERS.includes("cpu")) {
    const pixelReport = await rendererParity(lamp, ox, oy, scale);
    if (shots) fs.writeFileSync(path.join(shots, "renderer-parity.json"), JSON.stringify(pixelReport, null, 2));
    if (shots) {
      const t = pixelReport.tolerance;
      const lines = [`tolerance: flat max |d| <= ${t.flatMaxDelta}; at most ${t.edgeOffMax * 100}% of edge pixels over ${t.edgeTol} (${t.edgeOffMaxGallery * 100}% on the M4 gallery and the M5 board)`];
      for (const c of pixelReport.cases) lines.push(`dpr ${c.devicePixelRatio} ${c.state}: ${c.pass ? "pass" : "FAIL"}, ${c.differing}/${c.pixels} px differ, flat max |d| ${c.flatMaxDelta}, edge max |d| ${c.edgeMaxDelta}, edge mean |d| ${c.edgeMeanDelta}, edge over tol ${c.edgeOff}/${c.edge}`);
      fs.writeFileSync(path.join(shots, "renderer-parity.txt"), lines.join("\n") + "\n");
    }
    for (const r of pixelReport.cases) {
      check(r.sameSize && r.pass, `${r.state} at ratio ${r.devicePixelRatio}: WebGL 2 matches the CPU raster (flat max |d| ${r.flatMaxDelta}, ${r.edgeOff}/${r.edge} edge pixels over ${EDGE_TOL}, edge max |d| ${r.edgeMaxDelta})`);
    }
  }
  // 5. Motion (M2) with real keyboard and mouse input on the browser clock.
  for (const renderer of RENDERERS) for (const dpr of [1, 1.25]) {
    console.log(`motion (${renderer}) at devicePixelRatio ${dpr}`);
    const context = await browser.newContext({ viewport: { width: 816, height: 900 }, deviceScaleFactor: dpr });
    const page = await context.newPage();
    await page.addInitScript(() => {
      window.__raf = 0;
      const orig = window.requestAnimationFrame.bind(window);
      window.requestAnimationFrame = (cb) => { window.__raf += 1; return orig(cb); };
    });
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.goto(`${base}/index.html?renderer=${renderer}`);
    await ready(page);
    await checkRenderer(page, renderer);
    const cdp = await context.newCDPSession(page);
    const css = await page.evaluate(() => document.getElementById("chart").getBoundingClientRect().toJSON());
    const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 30000 });
    const motion = async () => { await settle(); return page.evaluate(() => window.stavro.requestMotion()); };
    const counters = () => page.evaluate(() => ({ raf: window.__raf, frames: Number(document.body.dataset.frames), frameMs: window.stavro.metrics().frameMs.length }));
    // Centre of the tile in client pixels.
    const centre = (v) => {
      const [ox, oy, k] = v.transform;
      return [css.x + ox + (v.home[0] + v.motion.position[0] + v.size / 2) * k, css.y + oy + (v.home[1] + v.motion.position[1] + v.size / 2) * k];
    };
    const mouse = (type, [x, y]) => cdp.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
    await page.evaluate(() => document.getElementById("chart").focus());

    // Five overlapping +100 moves about 50 ms apart.
    const c0 = await counters();
    const t0 = Date.now();
    for (let i = 0; i < 5; i++) {
      await page.keyboard.press("m");
      if (i < 4) await page.waitForTimeout(50);
    }
    let v = await motion();
    const settleMs = Date.now() - t0;
    const c1 = await counters();
    check(v.motion.position[0] === 500 && v.motion.position[1] === 0, `five overlapping +100 moves sum to exactly ${v.motion.position[0]}`);
    check(v.motion.active === 0 && v.motion.capacity === 0, `finished contributions folded and freed (active ${v.motion.active}, capacity ${v.motion.capacity})`);
    check(v.motion.finished === 5 && !v.animating, `completion fired ${v.motion.finished} times and frames stopped`);
    const frameMs = (await page.evaluate(() => window.stavro.metrics().frameMs)).slice(c0.frameMs, c1.frameMs);
    check(c1.frames - c0.frames >= 10, `the moves animated over ${c1.frames - c0.frames} frames`);
    // Reversed input: five -100 moves bring it back to exactly 0.
    for (let i = 0; i < 5; i++) {
      await page.keyboard.press("n");
      if (i < 4) await page.waitForTimeout(50);
    }
    v = await motion();
    check(v.motion.position[0] === 0 && v.motion.finished === 10, `reversed input returns to exactly ${v.motion.position[0]}`);

    // Drag, pause (no frames, no movement), release still, then a throw
    // caught mid-flight without a jump.
    let at = centre(v);
    await mouse("mousePressed", at);
    for (let i = 1; i <= 6; i++) await mouse("mouseMoved", [at[0] + 10 * i, at[1]]);
    v = await motion();
    check(v.motion.dragging, "the tile follows the drag");
    const held = v.motion.position[0];
    const p0 = await counters();
    await page.waitForTimeout(300);
    const p1 = await counters();
    v = await motion();
    check(p1.raf === p0.raf && p1.frames === p0.frames && v.motion.position[0] === held, `a paused drag stays still (${p1.raf - p0.raf} rAF requests, ${p1.frames - p0.frames} frames)`);
    await mouse("mouseReleased", [at[0] + 60, at[1]]);
    v = await motion();
    check(Math.abs(v.motion.position[0] - held) < 1e-9 && !v.motion.dragging, `a still release does not move the tile (${v.motion.position[0]} vs ${held})`);
    at = centre(v);
    // A gentle throw (312.5 px/s) so the tile is still within reach. As for
    // the touch flick below, the release velocity comes from the events' own
    // timestamps (a 100 ms window), so the gesture carries explicit CDP
    // timestamps: four moves 16 ms apart and the release at the last move.
    // (With real-clock waits a loaded machine leaves only the last move and
    // the release in the window, both at one place: velocity zero, no throw,
    // a correct product result but a failed check.) The wait keeps the first
    // stamp after everything above; the last stamp is not in the future.
    await page.waitForTimeout(100);
    // The throw lasts 400 ms, which a stall can outlast before a question
    // from here arrives. The page asks as it sees the release, so the answer
    // is the state right after that input, whatever the load.
    await page.evaluate(() => {
      window.__thrown = new Promise((done) => {
        document.getElementById("chart").addEventListener("pointerup", () => done(window.stavro.requestMotion()), { once: true });
      });
    });
    const t1 = Date.now() / 1000 - 0.064;
    const stamped = (type, [x, y], k) => cdp.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1, timestamp: t1 + 0.016 * k });
    await stamped("mousePressed", at, 0);
    for (let i = 1; i <= 4; i++) await stamped("mouseMoved", [at[0] + 5 * i, at[1]], i);
    await stamped("mouseReleased", [at[0] + 20, at[1]], 4);
    const thrown = await page.evaluate(() => window.__thrown);
    check(thrown.animating, "the release throws the tile into motion");
    await page.waitForTimeout(40);
    let before = await page.evaluate(() => window.stavro.requestMotion());
    for (const end = Date.now() + 5000; before.motion.position[0] <= thrown.motion.position[0] && Date.now() < end;) {
      await page.waitForTimeout(10);
      before = await page.evaluate(() => window.stavro.requestMotion());
    }
    check(before.motion.position[0] > thrown.motion.position[0], `the thrown tile moves on by itself (${(before.motion.position[0] - thrown.motion.position[0]).toFixed(3)} so far)`);
    // Grab it where it is now: the press lands on the tile and freezes it.
    at = centre(before);
    await mouse("mousePressed", at);
    v = await motion();
    const grabbed = v.motion.position[0];
    check(v.motion.dragging && v.motion.active === 0 && !v.animating, "the catch takes the tile and stops its motion");
    await page.waitForTimeout(150);
    v = await motion();
    check(v.motion.position[0] === grabbed, "the caught tile stays under the pointer");
    await mouse("mouseMoved", [at[0] + 10, at[1]]);
    v = await motion();
    check(Math.abs(v.motion.position[0] - (grabbed + 10 / v.transform[2])) < 1e-6, `no jump after the catch: the tile moves with the pointer (${(v.motion.position[0] - grabbed).toFixed(3)})`);
    await mouse("mouseReleased", [at[0] + 10, at[1]]);
    await motion();

    // Two idle seconds: no requestAnimationFrame requests, no frames.
    const i0 = await counters();
    await page.waitForTimeout(IDLE_MS);
    const i1 = await counters();
    const m = await page.evaluate(() => window.stavro.metrics());
    metrics[`motion-${renderer}-dpr${dpr}`] = {
      renderer,
      devicePixelRatio: dpr,
      sum: 500,
      settle_ms_from_first_key: settleMs,
      animation_frames: c1.frames - c0.frames,
      frame_ms: stats(frameMs),
      idle_seconds: IDLE_MS / 1000,
      idle_raf_requests: i1.raf - i0.raf,
      idle_frames_drawn: i1.frames - i0.frames,
      wasm_heap_mb: Math.round(m.wasmHeapBytes / 1048.576) / 1000,
      js_heap_mb: m.jsHeapUsedBytes == null ? null : Math.round(m.jsHeapUsedBytes / 1048.576) / 1000,
    };
    console.log("  motion metrics " + JSON.stringify(metrics[`motion-${renderer}-dpr${dpr}`]));
    check(i1.raf === i0.raf && i1.frames === i0.frames, `idle after motion: ${i1.raf - i0.raf} requestAnimationFrame requests and ${i1.frames - i0.frames} frames in ${IDLE_MS / 1000} s`);
    check(errors.length === 0, `no page errors (${errors.join("; ") || "none"})`);
    await context.close();
  }
  // 6. Viewport (M3) on each renderer with real browser input: the shared
  // acceptance suite inside this wasm build, five ctrl-wheel zoom samples
  // about one cursor (each with its own fractional factor), five exact 1.1
  // samples through the input queue, arrow-key scrolls, a plain-wheel pan,
  // a two-finger touch pinch about its midpoint, a touch flick caught by a
  // touch-down, and two idle seconds without an animation frame.
  for (const renderer of RENDERERS) for (const dpr of [1, 1.25]) {
    console.log(`viewport (${renderer}) at devicePixelRatio ${dpr}`);
    const context = await browser.newContext({ viewport: { width: 816, height: 900 }, deviceScaleFactor: dpr, hasTouch: true });
    const page = await context.newPage();
    await pacedClock(page);
    await page.addInitScript(() => {
      window.__raf = 0;
      const orig = window.requestAnimationFrame.bind(window);
      window.requestAnimationFrame = (cb) => { window.__raf += 1; return orig(cb); };
    });
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.goto(`${base}/index.html?renderer=${renderer}`);
    await ready(page);
    await checkRenderer(page, renderer);
    const cdp = await context.newCDPSession(page);
    const css = await page.evaluate(() => document.getElementById("chart").getBoundingClientRect().toJSON());
    const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 30000 });
    const vp = async () => { await settle(); return page.evaluate(() => window.stavro.requestViewport()); };
    const peek = () => page.evaluate(() => window.stavro.requestViewport());
    const counters = () => page.evaluate(() => ({ raf: window.__raf, frames: Number(document.body.dataset.frames), frameMs: window.stavro.metrics().frameMs.length, latency: window.stavro.metrics().latencyMs.length }));
    const toPage = (v, [x, y]) => [(x - v.offset[0]) / v.scale, (y - v.offset[1]) / v.scale];
    const toView = (v, [x, y]) => [v.offset[0] + x * v.scale, v.offset[1] + y * v.scale];
    const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
    await page.evaluate(() => document.getElementById("chart").focus());

    // The shared acceptance suite, run by this wasm build.
    const suite = await page.evaluate(() => window.stavro.requestViewportCheck());
    check(suite.pass === true, `the shared viewport suite passes in the browser (${suite.error || "pass"})`);
    check(suite.five_zooms.every((r) => r.scale === 1.1 * 1.1 * 1.1 * 1.1 * 1.1), "five 10% zooms give the exact product on every schedule");

    // Five real ctrl-wheel samples 50 ms apart about one cursor.
    const cursor = [400, 420];
    let v = await vp();
    const c0 = await counters();
    // The anchor is where the page saw the wheel (Chromium reports integer
    // client coordinates, and the canvas may sit at a fractional offset).
    await page.evaluate(() => {
      const el = document.getElementById("chart");
      window.__wheelAt = [];
      el.addEventListener("wheel", (e) => { const r = el.getBoundingClientRect(); window.__wheelAt.push([e.clientX - r.left, e.clientY - r.top, e.deltaY]); });
    });
    // exp(-d/100) = 1.1 up to rounding; Chromium divides CDP wheel deltas by
    // the device pixel ratio.
    const d = -100 * Math.log(1.1) * dpr;
    for (let i = 0; i < 5; i++) {
      await cdp.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: css.x + cursor[0], y: css.y + cursor[1], deltaX: 0, deltaY: d, modifiers: 2 });
      if (i < 4) await page.waitForTimeout(50);
    }
    const seen = await page.evaluate(() => window.__wheelAt);
    check(seen.length === 5 && seen.every((p) => p[0] === seen[0][0] && p[1] === seen[0][1]), `five wheel samples at one anchor (${JSON.stringify(seen[0])})`);
    cursor.splice(0, 2, seen[0][0], seen[0][1]);
    // Chromium rounds the dispatched delta; the expected zoom is the product
    // of the factors the page computed from the deltas it received.
    const expected = seen.reduce((s, p) => s * Math.exp(-p[2] * 0.01), 1);
    const page0 = toPage(v, cursor);
    let drift = 0;
    for (;;) {
      const p = await peek();
      drift = Math.max(drift, dist(toView(p, page0), cursor));
      if (p.settled && !p.animating) break;
      await page.waitForTimeout(10);
    }
    v = await vp();
    const c1 = await counters();
    const v_wheel = v.scale;
    check(Math.abs(v.scale - expected) < 1e-12 && Math.abs(v.scale - 1.61051) < 1e-4, `five ctrl-wheel samples zoom to ${(v.scale * 100).toFixed(4)}% (the product of the received factors, ${expected}; deltaY ${seen[0][2]})`);
    check(drift < 1e-6, `the document point under the cursor stays put while the zoom eases (worst ${drift.toExponential(2)} CSS px)`);
    check(c1.frames - c0.frames >= 5, `the zoom eased over ${c1.frames - c0.frames} frames`);
    const zoomFrames = (await page.evaluate(() => window.stavro.metrics().frameMs)).slice(c0.frameMs, c1.frameMs);

    // Back home, then five exact 1.1 samples through the same input queue.
    await page.keyboard.press("0");
    v = await vp();
    check(v.scale === 1 && v.offset[0] === v.offset[1] && v.target_scale === 1, `0 returns to exactly 100% (${v.scale}, ${v.offset})`);
    const home = v.offset;
    await page.evaluate((c) => {
      const t = performance.now();
      window.stavro.replay([0, 1, 2, 3, 4].map((i) => `zoom ${c[0]} ${c[1]} 1.1 ${t + 50 * i}`).join("\n"));
    }, cursor);
    v = await vp();
    check(v.scale === 1.1 * 1.1 * 1.1 * 1.1 * 1.1, `five exact 1.1 samples end at ${v.scale} (1.1^5 = 1.61051)`);
    check(dist(toView(v, [(cursor[0] - home[0]), (cursor[1] - home[1])]), cursor) < 1e-9, "and keep the cursor's document point");

    // Arrow keys scroll by exact steps at this zoom; a plain wheel pans at once.
    const s0 = v.offset;
    for (let i = 0; i < 3; i++) await page.keyboard.press("ArrowDown");
    v = await vp();
    check(Math.abs(v.offset[1] - (s0[1] - 120)) < 1e-9 && v.offset[0] === s0[0], `three arrow scrolls while zoomed move 120 CSS px (${(s0[1] - v.offset[1]).toFixed(6)})`);
    const w0 = v.offset;
    await cdp.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: css.x + cursor[0], y: css.y + cursor[1], deltaX: 0, deltaY: 60 * dpr });
    v = await peek();
    check(v.offset[1] === w0[1] - 60 && v.settled, `a pixel wheel pans 60 CSS px at once (${w0[1] - v.offset[1]})`);

    // Two-finger touch pinch: the midpoint's document point stays put.
    await page.keyboard.press("0");
    v = await vp();
    const touch = (type, pts) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: pts.map(([x, y], i) => ({ x: css.x + x, y: css.y + y, id: i })) });
    await page.evaluate(() => {
      const el = document.getElementById("chart");
      window.__downAt = [];
      el.addEventListener("pointerdown", (e) => { const r = el.getBoundingClientRect(); window.__downAt.push([e.clientX - r.left, e.clientY - r.top]); });
    });
    await touch("touchStart", [[350, 400]]);
    // The midpoint as the page sees it (touch coordinates are whole CSS px).
    const [seenDown] = await page.evaluate(() => window.__downAt);
    const mid = [400 + seenDown[0] - 350, 400 + seenDown[1] - 400];
    const pinchPage = toPage(v, mid);
    await touch("touchStart", [[350, 400], [450, 400]]);
    for (let i = 1; i <= 5; i++) await touch("touchMove", [[350 - 10 * i, 400], [450 + 10 * i, 400]]);
    await touch("touchEnd", []);
    v = await vp();
    check(Math.abs(v.scale - 2) < 1e-9, `a two-finger spread from 100 to 200 CSS px zooms to ${(v.scale * 100).toFixed(3)}%`);
    check(dist(toView(v, pinchPage), mid) < 1e-6, `the pinch midpoint keeps its document point (${dist(toView(v, pinchPage), mid).toExponential(2)})`);

    // A one-finger flick glides; a touch-down catches it where it is shown.
    const f0 = v.offset;
    // The release velocity comes from the events' own timestamps (a 100 ms
    // window), so the flick carries explicit CDP timestamps: five moves 16 ms
    // apart and the release at the last move, whatever the runner's load does
    // to the real gaps between the calls. (With real-clock waits a stall of
    // over 100 ms before touchEnd leaves one sample in the window: velocity
    // zero, no glide, a correct product result but a flaky check.) The
    // gesture is stamped in the recent past so no stamp is in the future and
    // none precedes the pinch above.
    // The glide lasts about a second, which a stall can outlast before a
    // question or the catching touch from here arrives, so the engine's clock
    // is paced and stands still 200 ms into it until the touch is down.
    const GLIDE_MS = 200;
    const flick = async (rest = 0) => {
      await page.waitForTimeout(150 + rest);
      const t0 = Date.now() / 1000 - 0.13 - rest / 1000;
      const stamped = (type, pts, k, late = 0) => cdp.send("Input.dispatchTouchEvent", { type, timestamp: t0 + 0.016 * k + late, touchPoints: pts.map(([x, y], i) => ({ x: css.x + x, y: css.y + y, id: i })) });
      await pace(page, FRAME_MS, GLIDE_MS);
      await stamped("touchStart", [[300, 600]], 0);
      for (let i = 1; i <= 5; i++) await stamped("touchMove", [[300, 600 - 20 * i]], i);
      await stamped("touchEnd", [], 5, rest / 1000);
    };
    const glides = (p, from) => p.animating && p.offset[1] < from.offset[1] - 100;
    await flick();
    await paceSpent(page);
    const gliding = await peek();
    check(glides(gliding, v), `the release keeps gliding (${(f0[1] - gliding.offset[1]).toFixed(1)} CSS px so far)`);
    await touch("touchStart", [[600, 300]]);
    const caught = await peek();
    await unpace(page);
    await page.waitForTimeout(150);
    const held = await vp();
    await touch("touchEnd", []);
    const after = await vp();
    check(!held.animating && held.offset[1] === caught.offset[1] && after.offset[1] === caught.offset[1], `a touch-down catches the glide and it stays (${caught.offset[1].toFixed(3)})`);
    check(after.selected === v.selected, "the catching tap does not change the selection");
    // Negative controls: a glide no touch catches is not where it was, and
    // the same moves released after a 200 ms rest do not glide.
    await flick();
    await paceSpent(page);
    const free = await peek();
    await unpace(page);
    await page.waitForTimeout(150);
    const ran = await vp();
    check(glides(free, after) && ran.offset[1] < free.offset[1], `without a touch-down the glide runs on (${(free.offset[1] - ran.offset[1]).toFixed(1)} CSS px)`);
    await flick(200);
    const rested = await peek();
    await unpace(page);
    const still = await vp();
    check(!glides(rested, ran) && !rested.animating && Math.abs(ran.offset[1] - still.offset[1] - 100) < 1e-6, `a release after a rest does not glide (${(ran.offset[1] - still.offset[1]).toFixed(1)} CSS px, the drag alone)`);

    // Two idle seconds after navigation: no rAF requests, no frames.
    await settle();
    const i0 = await counters();
    await page.waitForTimeout(IDLE_MS);
    const i1 = await counters();
    const m = await page.evaluate(() => window.stavro.metrics());
    metrics[`viewport-${renderer}-dpr${dpr}`] = {
      renderer,
      devicePixelRatio: dpr,
      wheel_zoom_scale: v_wheel,
      exact_scale: 1.1 * 1.1 * 1.1 * 1.1 * 1.1,
      anchor_drift_css_px: drift,
      zoom_frames: c1.frames - c0.frames,
      zoom_frame_ms: stats(zoomFrames),
      input_latency_ms: stats(m.latencyMs),
      input_latency: latency(m.latencyMs, m.latencyKinds),
      idle_seconds: IDLE_MS / 1000,
      idle_raf_requests: i1.raf - i0.raf,
      idle_frames_drawn: i1.frames - i0.frames,
      wasm_heap_mb: Math.round(m.wasmHeapBytes / 1048.576) / 1000,
      js_heap_mb: m.jsHeapUsedBytes == null ? null : Math.round(m.jsHeapUsedBytes / 1048.576) / 1000,
      suite_continuous_settle_after_last_ms: suite.continuous.map((c) => [c.schedule, c.settle_after_last_ms]),
    };
    console.log("  viewport metrics " + JSON.stringify(metrics[`viewport-${renderer}-dpr${dpr}`]));
    check(i1.raf === i0.raf && i1.frames === i0.frames, `idle after navigation: ${i1.raf - i0.raf} requestAnimationFrame requests and ${i1.frames - i0.frames} frames in ${IDLE_MS / 1000} s`);
    check(errors.length === 0, `no page errors (${errors.join("; ") || "none"})`);
    await context.close();
  }

  // 7. Paths (M4) on each renderer.
  for (const renderer of RENDERERS) for (const dpr of [1, 1.25]) {
    console.log(`paths (${renderer}) at devicePixelRatio ${dpr}`);
    const context = await browser.newContext({ viewport: { width: 816, height: 900 }, deviceScaleFactor: dpr });
    const page = await context.newPage();
    await pacedClock(page);
    await page.addInitScript(() => {
      window.__raf = 0;
      const orig = window.requestAnimationFrame.bind(window);
      window.requestAnimationFrame = (cb) => { window.__raf += 1; return orig(cb); };
    });
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.goto(`${base}/index.html?renderer=${renderer}`);
    await ready(page);
    await checkRenderer(page, renderer);
    const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 30000 });
    const counters = () => page.evaluate(() => ({ raf: window.__raf, frames: Number(document.body.dataset.frames), frameMs: window.stavro.metrics().frameMs.length }));
    await page.evaluate(() => document.getElementById("chart").focus());

    const t0 = Date.now();
    const suite = await page.evaluate(() => window.stavro.requestPathsCheck());
    const suiteMs = Date.now() - t0;
    check(suite.pass === true, `the shared vector path suite passes in the browser (${suite.error || "pass"})`);
    if (shots && dpr === 1) fs.writeFileSync(path.join(shots, `m4-paths-check-${renderer}.json`), JSON.stringify(suite, null, 2));

    await settle();
    const before = await page.evaluate(() => window.stavro.requestViewport());
    const press = async (key) => {
      await page.keyboard.press(key);
      await page.waitForFunction(() => !document.body.dataset.idle || document.body.dataset.error, null, { timeout: 5000 }).catch(() => {});
      await settle();
    };
    await pace(page);
    const c0 = await counters();
    await press("g");
    const c1 = await counters();
    const at = await page.evaluate(() => window.stavro.requestViewport());
    check(at.scale === 1 && at.offset[1] < before.offset[1] - 500 && !at.animating, `G eases down to the gallery and settles (offset ${at.offset.map((x) => x.toFixed(1))})`);
    const m = await page.evaluate(() => window.stavro.metrics());
    const easeFrames = m.frameMs.slice(c0.frameMs);
    check(c1.frames - c0.frames > 2, `the ease draws frames (${c1.frames - c0.frames})`);
    await unpace(page);
    if (shots) await page.screenshot({ path: path.join(shots, `web-${renderer}-dpr${dpr}-gallery.png`) });
    // Negative control: an ease that jumps to its end fails that count.
    await press("0");
    await pace(page, JUMP_MS, JUMP_MS);
    const j0 = await counters();
    await press("g");
    const j1 = await counters();
    await unpace(page);
    const jumped = await page.evaluate(() => window.stavro.requestViewport());
    check(jumped.offset[1] === at.offset[1] && j1.frames > j0.frames && !(j1.frames - j0.frames > 2), `the frame count tells a jump from an ease (a jump to the gallery draws ${j1.frames - j0.frames})`);

    const i0 = await counters();
    await page.waitForTimeout(IDLE_MS);
    const i1 = await counters();
    metrics[`paths-${renderer}-dpr${dpr}`] = {
      renderer,
      devicePixelRatio: dpr,
      suite_ms: suiteMs,
      suite_reference: suite.reference,
      gallery_ease_frames: c1.frames - c0.frames,
      gallery_frame_ms: stats(easeFrames),
      // The G press is this page's only user input (the suite is a test hook).
      input_latency: latency(m.latencyMs, m.latencyKinds),
      idle_seconds: IDLE_MS / 1000,
      idle_raf_requests: i1.raf - i0.raf,
      idle_frames_drawn: i1.frames - i0.frames,
      wasm_heap_mb: Math.round(m.wasmHeapBytes / 1048.576) / 1000,
      js_heap_mb: m.jsHeapUsedBytes == null ? null : Math.round(m.jsHeapUsedBytes / 1048.576) / 1000,
    };
    console.log("  paths metrics " + JSON.stringify(metrics[`paths-${renderer}-dpr${dpr}`]));
    check(i1.raf === i0.raf && i1.frames === i0.frames, `idle on the gallery: ${i1.raf - i0.raf} requestAnimationFrame requests and ${i1.frames - i0.frames} frames in ${IDLE_MS / 1000} s`);
    check(errors.length === 0, `no page errors (${errors.join("; ") || "none"})`);
    await context.close();
  }

  // 8. Images (M5) on each renderer.
  for (const renderer of RENDERERS) for (const dpr of [1, 1.25]) {
    console.log(`images (${renderer}) at devicePixelRatio ${dpr}`);
    const context = await browser.newContext({ viewport: { width: 816, height: 900 }, deviceScaleFactor: dpr });
    const page = await context.newPage();
    await pacedClock(page);
    await page.addInitScript(() => {
      window.__raf = 0;
      const orig = window.requestAnimationFrame.bind(window);
      window.requestAnimationFrame = (cb) => { window.__raf += 1; return orig(cb); };
    });
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.goto(`${base}/index.html?renderer=${renderer}`);
    await ready(page);
    await checkRenderer(page, renderer);
    const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 30000 });
    const counters = () => page.evaluate(() => ({ raf: window.__raf, frames: Number(document.body.dataset.frames), frameMs: window.stavro.metrics().frameMs.length }));
    const press = async (key) => {
      await page.keyboard.press(key);
      await page.waitForFunction(() => !document.body.dataset.idle || document.body.dataset.error, null, { timeout: 5000 }).catch(() => {});
      await settle();
    };
    const images = () => page.evaluate(() => window.stavro.requestImages());
    await page.evaluate(() => document.getElementById("chart").focus());

    const t0 = Date.now();
    const suite = await page.evaluate(() => window.stavro.requestImagesCheck());
    const suiteMs = Date.now() - t0;
    check(suite.pass === true, `the shared image/offscreen suite passes in the browser (${suite.error || "pass"})`);
    if (shots && dpr === 1) fs.writeFileSync(path.join(shots, `m5-images-check-${renderer}.json`), JSON.stringify(suite, null, 2));

    await settle();
    const s0 = await images();
    check(s0.offscreen.renders === 0, `no offscreen render while the board is out of view (${s0.offscreen.renders})`);
    await press("g");
    await press("j");
    const s1 = await images();
    check(s1.board_shown && s1.board.cached && !s1.animating, `J brings the board into view with its page caches (renders ${s1.offscreen.renders})`);
    check(s1.offscreen.renders === 2 && s1.offscreen.surfaces_created === 2, `the page and annotation caches render once each (${JSON.stringify(s1.offscreen)})`);
    await pace(page);
    const c0 = await counters();
    await press("y");
    const c1 = await counters();
    await unpace(page);
    const s2 = await images();
    const m = await page.evaluate(() => window.stavro.metrics());
    const slideFrames = m.frameMs.slice(c0.frameMs);
    check(s2.board.slide > s1.board.slide, `Y slides the cached page (${s1.board.slide} -> ${s2.board.slide})`);
    check(c1.frames - c0.frames > 2, `the slide draws frames (${c1.frames - c0.frames})`);
    check(
      s2.board.layouts === s1.board.layouts && s2.board.page_renders === s1.board.page_renders && s2.board.annotation_renders === s1.board.annotation_renders,
      `moving the cached page repeats no text layout or painting (${JSON.stringify(s1.board)} -> ${JSON.stringify(s2.board)})`,
    );
    check(s2.offscreen.renders === s1.offscreen.renders && s2.offscreen.surfaces_created === s1.offscreen.surfaces_created, `the slide renders nothing offscreen and allocates no surface`);
    check(s2.board.cached_draws - s1.board.cached_draws >= c1.frames - c0.frames, `every slide frame draws the cached page (${s2.board.cached_draws - s1.board.cached_draws} draws, ${c1.frames - c0.frames} frames)`);
    check(s2.readbacks === s1.readbacks && s2.readbacks === 0, `no GPU-to-CPU readback (${s2.readbacks})`);
    await press("w");
    const s3 = await images();
    check(
      s3.board.annotation_refreshes === s2.board.annotation_refreshes + 1 && s3.board.page_refreshes === s2.board.page_refreshes,
      `editing the annotation refreshes it alone (${s2.board.annotation_refreshes} -> ${s3.board.annotation_refreshes} annotation, page ${s3.board.page_refreshes})`,
    );
    check(s3.offscreen.surfaces_created === s2.offscreen.surfaces_created && s3.offscreen.surfaces_reused === s2.offscreen.surfaces_reused + 1, `the edit re-renders into its recycled surface (${JSON.stringify(s3.offscreen)})`);
    if (shots) await page.screenshot({ path: path.join(shots, `web-${renderer}-dpr${dpr}-board.png`) });
    // Negative control: a slide that jumps to its end fails the frame count.
    const n0 = await images();
    await pace(page, JUMP_MS, JUMP_MS);
    const j0 = await counters();
    await press("y");
    const j1 = await counters();
    await unpace(page);
    const n1 = await images();
    check(n1.board.slide !== n0.board.slide && j1.frames > j0.frames && !(j1.frames - j0.frames > 2), `the frame count tells a jump from a slide (${n0.board.slide} -> ${n1.board.slide} in ${j1.frames - j0.frames} frames)`);

    const i0 = await counters();
    await page.waitForTimeout(IDLE_MS);
    const i1 = await counters();
    const m2 = await page.evaluate(() => window.stavro.metrics());
    metrics[`images-${renderer}-dpr${dpr}`] = {
      renderer,
      devicePixelRatio: dpr,
      suite_ms: suiteMs,
      suite_reference: suite.reference,
      cache_scale: s3.board.cache_scale,
      slide_frames: c1.frames - c0.frames,
      slide_frame_ms: stats(slideFrames),
      offscreen: s3.offscreen,
      readbacks: s3.readbacks,
      gpu_resources: s3.gpu_resources,
      // G, J, Y and W are this page's user input (the suite is a test hook).
      input_latency: latency(m2.latencyMs, m2.latencyKinds),
      idle_seconds: IDLE_MS / 1000,
      idle_raf_requests: i1.raf - i0.raf,
      idle_frames_drawn: i1.frames - i0.frames,
      wasm_heap_mb: Math.round(m2.wasmHeapBytes / 1048.576) / 1000,
      js_heap_mb: m2.jsHeapUsedBytes == null ? null : Math.round(m2.jsHeapUsedBytes / 1048.576) / 1000,
    };
    console.log("  images metrics " + JSON.stringify(metrics[`images-${renderer}-dpr${dpr}`]));
    check(i1.raf === i0.raf && i1.frames === i0.frames, `idle on the board: ${i1.raf - i0.raf} requestAnimationFrame requests and ${i1.frames - i0.frames} frames in ${IDLE_MS / 1000} s`);
    check(errors.length === 0, `no page errors (${errors.join("; ") || "none"})`);
    await context.close();
  }

  // 9. Nested views (M6) on each renderer.
  for (const renderer of RENDERERS) for (const dpr of [1, 1.25]) {
    console.log(`nested views (${renderer}) at devicePixelRatio ${dpr}`);
    const context = await browser.newContext({ viewport: { width: 816, height: 900 }, deviceScaleFactor: dpr });
    const page = await context.newPage();
    await pacedClock(page);
    await page.addInitScript(() => {
      window.__raf = 0;
      const orig = window.requestAnimationFrame.bind(window);
      window.requestAnimationFrame = (cb) => { window.__raf += 1; return orig(cb); };
    });
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.goto(`${base}/index.html?renderer=${renderer}`);
    await ready(page);
    await checkRenderer(page, renderer);
    const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 30000 });
    const counters = () => page.evaluate(() => ({ raf: window.__raf, frames: Number(document.body.dataset.frames), frameMs: window.stavro.metrics().frameMs.length }));
    const press = async (key) => {
      await page.keyboard.press(key);
      await page.waitForFunction(() => !document.body.dataset.idle || document.body.dataset.error, null, { timeout: 5000 }).catch(() => {});
      await settle();
    };
    const nested = () => page.evaluate(() => window.stavro.requestNested());
    await page.evaluate(() => document.getElementById("chart").focus());

    const t0 = Date.now();
    const suite = await page.evaluate(() => window.stavro.requestNestedCheck());
    const suiteMs = Date.now() - t0;
    check(suite.pass === true, `the shared nested-view suite passes in the browser (${suite.error || "pass"})`);
    if (shots && dpr === 1) fs.writeFileSync(path.join(shots, `m6-nested-check-${renderer}.json`), JSON.stringify(suite, null, 2));

    await settle();
    await press("g");
    await press("j");
    await press("d");
    const s1 = await nested();
    check(s1.desk_shown && s1.desk && !s1.animating, `D brings the desk into view (renders ${JSON.stringify(s1.desk && s1.desk.refreshes)})`);
    check(s1.desk.refreshes.every((n) => n >= 1), `each cached child rendered its cache (${JSON.stringify(s1.desk.refreshes)})`);
    const css = await page.evaluate(() => document.getElementById("chart").getBoundingClientRect().toJSON());
    const at = (p) => [css.x + p[0], css.y + p[1]];
    const pts = s1.desk.points;
    const unit = s1.desk.unit;
    const doc = s1.transform;

    // Click the chart pane: it takes focus; an arrow key scrolls the pane,
    // not the document.
    await page.mouse.click(...at(pts.chart));
    await settle();
    const s2 = await nested();
    check(s2.desk.focus === "chart", `a click on the chart pane focuses it (${s2.desk.focus})`);
    await press("ArrowDown");
    const s3 = await nested();
    check(s3.desk.pane[1] !== s2.desk.pane[1] && JSON.stringify(s3.transform) === JSON.stringify(doc), `ArrowDown scrolls the focused pane (${s2.desk.pane[1]} -> ${s3.desk.pane[1]}), not the document`);
    check(s3.desk.refreshes[1] === s2.desk.refreshes[1] && s3.desk.refreshes[2] === s2.desk.refreshes[2], `the pane's update leaves the drawing and preview caches alone (${JSON.stringify(s2.desk.refreshes)} -> ${JSON.stringify(s3.desk.refreshes)})`);

    // A real mouse stroke on the drawing.
    const [px, py] = at(pts.pad);
    await page.mouse.move(px, py);
    await page.mouse.down();
    for (let i = 1; i <= 6; i++) await page.mouse.move(px + 12 * unit * i, py + 9 * unit * i);
    await page.mouse.up();
    await settle();
    const s4 = await nested();
    check(s4.desk.pad_strokes === s3.desk.pad_strokes + 1 && s4.desk.focus === "pad", `a mouse stroke on the drawing lands there (${s4.desk.pad_strokes} strokes, focus ${s4.desk.focus})`);
    check(s4.desk.refreshes[0] === s3.desk.refreshes[0] && s4.desk.refreshes[2] === s3.desk.refreshes[2] && s4.desk.refreshes[1] > s3.desk.refreshes[1], `the stroke refreshes only the drawing's cache (${JSON.stringify(s3.desk.refreshes)} -> ${JSON.stringify(s4.desk.refreshes)})`);
    check(s4.offscreen.surfaces_created === s3.offscreen.surfaces_created, `into its recycled surface (${JSON.stringify(s4.offscreen)})`);

    // A drag the drawing captures, carried over the chart pane, cancelled
    // by focus loss.
    await page.mouse.move(...at(pts.pad_edge));
    await page.mouse.down();
    await page.mouse.move(...at(pts.chart), { steps: 4 });
    await settle();
    const s5 = await nested();
    check(JSON.stringify(s5.desk.captures) === '["pad"]' && s5.desk.pad_open, `the drawing holds the drag over the chart (${JSON.stringify(s5.desk.captures)})`);
    check(JSON.stringify(s5.desk.pane) === JSON.stringify(s4.desk.pane), "the chart pane under the captured drag did not move");
    await page.evaluate(() => window.dispatchEvent(new Event("blur")));
    await settle();
    const s6 = await nested();
    await page.mouse.up();
    await settle();
    const s7 = await nested();
    check(s6.desk.captures.length === 0 && !s6.desk.pad_open && s6.desk.pad_strokes === s4.desk.pad_strokes && s6.desk.pad_cancelled === s4.desk.pad_cancelled + 1, `focus loss cancels the captured drag cleanly (captures ${s6.desk.captures.length}, strokes ${s6.desk.pad_strokes})`);
    check(s7.desk.pad_strokes === s6.desk.pad_strokes && JSON.stringify(s7.desk.pane) === JSON.stringify(s4.desk.pane), "the release after the cancel reaches no child");

    // F slides the page: every child moves with it from its cache.
    await pace(page);
    const c0 = await counters();
    await press("f");
    const c1 = await counters();
    await unpace(page);
    const s8 = await nested();
    const m = await page.evaluate(() => window.stavro.metrics());
    const slideFrames = m.frameMs.slice(c0.frameMs);
    check(s8.desk.slide > s7.desk.slide, `F slides the page (${s7.desk.slide} -> ${s8.desk.slide})`);
    check(c1.frames - c0.frames > 2, `the slide draws frames (${c1.frames - c0.frames})`);
    check(JSON.stringify(s8.desk.refreshes) === JSON.stringify(s7.desk.refreshes) && s8.desk.layouts === s7.desk.layouts, `the slide re-renders no child (${JSON.stringify(s8.desk.refreshes)})`);
    check(s8.offscreen.renders === s7.offscreen.renders && s8.offscreen.surfaces_created === s7.offscreen.surfaces_created, "the slide renders nothing offscreen and allocates no surface");
    check(s8.desk.cached_draws - s7.desk.cached_draws >= 3 * (c1.frames - c0.frames), `every slide frame draws the three cached children (${s8.desk.cached_draws - s7.desk.cached_draws} draws, ${c1.frames - c0.frames} frames)`);
    check(s8.readbacks === 0, `no GPU-to-CPU readback (${s8.readbacks})`);
    if (shots) await page.screenshot({ path: path.join(shots, `web-${renderer}-dpr${dpr}-desk.png`) });
    // Negative control: a slide that jumps to its end fails the frame count.
    const n0 = await nested();
    await pace(page, JUMP_MS, JUMP_MS);
    const j0 = await counters();
    await press("f");
    const j1 = await counters();
    await unpace(page);
    const n1 = await nested();
    check(n1.desk.slide !== n0.desk.slide && j1.frames > j0.frames && !(j1.frames - j0.frames > 2), `the frame count tells a jump from a slide (${n0.desk.slide} -> ${n1.desk.slide} in ${j1.frames - j0.frames} frames)`);

    const i0 = await counters();
    await page.waitForTimeout(IDLE_MS);
    const i1 = await counters();
    const m2 = await page.evaluate(() => window.stavro.metrics());
    metrics[`nested-${renderer}-dpr${dpr}`] = {
      renderer,
      devicePixelRatio: dpr,
      suite_ms: suiteMs,
      suite_reference: suite.reference,
      slide_frames: c1.frames - c0.frames,
      slide_frame_ms: stats(slideFrames),
      refreshes: s8.desk.refreshes,
      offscreen: s8.offscreen,
      readbacks: s8.readbacks,
      // G, J, D, the clicks, ArrowDown, the drags and F are this page's
      // user input (the suite is a test hook).
      input_latency: latency(m2.latencyMs, m2.latencyKinds),
      idle_seconds: IDLE_MS / 1000,
      idle_raf_requests: i1.raf - i0.raf,
      idle_frames_drawn: i1.frames - i0.frames,
      wasm_heap_mb: Math.round(m2.wasmHeapBytes / 1048.576) / 1000,
      js_heap_mb: m2.jsHeapUsedBytes == null ? null : Math.round(m2.jsHeapUsedBytes / 1048.576) / 1000,
    };
    console.log("  nested metrics " + JSON.stringify(metrics[`nested-${renderer}-dpr${dpr}`]));
    check(i1.raf === i0.raf && i1.frames === i0.frames, `idle on the desk: ${i1.raf - i0.raf} requestAnimationFrame requests and ${i1.frames - i0.frames} frames in ${IDLE_MS / 1000} s`);
    check(errors.length === 0, `no page errors (${errors.join("; ") || "none"})`);
    await context.close();
  }
  // 10. Page curl (M7) on each renderer.
  for (const renderer of RENDERERS) for (const dpr of [1, 1.25]) {
    console.log(`page curl (${renderer}) at devicePixelRatio ${dpr}`);
    const context = await browser.newContext({ viewport: { width: 816, height: 900 }, deviceScaleFactor: dpr });
    const page = await context.newPage();
    await page.addInitScript(() => {
      window.__raf = 0;
      const orig = window.requestAnimationFrame.bind(window);
      window.requestAnimationFrame = (cb) => { window.__raf += 1; return orig(cb); };
    });
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.goto(`${base}/index.html?renderer=${renderer}`);
    await ready(page);
    await checkRenderer(page, renderer);
    const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 30000 });
    const counters = () => page.evaluate(() => ({ raf: window.__raf, frames: Number(document.body.dataset.frames), frameMs: window.stavro.metrics().frameMs.length }));
    const press = async (key) => {
      await page.keyboard.press(key);
      await page.waitForFunction(() => !document.body.dataset.idle || document.body.dataset.error, null, { timeout: 5000 }).catch(() => {});
      await settle();
    };
    const curl = () => page.evaluate(() => window.stavro.requestCurl());
    await page.evaluate(() => document.getElementById("chart").focus());

    const t0 = Date.now();
    const suite = await page.evaluate(() => window.stavro.requestCurlCheck());
    const suiteMs = Date.now() - t0;
    check(suite.pass === true, `the shared page curl suite passes in the browser (${suite.error || "pass"})`);
    if (shots && dpr === 1) fs.writeFileSync(path.join(shots, `m7-curl-check-${renderer}.json`), JSON.stringify(suite, null, 2));

    await settle();
    await press("k");
    const s1 = await curl();
    check(s1.book_shown && s1.book && !s1.animating && s1.book.current === 0, `K brings the book into view at its first page (page ${s1.book && s1.book.current})`);
    const css = await page.evaluate(() => document.getElementById("chart").getBoundingClientRect().toJSON());
    const pts = s1.book.points;
    const inside = (p) => p[0] > 0 && p[1] > 0 && p[0] < css.width && p[1] < css.height;
    check(inside(pts.grab) && inside(pts.grab_left), `the book's grab points are on the canvas (${JSON.stringify(pts)})`);
    const at = (p) => [css.x + p[0], css.y + p[1]];
    const c0 = await counters();

    // A real mouse grabs the right page's edge; the grabbed point follows
    // each move (to within one CSS pixel: the browser may round mouse
    // coordinates; the exact follow is the suite's), holds during a pause
    // and follows the reversal.
    const [gx, gy] = at(pts.grab);
    const span = pts.grab[0] - pts.spine[0];
    await page.mouse.move(gx, gy);
    await page.mouse.down();
    let worst = 0;
    const follow = async (x, y) => {
      await page.mouse.move(x, y);
      await settle();
      const s = await curl();
      const t = s.book.turn;
      if (!t) return Infinity;
      const e = Math.hypot(css.x + t.pointer[0] - x, css.y + t.pointer[1] - y);
      worst = Math.max(worst, e);
      return e;
    };
    for (let i = 1; i <= 8; i++) await follow(gx - 0.1 * span * i, gy - 3 * i);
    const s2 = await curl();
    check(s2.book.turn && s2.book.turn.page === 0 && s2.book.captures === 1, `the drag holds page 0 (${JSON.stringify(s2.book.turn)})`);
    if (shots) await page.screenshot({ path: path.join(shots, `web-${renderer}-dpr${dpr}-curl.png`) });
    const p0 = await counters();
    await page.waitForTimeout(500);
    const p1 = await counters();
    const s3 = await curl();
    check(p1.frames === p0.frames && JSON.stringify(s3.book.turn.pointer) === JSON.stringify(s2.book.turn.pointer), `a paused drag holds still and draws no frame (${p1.frames - p0.frames} frames)`);
    for (let i = 7; i >= 4; i--) await follow(gx - 0.1 * span * i, gy - 3 * i);
    for (let i = 5; i <= 16; i++) await follow(gx - 0.1 * span * i, gy - 3 * i);
    check(worst <= 1, `the grabbed point follows the mouse out, back and over the spine (worst ${worst.toFixed(3)} CSS px)`);
    await page.mouse.up();
    await settle();
    const s4 = await curl();
    check(s4.book.current === 1 && !s4.book.turn && s4.book.completed === s1.book.completed + 1, `released past the spine, the turn completes (page ${s4.book.current})`);

    // A turns it back as an animation.
    await press("a");
    const c1 = await counters();
    const s5 = await curl();
    const m = await page.evaluate(() => window.stavro.metrics());
    const turnFrames = m.frameMs.slice(c0.frameMs);
    check(s5.book.current === 0 && s5.book.completed === s1.book.completed + 2, `A turns the page back (page ${s5.book.current})`);
    check(JSON.stringify(s5.book.renders) === JSON.stringify(s1.book.renders) && JSON.stringify(s5.book.refreshes) === JSON.stringify(s1.book.refreshes), `the turns re-render no page (${JSON.stringify(s1.book.refreshes)} -> ${JSON.stringify(s5.book.refreshes)})`);
    check(s5.offscreen.renders === s1.offscreen.renders && s5.offscreen.surfaces_created === s1.offscreen.surfaces_created, "the turns render nothing offscreen and allocate no surface");
    check(s5.book.mesh_draws > s1.book.mesh_draws, `the turning page is drawn as meshes (${s5.book.mesh_draws - s1.book.mesh_draws} mesh draws)`);
    check(s5.readbacks === 0, `no GPU-to-CPU readback (${s5.readbacks})`);

    const i0 = await counters();
    await page.waitForTimeout(IDLE_MS);
    const i1 = await counters();
    const m2 = await page.evaluate(() => window.stavro.metrics());
    metrics[`curl-${renderer}-dpr${dpr}`] = {
      renderer,
      devicePixelRatio: dpr,
      suite_ms: suiteMs,
      suite_reference: suite.reference,
      follow_worst_css_px: Math.round(worst * 1000) / 1000,
      turn_frames: c1.frames - c0.frames,
      turn_frame_ms: stats(turnFrames),
      mesh_draws: s5.book.mesh_draws - s1.book.mesh_draws,
      refreshes: s5.book.refreshes,
      offscreen: s5.offscreen,
      readbacks: s5.readbacks,
      // K, the mouse drag and A are this page's user input (the suite and
      // summaries are test hooks).
      input_latency: latency(m2.latencyMs, m2.latencyKinds),
      idle_seconds: IDLE_MS / 1000,
      idle_raf_requests: i1.raf - i0.raf,
      idle_frames_drawn: i1.frames - i0.frames,
      wasm_heap_mb: Math.round(m2.wasmHeapBytes / 1048.576) / 1000,
      js_heap_mb: m2.jsHeapUsedBytes == null ? null : Math.round(m2.jsHeapUsedBytes / 1048.576) / 1000,
    };
    console.log("  curl metrics " + JSON.stringify(metrics[`curl-${renderer}-dpr${dpr}`]));
    check(i1.raf === i0.raf && i1.frames === i0.frames, `idle on the book: ${i1.raf - i0.raf} requestAnimationFrame requests and ${i1.frames - i0.frames} frames in ${IDLE_MS / 1000} s`);
    check(errors.length === 0, `no page errors (${errors.join("; ") || "none"})`);
    await context.close();
  }
  // 11. Rich text (M8) on each renderer.
  for (const renderer of RENDERERS) for (const dpr of [1, 1.25, 2]) {
    console.log(`rich text (${renderer}) at devicePixelRatio ${dpr}`);
    const context = await browser.newContext({ viewport: { width: 816, height: 900 }, deviceScaleFactor: dpr });
    const page = await context.newPage();
    await page.addInitScript(() => {
      window.__raf = 0;
      const orig = window.requestAnimationFrame.bind(window);
      window.requestAnimationFrame = (cb) => { window.__raf += 1; return orig(cb); };
    });
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.goto(`${base}/index.html?renderer=${renderer}`);
    await ready(page);
    await checkRenderer(page, renderer);
    const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 30000 });
    const counters = () => page.evaluate(() => ({ raf: window.__raf, frames: Number(document.body.dataset.frames), frameMs: window.stavro.metrics().frameMs.length }));
    const press = async (key) => {
      await page.keyboard.press(key);
      await page.waitForFunction(() => !document.body.dataset.idle || document.body.dataset.error, null, { timeout: 5000 }).catch(() => {});
      await settle();
    };
    const text = () => page.evaluate(() => window.stavro.requestText());
    await page.evaluate(() => document.getElementById("chart").focus());

    const t0 = Date.now();
    const suite = await page.evaluate(() => window.stavro.requestTextCheck());
    const suiteMs = Date.now() - t0;
    check(suite.pass === true, `the shared rich text suite passes in the browser (${suite.error || "pass"})`);
    if (shots && dpr === 1) {
      fs.writeFileSync(path.join(shots, `m8-text-check-${renderer}.json`), JSON.stringify(suite, null, 2));
      const geometry = await page.evaluate(() => window.stavro.requestTextGeometry());
      if (typeof geometry !== "string") throw new Error(`text-geometry hook failed: ${JSON.stringify(geometry)}`);
      fs.writeFileSync(path.join(shots, `m8-geometry-web-${renderer}.json`), geometry);
    }

    await settle();
    const c0 = await counters();
    await press("8");
    const s1 = await text();
    check(s1.card && s1.shown && !s1.focused && !s1.animating, `8 brings the text card into view (${s1.shown}, focused ${s1.focused})`);
    const css = await page.evaluate(() => document.getElementById("chart").getBoundingClientRect().toJSON());
    const pr = s1.probes;
    check(!pr.error, `the probe carets are known (${pr.error || "ok"})`);
    const at = (p) => [css.x + p[0], css.y + p[1]];

    // A real mouse click between two characters.
    await page.mouse.click(...at(pr.click.at));
    await settle();
    const s2 = await text();
    check(s2.focused && s2.focus === 0 && s2.caret[0] === pr.click.offset && s2.selection[0] === s2.selection[1], `a click between two characters places the caret there (${JSON.stringify(s2.caret)}, want ${pr.click.offset})`);
    for (let i = 0; i < 3; i++) await press("ArrowRight");
    const s3 = await text();
    check(s3.caret[0] !== s2.caret[0] && s3.selection[0] === s3.selection[1], `ArrowRight moves the caret (${s2.caret[0]} -> ${s3.caret[0]})`);
    await press("Shift+ArrowDown");
    const s4 = await text();
    check(s4.selection[1] > s4.selection[0] && s4.selection_boxes.length >= 2, `Shift+ArrowDown extends the selection to the next line (${JSON.stringify(s4.selection)}, ${s4.selection_boxes.length} boxes)`);
    await press("ArrowUp");
    await press("End");
    const s5 = await text();
    check(s5.caret[1] === "upstream" && s5.selection[0] === s5.selection[1], `End at a soft wrap lands upstream (${JSON.stringify(s5.caret)})`);
    await press("Home");
    const s6 = await text();
    check(s6.caret[1] === "downstream" && s6.caret[0] < s5.caret[0], `Home lands downstream at the line start (${JSON.stringify(s6.caret)})`);

    // A mouse drag across the wrapped right-to-left block.
    await page.mouse.move(...at(pr.drag_from.at));
    await page.mouse.down();
    await page.mouse.move(...at(pr.drag_to.at), { steps: 10 });
    await page.mouse.up();
    await settle();
    const s7 = await text();
    const lo = Math.min(pr.drag_from.offset, pr.drag_to.offset);
    const hi = Math.max(pr.drag_from.offset, pr.drag_to.offset);
    const rows = new Set(s7.selection_boxes.map((r) => Math.round(r[1] * 64))).size;
    check(s7.focus === 1 && s7.selection[0] === lo && s7.selection[1] === hi && rows >= 3, `a mouse drag selects across the wrapped right-to-left block (${JSON.stringify(s7.selection)} on ${rows} rows, want [${lo},${hi}])`);
    if (shots) await page.screenshot({ path: path.join(shots, `web-${renderer}-dpr${dpr}-text.png`) });

    // Typing an ink-shortcut letter inserts it; Ctrl/Cmd+Z undoes it.
    await page.mouse.click(...at(pr.click.at));
    await settle();
    const tool = await page.evaluate(() => window.stavro.inkState().tool);
    const before = (await text()).texts[0];
    await press("p");
    const s8 = await text();
    const toolAfter = await page.evaluate(() => window.stavro.inkState().tool);
    check(s8.texts[0].length === before.length + 1 && s8.texts[0].includes("p") && toolAfter === tool, `typing p inserts it and leaves the ink tool (${tool} -> ${toolAfter})`);
    const apple = await page.evaluate(() => /Mac|iPhone|iPad|iPod/.test(navigator.platform || navigator.userAgent));
    await press(apple ? "Meta+z" : "Control+z");
    const s9 = await text();
    check(s9.texts[0] === before, "Ctrl/Cmd+Z restores the text");
    // Input methods: Chromium's own composition (CDP), as an input method
    // drives it, through the page's hidden text field.
    const cdp = await context.newCDPSession(page);
    const field = () => page.evaluate(() => { const e = document.activeElement; return { on: e.classList.contains("ime"), value: e.value, start: e.selectionStart }; });
    const target = () => page.evaluate(() => window.stavro.inkState().ime);
    const ime = async (method, args) => { await cdp.send(method, args); await page.waitForTimeout(60); await settle(); };
    check((await field()).on && (await field()).value === before, "the text field holds the focused block's text");
    const caretAt = (await target()).caret;
    const compose = (t) => ime("Input.imeSetComposition", { text: t, selectionStart: t.length, selectionEnd: t.length });
    for (const t of ["ㅎ", "하", "한"]) await compose(t);
    const k1 = await target();
    const want = Buffer.from(before).subarray(0, caretAt).toString() + "한" + Buffer.from(before).subarray(caretAt).toString();
    check(k1.value === want && JSON.stringify(k1.marked) === JSON.stringify([caretAt, caretAt + 3]), `a Hangul composition shows as the preedit (${JSON.stringify(k1.marked)})`);
    if (shots) await page.screenshot({ path: path.join(shots, `web-${renderer}-dpr${dpr}-preedit.png`) });
    await ime("Input.insertText", { text: "한" });
    const k2 = await target();
    check(k2.value === want && k2.marked === null && k2.caret === caretAt + 3 && (await field()).value === want, "it commits once, and the text field agrees");
    await press(apple ? "Meta+z" : "Control+z");
    check((await text()).texts[0] === before, "one undo takes the composition back");
    // A press during a composition keeps what is shown, once.
    await compose("국");
    await page.mouse.click(...at(pr.click.at));
    await settle();
    const k3 = await target();
    check(k3.marked === null && k3.value.split("국").length === before.split("국").length + 1 && (await field()).on, "a click during a composition keeps the text once");
    await press(apple ? "Meta+z" : "Control+z");
    // Cancelled by the input method.
    await compose("가");
    await compose("");
    check((await text()).texts[0] === before && (await target()).marked === null, "a cancelled composition leaves the text as it was");
    // What an on-screen keyboard does without keys: insert, replace, delete.
    await ime("Input.insertText", { text: "zq" });
    const at0 = await field();
    await page.evaluate(() => { const t = document.activeElement; t.setRangeText("fix", t.selectionStart - 2, t.selectionStart, "end"); t.dispatchEvent(new InputEvent("input", { inputType: "insertReplacementText" })); });
    await page.waitForTimeout(60);
    await settle();
    const k4 = await target();
    check(k4.value === at0.value.slice(0, at0.start - 2) + "fix" + at0.value.slice(at0.start), "an autocorrection replaces the word it names");
    await page.evaluate(() => document.activeElement.setSelectionRange(1, 4));
    await page.waitForTimeout(60);
    await settle();
    const k5 = await target();
    const u8 = (s) => Buffer.byteLength(s);
    check(k5.anchor === u8(k4.value.slice(0, 1)) && k5.caret === u8(k4.value.slice(0, 4)), `a selection made in the text field reaches the engine (${k5.anchor},${k5.caret})`);
    for (let i = 0; i < 6 && (await text()).texts[0] !== before; i++) await press(apple ? "Meta+z" : "Control+z");
    check((await text()).texts[0] === before, "undo takes the keyboard's edits back");
    await press("Escape");
    const s10 = await text();
    check(!(await field()).on, "leaving the text puts the text field away");
    check(!s10.focused, "Escape leaves the text");
    const c1 = await counters();
    const m = await page.evaluate(() => window.stavro.metrics());
    const textFrames = m.frameMs.slice(c0.frameMs);

    const i0 = await counters();
    await page.waitForTimeout(IDLE_MS);
    const i1 = await counters();
    const m2 = await page.evaluate(() => window.stavro.metrics());
    metrics[`text-${renderer}-dpr${dpr}`] = {
      renderer,
      devicePixelRatio: dpr,
      suite_ms: suiteMs,
      suite_reference: suite.reference,
      suite_layout: suite.layout,
      frames: c1.frames - c0.frames,
      frame_ms: stats(textFrames),
      // 8, the clicks, the drag and the keys are this page's user input
      // (the suite and summaries are test hooks).
      input_latency: latency(m2.latencyMs, m2.latencyKinds),
      idle_seconds: IDLE_MS / 1000,
      idle_raf_requests: i1.raf - i0.raf,
      idle_frames_drawn: i1.frames - i0.frames,
      wasm_heap_mb: Math.round(m2.wasmHeapBytes / 1048.576) / 1000,
      js_heap_mb: m2.jsHeapUsedBytes == null ? null : Math.round(m2.jsHeapUsedBytes / 1048.576) / 1000,
    };
    console.log("  text metrics " + JSON.stringify(metrics[`text-${renderer}-dpr${dpr}`]));
    check(i1.raf === i0.raf && i1.frames === i0.frames, `idle on the text: ${i1.raf - i0.raf} requestAnimationFrame requests and ${i1.frames - i0.frames} frames in ${IDLE_MS / 1000} s`);
    check(errors.length === 0, `no page errors (${errors.join("; ") || "none"})`);
    await context.close();
  }
  // 12. Printing (M9) on each renderer: the shared print suite inside the
  // wasm build (its files saved for scripts/validate-print.py), then the
  // real Ctrl/Cmd+P preview flow and the toolbar's page downloads.
  const m9Ops = {};
  for (const renderer of RENDERERS) {
    console.log(`printing (${renderer})`);
    const context = await browser.newContext({ viewport: { width: 1000, height: 900 }, deviceScaleFactor: 1, acceptDownloads: true });
    const page = await context.newPage();
    await page.addInitScript(() => {
      window.__raf = 0;
      window.__print = 0;
      window.print = () => { window.__print += 1; };
      const orig = window.requestAnimationFrame.bind(window);
      window.requestAnimationFrame = (cb) => { window.__raf += 1; return orig(cb); };
    });
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.goto(`${base}/index.html?renderer=${renderer}`);
    await ready(page);
    await checkRenderer(page, renderer);
    const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 60000 });
    const counters = () => page.evaluate(() => ({ raf: window.__raf, frames: Number(document.body.dataset.frames), frameMs: window.stavro.metrics().frameMs.length }));
    const press = async (key) => {
      await page.keyboard.press(key);
      await page.waitForFunction(() => !document.body.dataset.idle || document.body.dataset.error, null, { timeout: 5000 }).catch(() => {});
      await settle();
    };
    const ink = () => page.evaluate(() => window.stavro.inkState());
    await page.evaluate(() => document.getElementById("chart").focus());

    const t0 = Date.now();
    const suite = await page.evaluate(() => window.stavro.requestPrintCheck());
    const suiteMs = Date.now() - t0;
    const files = await page.evaluate(() => {
      const f = window.stavro.takeFiles();
      const out = {};
      for (const [k, v] of Object.entries(f)) {
        let s = "";
        for (let i = 0; i < v.length; i += 0x8000) s += String.fromCharCode.apply(null, v.subarray(i, i + 0x8000));
        out[k] = btoa(s);
      }
      return out;
    });
    check(suite.pass === true, `the shared print suite passes in the browser (${suite.error || "pass"})`);
    const names = Object.keys(files).sort();
    check(names.includes("m9-letter.pdf") && names.includes("m9-a4.pdf") && names.includes("m9-letter-300dpi.png"), `the suite handed its files to the page (${names.join(", ")})`);
    for (const p of ["letter", "a4"]) {
      const ops = Buffer.from(files[`m9-page-ops-${p}.txt`] || "", "base64").toString("utf8");
      if (m9Ops[p] === undefined) m9Ops[p] = ops;
      check(ops.length > 0 && ops === m9Ops[p], `the ${p} page records the same drawing on every renderer (${ops.split("\n").length} lines)`);
    }
    if (shots && renderer === RENDERERS[0]) {
      const dir = path.join(shots, "m9");
      fs.mkdirSync(dir, { recursive: true });
      for (const [k, v] of Object.entries(files)) fs.writeFileSync(path.join(dir, k), Buffer.from(v, "base64"));
      fs.writeFileSync(path.join(dir, "print-check.json"), JSON.stringify(suite, null, 2) + "\n");
    }

    await settle();
    const c0 = await counters();
    const apple = await page.evaluate(() => /Mac|iPhone|iPad|iPod/.test(navigator.platform || navigator.userAgent));
    const cmdP = apple ? "Meta+p" : "Control+p";
    await press(cmdP);
    const p1 = await ink();
    check(p1.preview_open && p1.paper === "letter", `${cmdP} opens the in-app print preview on Letter (${p1.preview_open}, ${p1.paper})`);
    check(await page.evaluate(() => window.__print) === 0, "Ctrl/Cmd+P never reaches the browser's print");
    if (shots) await page.screenshot({ path: path.join(shots, `web-${renderer}-print-preview.png`) });
    await press("=");
    await press("-");
    await press("0");
    await press("p");
    check((await ink()).tool === p1.tool, "a key in the preview is the preview's, never an ink shortcut");
    await press("a");
    const p2 = await ink();
    check(p2.preview_open && p2.paper === "a4", `A switches the preview to A4 (${p2.paper})`);
    const downloads = {};
    for (const what of ["pdf", "png"]) {
      const [dl] = await Promise.all([
        page.waitForEvent("download", { timeout: 30000 }),
        page.click(`button[data-export="${what}"]`),
      ]);
      const file = await dl.path();
      const head = fs.readFileSync(file).subarray(0, 4);
      downloads[what] = { name: dl.suggestedFilename(), bytes: fs.statSync(file).size };
      check(dl.suggestedFilename().includes("-a4-") && (what === "pdf" ? head.toString("latin1") === "%PDF" : head[1] === 0x50), `Page ${what.toUpperCase()} downloads the A4 page (${dl.suggestedFilename()}, ${downloads[what].bytes} bytes)`);
      if (shots && renderer === RENDERERS[0]) fs.copyFileSync(file, path.join(shots, "m9", dl.suggestedFilename()));
    }
    await page.evaluate(() => document.getElementById("chart").focus());
    await press("a");
    await press("Escape");
    const p3 = await ink();
    check(!p3.preview_open && p3.paper === "letter", `Escape closes the preview (${p3.preview_open}, ${p3.paper})`);
    await press(cmdP);
    await press(cmdP);
    check(!(await ink()).preview_open, `${cmdP} twice opens and closes it`);
    const c1 = await counters();
    const m = await page.evaluate(() => window.stavro.metrics());
    const printFrames = m.frameMs.slice(c0.frameMs);

    const i0 = await counters();
    await page.waitForTimeout(IDLE_MS);
    const i1 = await counters();
    const m2 = await page.evaluate(() => window.stavro.metrics());
    metrics[`print-${renderer}`] = {
      renderer,
      suite_ms: suiteMs,
      export_ms: suite.export_ms,
      downloads,
      frames: c1.frames - c0.frames,
      frame_ms: stats(printFrames),
      input_latency: latency(m2.latencyMs, m2.latencyKinds),
      idle_seconds: IDLE_MS / 1000,
      idle_raf_requests: i1.raf - i0.raf,
      idle_frames_drawn: i1.frames - i0.frames,
      wasm_heap_mb: Math.round(m2.wasmHeapBytes / 1048.576) / 1000,
      js_heap_mb: m2.jsHeapUsedBytes == null ? null : Math.round(m2.jsHeapUsedBytes / 1048.576) / 1000,
    };
    console.log("  print metrics " + JSON.stringify(metrics[`print-${renderer}`]));
    check(i1.raf === i0.raf && i1.frames === i0.frames, `idle on the preview flow: ${i1.raf - i0.raf} requestAnimationFrame requests and ${i1.frames - i0.frames} frames in ${IDLE_MS / 1000} s`);
    check(errors.length === 0, `no page errors (${errors.join("; ") || "none"})`);
    await context.close();
  }
  // 13. Performance (M10) on each renderer: the shared --perf-check suite
  // in wasm on the page's own renderer (the 100-page document scrolled,
  // zoomed, annotated, resized and turned three times; under WebGL 2 each
  // run loses the context through WEBGL_lose_context and recovers), its
  // budgets (docs/M10-BUDGETS.md), then no animation frame in 2 idle
  // seconds on the page.
  for (const renderer of RENDERERS) {
    console.log(`performance (${renderer})`);
    const context = await browser.newContext({ viewport: { width: 1100, height: 900 }, deviceScaleFactor: 1 });
    const page = await context.newPage();
    await page.addInitScript(() => {
      window.__raf = 0;
      const orig = window.requestAnimationFrame.bind(window);
      window.requestAnimationFrame = (cb) => { window.__raf += 1; return orig(cb); };
    });
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.goto(`${base}/index.html?renderer=${renderer}`);
    await ready(page);
    await checkRenderer(page, renderer);
    const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 60000 });
    const counters = () => page.evaluate(() => ({ raf: window.__raf, frames: Number(document.body.dataset.frames) }));

    const t0 = Date.now();
    const report = await page.evaluate(() => window.stavro.requestPerfCheck());
    const wallMs = Date.now() - t0;
    // A browser does not expose the CPU model: the runner's, read here.
    const cpus = os.cpus();
    report.machine = Object.assign({}, report.machine || {}, {
      cpu: cpus.length ? cpus[0].model : null,
      runner_logical_cores: cpus.length,
      runner_ram_mb: Math.round(os.totalmem() / 1048576),
      runner_os: `${os.type()} ${os.release()}`,
    });
    report.wall_ms = wallMs;
    if (shots) fs.writeFileSync(path.join(shots, `m10-perf-web-${renderer}.json`), JSON.stringify(report, null, 2) + "\n");
    const failing = (report.checks || []).filter((c) => c.pass !== true).map((c) => `${c.check} ${JSON.stringify(c.measured)} vs ${JSON.stringify(c.budget)}`).concat(report.failures || []);
    console.log(`  perf ${renderer}: frames ${JSON.stringify(report.frame_ms)} latency ${JSON.stringify(report.latency_ms)} memory ${JSON.stringify(report.memory)} wall ${wallMs} ms`);
    check(report.pass === true, `the M10 suite passes on ${renderer} (${report.error || (failing.length ? "failing: " + failing.join(", ") : "pass")})`);
    if (renderer === "gl") check(report.recovery && report.recovery.length >= 3 && report.recovery.every((r) => r.pass === true), `WebGL context loss and restore preserves the document and annotations (${JSON.stringify(report.recovery)})`);

    await settle();
    const i0 = await counters();
    await page.waitForTimeout(IDLE_MS);
    const i1 = await counters();
    metrics[`perf-${renderer}`] = {
      renderer,
      wall_ms: wallMs,
      frame_ms: report.frame_ms,
      latency_ms: report.latency_ms,
      memory: report.memory,
      cache: report.cache && { peak_bytes: report.cache.peak_bytes, page: report.cache.page },
      idle_raf_requests: i1.raf - i0.raf,
      idle_frames_drawn: i1.frames - i0.frames,
    };
    check(i1.raf === i0.raf && i1.frames === i0.frames, `idle after the suite: ${i1.raf - i0.raf} requestAnimationFrame requests and ${i1.frames - i0.frames} frames in ${IDLE_MS / 1000} s`);
    check(errors.length === 0, `no page errors (${errors.join("; ") || "none"})`);
    await context.close();
  }
  // Beside 13: the page's own benchmark for a named device (?device-check,
  // docs/DEVICE-RESULTS.md) runs to its end and reports. Its figures are
  // the ones 13 and 14 judge, so here they are only shown.
  if (RENDERERS.includes("gl")) {
    console.log("device check (gl)");
    const context = await browser.newContext({ viewport: { width: 1100, height: 900 } });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    await page.goto(`${base}/index.html?renderer=gl&device-check`);
    await page.waitForFunction(() => document.body.dataset.deviceCheck, null, { timeout: 240000 });
    const r = await page.evaluate(() => window.stavroDeviceCheck);
    if (shots) fs.writeFileSync(path.join(shots, "device-check-web-gl.json"), JSON.stringify(r, null, 2) + "\n");
    check(!r.error && errors.length === 0, `the device check ran to its end (${[r.error, ...errors].filter(Boolean).join("; ") || "no errors"})`);
    check(r.m10.checks.length >= 10 && r.m11.checks.length === 6 && r.identity.renderer === "gl" && !!r.identity.gpu, `it reports ${r.m10.checks.length} M10 checks, ${r.m11.checks.length} M11 checks and the GPU "${r.identity.gpu}"`);
    const rows = await page.locator("#device-check table tr").count();
    check(rows > r.m10.checks.length + r.m11.checks.length && await page.locator("#device-check a[download]").count() === 1, `the page shows them (${rows} rows) with a report to save`);
    console.log(`  figures (not judged here): ${r.pass ? "every budget met" : "missed " + [...r.m10.checks, ...r.m11.checks].filter((c) => !c.pass).map((c) => c.check).join(", ")}`);
    await context.close();
  }
  // 14. Native application integration (M11) on each renderer: the shared
  // integration check in wasm, a toolbar of real HTML controls built from
  // the engine's catalog, Tab order and keys routed to the focused
  // component, the ARIA mirror of the engine's accessibility tree
  // (accessibility snapshot, axe-core), the create/dispose loop (live
  // counts, heap, WebGL contexts), a device pixel ratio change, frame
  // times, input latency and no animation frame in 2 idle seconds.
  for (const renderer of RENDERERS) {
    console.log(`integration (${renderer})`);
    const context = await browser.newContext({ viewport: { width: 1100, height: 900 }, deviceScaleFactor: 1 });
    const page = await context.newPage();
    await page.addInitScript(() => {
      window.__raf = 0;
      const orig = window.requestAnimationFrame.bind(window);
      window.requestAnimationFrame = (cb) => { window.__raf += 1; return orig(cb); };
    });
    const errors = [];
    const warnings = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => {
      if (m.type() === "error") errors.push(m.text());
      if (/too many active webgl contexts/i.test(m.text())) warnings.push(m.text());
    });
    await page.goto(`${base}/index.html?renderer=${renderer}`);
    await ready(page);
    await checkRenderer(page, renderer);
    const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 60000 });
    const counters = () => page.evaluate(() => ({ raf: window.__raf, frames: Number(document.body.dataset.frames) }));
    const ink = () => page.evaluate(() => window.stavro.inkState());
    // The zoom has stopped easing: the same value across 400 ms.
    const calm = async () => {
      let last = null;
      for (let i = 0; i < 100; i++) {
        const z = (await ink()).zoom_percent;
        if (z === last) return;
        last = z;
        await page.waitForTimeout(400);
      }
    };
    const m11 = { renderer };

    // WebGL compiles the shader programs of the cards below the page in idle
    // ticks after the first frame, so the first ease to them does not. On a
    // page of its own: the capture below reads pixels back, which must not
    // count among the frame times judged at the end of this section.
    {
      const own = await context.newPage();
      await pacedClock(own);
      own.on("pageerror", (e) => errors.push(e.message));
      await own.addInitScript(() => {
        window.__links = 0;
        const P = WebGL2RenderingContext.prototype;
        const link = P.linkProgram;
        P.linkProgram = function (p) { window.__links += 1; return link.call(this, p); };
      });
      await own.goto(`${base}/index.html?renderer=${renderer}`);
      await ready(own);
      const ahead = await own.evaluate(() => window.stavro.metrics().warmUpMs);
      m11.warm_up_ms = { n: ahead.length, max: Math.max(0, ...ahead), total: ahead.reduce((a, b) => a + b, 0) };
      check(renderer === "gl" ? ahead.length > 0 : ahead.length === 0, `shader warm-up in idle ticks: ${ahead.length} slices (${ahead.map((v) => v.toFixed(1)).join(", ") || "none"} ms; reported, not budgeted)`);
      // The warm-up ticks must leave the canvas as a page frame draws it.
      const canvas = own.locator("#primary canvas");
      const warmed = await canvas.screenshot();
      await own.evaluate(async () => { await window.stavro.requestCapture(); });
      check(warmed.equals(await canvas.screenshot()), "after the warm-up the canvas shows exactly what a page frame draws");
      // The first ease past every card. Without the warm-up it links 20 or
      // more programs; which frames it hits varies, so allow a few.
      const links0 = await own.evaluate(() => window.__links);
      const frames0 = await own.evaluate(() => Number(document.body.dataset.frames));
      await own.focus("#primary");
      await pace(own);
      await own.keyboard.press("9");
      await own.waitForFunction((n) => Number(document.body.dataset.frames) > n + 3 && document.body.dataset.idle, frames0, { timeout: 60000 });
      m11.first_ease_programs = (await own.evaluate(() => window.__links)) - links0;
      check(m11.first_ease_programs <= 5, `the first ease past the cards links at most 5 shader programs (${m11.first_ease_programs}; ${links0} before it)`);
      // Negative control: that wait asks for more than 3 frames, which an
      // ease that jumps to its end does not draw.
      await unpace(own);
      const drawn = () => own.evaluate(() => Number(document.body.dataset.frames));
      const n0 = await drawn();
      await own.keyboard.press("0");
      await own.waitForFunction((n) => Number(document.body.dataset.frames) > n && document.body.dataset.idle, n0, { timeout: 60000 });
      const n1 = await drawn();
      await pace(own, JUMP_MS, JUMP_MS);
      await own.keyboard.press("9");
      await own.waitForFunction((n) => Number(document.body.dataset.frames) > n && document.body.dataset.idle, n1, { timeout: 60000 });
      const n2 = await drawn();
      check(n2 - n1 <= 3, `an ease past the cards that jumps draws ${n2 - n1} frames, too few to pass for one`);
      await own.close();
    }

    // The shared integration check, headless in wasm.
    const t0 = Date.now();
    const suite = await page.evaluate(() => window.stavro.requestIntegrationCheck());
    m11.suite_ms = Date.now() - t0;
    m11.suite = suite;
    check(suite && suite.pass === true, `the shared integration check passes in wasm (${suite && (suite.error || JSON.stringify((suite.failures || []).slice(0, 3)) || "pass")})`);
    await settle();

    // The toolbar is real HTML controls from the catalog.
    const toolbar = await page.evaluate(() => {
      const t = document.getElementById("toolbar");
      return {
        role: t.getAttribute("role"),
        buttons: t.querySelectorAll("button[data-command]").length,
        radios: t.querySelectorAll('input[type="radio"]').length,
        checks: t.querySelectorAll('input[type="checkbox"]').length,
        selects: t.querySelectorAll("select").length,
        output: !!t.querySelector("output"),
        unnamed: [...t.querySelectorAll("button, input, select")].filter((c) => !(c.getAttribute("aria-label") || c.title || (c.labels && c.labels.length) || c.textContent.trim())).length,
        catalog: window.stavro.catalog().length,
      };
    });
    console.log("  toolbar " + JSON.stringify(toolbar));
    check(toolbar.role === "toolbar" && toolbar.radios >= 8 && toolbar.checks >= 2 && toolbar.selects >= 2 && toolbar.output && toolbar.buttons >= 8 && toolbar.unnamed === 0, `the toolbar has radio groups, checkboxes, selects, an output and named buttons`);
    const click = async (sel) => { await page.click(sel); await settle(); };
    await click('[data-command="view.zoom-in"]');
    const z = await page.evaluate(() => document.querySelector("#toolbar output").textContent);
    check(z !== "100%", `Zoom in updates the percent output (${z})`);
    await click('[data-command="view.zoom-actual"]');
    check((await page.evaluate(() => document.querySelector("#toolbar output").textContent)) === "100%", "Actual size returns to 100%");
    await page.check('[data-command="pen.color-red"]');
    await settle();
    check((await ink()).commands["pen.color-red"].checked === true, "a colour swatch selects the colour in the engine");
    await page.check('[data-command="pen.pen"]');
    await settle();
    const undo0 = await page.isDisabled('[data-command="edit.undo"]');
    check(undo0 === true, "Undo is disabled with nothing to undo (state reflected from the engine)");

    // The drawing area: focusable, named, keys only when it has focus.
    const area = await page.evaluate(() => {
      const a = document.getElementById("primary");
      return { tab: a.tabIndex, role: a.getAttribute("role"), rd: a.getAttribute("aria-roledescription"), label: a.getAttribute("aria-label") };
    });
    check(area.tab === 0 && area.role === "application" && area.rd && area.label, `the drawing area is focusable and named (${JSON.stringify(area)})`);
    // Tab traversal: from the page into the toolbar and on to the area.
    await page.focus('[aria-label="Card"]');
    const order = ["Card"];
    for (let i = 0; i < 80; i++) {
      await page.keyboard.press("Tab");
      const d = await page.evaluate(() => { const e = document.activeElement; return e ? (e.dataset.command || e.dataset.export || e.id || e.tagName) : ""; });
      order.push(d);
      if (d === "primary") break;
    }
    m11.tab_order = order;
    console.log("  tab order " + order.join(" > "));
    check(order.includes("primary") && order.includes("Card") && order.indexOf("Card") < order.indexOf("primary"), `Tab walks the controls and reaches the drawing area (${order.length} stops)`);
    // Keys on the focused area reach the engine.
    const z0 = (await ink()).zoom_percent;
    await page.keyboard.press("0");
    await page.keyboard.press("+");
    await settle();
    await calm();
    const z1 = (await ink()).zoom_percent;
    check(z1 > z0 - 0.001 && z1 !== 100, `"+" on the focused area zooms (${z0} -> ${z1})`);
    // A focused toolbar control keeps its own keys.
    await page.focus('[data-command="view.zoom-actual"]');
    await page.keyboard.press("+");
    await page.waitForTimeout(100);
    check((await ink()).zoom_percent === z1, `"+" on a focused toolbar button does not reach the engine`);
    // Arrow keys move inside a radio group.
    await page.focus('[data-command="pen.pen"]');
    await page.keyboard.press("ArrowRight");
    await settle();
    check((await ink()).commands["pen.highlighter"].checked === true, "ArrowRight in the tool group moves to the next tool");
    await page.check('[data-command="pen.pen"]');
    await settle();
    // Enter and Space press the focused button.
    await page.focus('[data-command="view.zoom-actual"]');
    await page.keyboard.press("Enter");
    await settle();
    await calm();
    check((await ink()).zoom_percent === 100, "Enter presses the focused button");
    // Declared modified shortcuts work from the page level (Undo with Ctrl/Cmd+Z).
    // A stroke by a real mouse, then focus leaves mid-drag.
    const box = await page.evaluate(() => document.getElementById("chart").getBoundingClientRect().toJSON());
    const drag = async (n) => {
      await page.mouse.move(box.x + 300, box.y + 400);
      await page.mouse.down();
      for (let i = 1; i <= n; i++) await page.mouse.move(box.x + 300 + i * 6, box.y + 400 + Math.sin(i / 3) * 20);
    };
    await drag(12);
    await page.mouse.up();
    await settle();
    check((await ink()).can_undo === true, "a pen stroke on the area is recorded");
    // A toolbar click during an in-progress drag: the control takes focus,
    // which cancels the capture; the stroke ends and the page stays sound.
    await drag(8);
    await page.focus('[data-command="pen.color-blue"]');
    await page.mouse.up();
    await settle();
    const afterDrag = await ink();
    m11.click_during_drag = { can_undo: afterDrag.can_undo, pen_seen: afterDrag.pen_seen };
    await page.check('[data-command="pen.color-blue"]');
    await settle();
    check((await ink()).commands["pen.color-blue"].checked === true, "a toolbar click during a drag leaves the controls working");
    await click('[data-command="edit.undo"]');
    check(errors.length === 0, `no page errors so far (${errors.join("; ") || "none"})`);

    // The ARIA mirror: the accessibility tree as DOM, in the browser's own tree.
    const snap = await page.locator("#primary").ariaSnapshot();
    m11.aria_snapshot = snap;
    check(/heading/.test(snap) && /paragraph|text/.test(snap), `the accessibility snapshot has headings and text (${snap.split("\n").length} lines)`);
    if (shots) fs.writeFileSync(path.join(shots, `m11-aria-${renderer}.txt`), snap + "\n");
    // A clickable word in the mirror runs the engine's click.
    const before = (await ink()).commands;
    const btn = page.locator('#primary [role="button"]').first();
    if (await btn.count()) {
      await btn.dispatchEvent("click");
      await settle();
      m11.mirror_click = true;
    }
    // The text card is a textbox with value and selection.
    await page.focus("#primary");
    await page.keyboard.press("8");
    await settle();
    const tb = page.locator('#primary [role="textbox"]');
    await page.waitForFunction(() => { const t = document.querySelector('#primary [role="textbox"]'); return t && t.textContent.length > 0 && Number(document.body.dataset.frames) > 0; }, null, { timeout: 10000 }).catch(() => {});
    if (shots) fs.writeFileSync(path.join(shots, `m11-mirror-${renderer}.html`), await page.locator("#primary .mirror").innerHTML());
    check((await tb.count()) === 2 && ((await tb.first().textContent()) || "").length > 0, "the text card's two blocks are textboxes with their values in the mirror");
    // Keys reach the text card while it has focus; a letter is typed, not a shortcut.
    await page.keyboard.press("w");
    await settle();
    await page.keyboard.press("Escape");
    await settle();
    await page.keyboard.press("0");
    await settle();

    // axe-core: no serious or critical violations.
    const axe = await new AxeBuilder({ page }).analyze();
    const bad = axe.violations.filter((v) => v.impact === "serious" || v.impact === "critical");
    m11.axe = { violations: axe.violations.map((v) => ({ id: v.id, impact: v.impact, nodes: v.nodes.length })), passes: axe.passes.length };
    check(bad.length === 0, `axe-core finds no serious or critical violations (${bad.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(" | ")}`).join("; ") || "none"})`);

    // Frame times and input latency so far.
    const met = await page.evaluate(() => window.stavro.metrics());
    m11.frame_ms = stats(met.frameMs);
    // Every frame of the embedded area so far, the same frame definition and
    // sample list as the M10 web measurement (window.stavro.metrics().frameMs).
    m11.frame_budget_ms = WEB_FRAME_BUDGET[renderer];
    m11.frame_ms_nearest_rank = { n: met.frameMs.length, median: percentile(met.frameMs, 50), p95: percentile(met.frameMs, 95), p99: percentile(met.frameMs, 99) };
    m11.input_latency = latency(met.latencyMs, met.latencyKinds);

    // Create and dispose, 5 warm-up and 50 measured cycles; the first area keeps working.
    const base0 = await page.evaluate(() => window.stavro.stats());
    const cycle = async () => {
      const tCreate = Date.now();
      const id = await page.evaluate(() => window.stavro.createArea());
      await page.waitForFunction((i) => window.stavro.metrics(i).frames > 0, id, { timeout: 30000 });
      const created = Date.now() - tCreate;
      const tClose = Date.now();
      await page.evaluate((i) => window.stavro.closeArea(i), id);
      await page.waitForFunction((n) => window.stavro.stats().live === n, base0.live, { timeout: 30000 });
      return { created, closed: Date.now() - tClose };
    };
    const lifeTimes = [];
    const warmCurve = [];
    for (let i = 0; i < 5; i++) { await cycle(); warmCurve.push(Math.round((await page.evaluate(() => window.stavro.stats().heapBytes)) / 1048576)); }
    const warm = await page.evaluate(() => window.stavro.stats());
    const heapCurve = [];
    for (let i = 0; i < 50; i++) {
      lifeTimes.push(await cycle());
      if (i % 5 === 4) heapCurve.push(Math.round((await page.evaluate(() => window.stavro.stats().heapBytes)) / 1048576));
    }
    const end = await page.evaluate(() => window.stavro.stats());
    m11.lifecycle = {
      cycles: 50,
      create_first_frame_ms: stats(lifeTimes.map((t) => t.created)),
      dispose_ms: stats(lifeTimes.map((t) => t.closed)),
      heap_curve_mb_warmup: warmCurve,
      heap_curve_mb_every_5_cycles: heapCurve,
      baseline: base0, after_warmup: warm, after_loop: end,
      heap_growth_mb: Math.round(((end.heapBytes - warm.heapBytes) / 1048576) * 100) / 100,
      webgl_context_warnings: warnings.length,
    };
    console.log("  lifecycle " + JSON.stringify(m11.lifecycle));
    check(end.live === base0.live && end.canvases === base0.canvases, `live areas (${end.live}) and canvases (${end.canvases}) return to the baseline (${base0.live}, ${base0.canvases})`);
    // docs/M11-BUDGETS.md: <= 8 MB between the end of the warm-up (5 cycles)
    // and the end of the loop (50). This is the judged row; the growth after
    // cycle 10 is a diagnostic beside it, never a replacement.
    const growthMb = (end.heapBytes - warm.heapBytes) / 1048576;
    m11.lifecycle.growth_after_cycle_10_mb_diagnostic = Math.round(((end.heapBytes - heapCurve[1] * 1048576) / 1048576) * 100) / 100;
    check(growthMb <= 8, `the wasm heap grows ${m11.lifecycle.heap_growth_mb} MB over 50 cycles after 5 warm-up (budget 8 MB; curve ${JSON.stringify(heapCurve)}; diagnostic growth after cycle 10: ${m11.lifecycle.growth_after_cycle_10_mb_diagnostic} MB)`);
    check(warnings.length === 0, `no "Too many active WebGL contexts" warning in 55 cycles (${warnings.length})`);
    await page.keyboard.press("0");
    const still = await page.evaluate(() => document.getElementById("chart").getBoundingClientRect().width);
    check(still > 100, "the first area still works after the loop");
    await page.click("#primary", { position: { x: 400, y: 100 } });
    await settle();

    // Device pixel ratio change mid-session keeps the logical layout.
    const cdp = await context.newCDPSession(page);
    const layout = () => page.evaluate(() => { const c = document.getElementById("chart"); const r = c.getBoundingClientRect(); return { w: Math.round(r.width), h: Math.round(r.height), page: document.body.dataset.pageWidth || null }; });
    const l1 = await layout();
    const sizes = [];
    for (const dpr of [2, 1.25, 1]) {
      await cdp.send("Emulation.setDeviceMetricsOverride", { width: 1100, height: 900, deviceScaleFactor: dpr, mobile: false });
      // Device emulation changes the ratio without the media-query or resize
      // events a real display change fires; send the resize a window gets.
      await page.evaluate(() => window.dispatchEvent(new Event("resize")));
      await page.waitForFunction((d) => Math.abs(document.getElementById("chart").width - document.getElementById("chart").getBoundingClientRect().width * d) <= 1, dpr, { timeout: 15000 }).catch(() => {});
      await page.waitForTimeout(150);
      const l = await layout();
      const px = await page.evaluate(() => [document.getElementById("chart").width, document.getElementById("chart").height]);
      sizes.push({ dpr, logical: l, backing: px });
      check(l.w === l1.w && l.h === l1.h && Math.abs(px[0] - l.w * dpr) <= 1 && px[1] - l.h * dpr < 2 && px[1] - l.h * dpr >= -1, `devicePixelRatio ${dpr}: logical layout ${l.w}x${l.h} unchanged, backing ${px[0]}x${px[1]}`);
    }
    m11.dpr_change = sizes;
    await cdp.send("Emulation.clearDeviceMetricsOverride");
    await settle();

    // Idle with the toolbar and the mirror attached.
    await page.waitForTimeout(300);
    const i0 = await counters();
    await page.waitForTimeout(IDLE_MS);
    const i1 = await counters();
    m11.idle_raf_requests = i1.raf - i0.raf;
    m11.idle_frames_drawn = i1.frames - i0.frames;
    check(i1.raf === i0.raf && i1.frames === i0.frames, `idle: ${i1.raf - i0.raf} requestAnimationFrame requests and ${i1.frames - i0.frames} frames in ${IDLE_MS / 1000} s`);
    if (shots) await page.screenshot({ path: path.join(shots, `m11-web-${renderer}.png`) });
    metrics[`integration-${renderer}`] = m11;
    if (shots) fs.writeFileSync(path.join(shots, `m11-web-${renderer}.json`), JSON.stringify(m11, null, 2) + "\n");
    // Judge the embedded area's frame times; a missing reading fails.
    for (const k of ["median", "p95", "p99"]) {
      const v = m11.frame_ms_nearest_rank[k];
      const budget = m11.frame_budget_ms[k];
      const ok = v !== null && v !== undefined && Number.isFinite(v) && v <= budget;
      console.log(`  ${ok ? "PASS" : "FAIL"}  embedded area frame ${k} ${v === null ? "not measured" : v + " ms"} (budget <= ${budget} ms, ${m11.frame_ms_nearest_rank.n} frames, ${renderer})`);
      if (!ok) failed = true;
    }
    check(errors.length === 0, `no page errors (${errors.join("; ") || "none"})`);
    await context.close();
  }
  if (shots) fs.writeFileSync(path.join(shots, "web-metrics.json"), JSON.stringify(metrics, null, 2));
} catch (e) {
  failed = true;
  console.error(e.message || e);
} finally {
  await browser.close();
  server.close();
}
process.exit(failed ? 1 : 0);
