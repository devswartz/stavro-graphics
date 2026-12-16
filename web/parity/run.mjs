// Runs the packaged web build in headless Chromium.
//
//   node run.mjs <site dir> <web dump.json> [screenshot dir]
//
// 1. Loads parity.html: the wasm build prints the shared layout dump
//    (web/src/parity.rs), saved to <web dump.json> for diff.mjs.
// 2. Smoke-tests index.html at devicePixelRatio 1 and 1.25: it renders, a
//    click on a word runs the selection fade and settles, ctrl-wheel zooms,
//    and a resize re-wraps, with no errors on the page.
import { chromium } from "playwright";
import http from "node:http";
import fs from "node:fs";
import path from "node:path";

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

const stats = (v) => {
  const a = [...v].sort((x, y) => x - y);
  const f = (x) => Math.round(x * 100) / 100;
  return a.length ? { n: a.length, min: f(a[0]), median: f(a[a.length >> 1]), max: f(a[a.length - 1]) } : { n: 0 };
};
const metrics = {};
const IDLE_MS = 2000;

const browser = await chromium.launch(process.env.STAVRO_CHROMIUM_ARGS ? { args: process.env.STAVRO_CHROMIUM_ARGS.split(" ") } : {});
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
  for (const dpr of [1, 1.25]) {
    console.log(`index.html at devicePixelRatio ${dpr}`);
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
    await page.goto(`${base}/index.html`);
    await page.waitForFunction(() => document.body.dataset.error || (document.body.dataset.ready && document.body.dataset.idle), null, { timeout: 180000 });
    const state = () => page.evaluate(() => ({
      error: document.body.dataset.error || null,
      frames: Number(document.body.dataset.frames || 0),
      idle: !!document.body.dataset.idle,
      w: document.getElementById("chart").width,
      css: document.getElementById("chart").getBoundingClientRect().toJSON(),
    }));
    const settle = () => page.waitForFunction(() => document.body.dataset.idle || document.body.dataset.error, null, { timeout: 30000 });
    // Mean colour of the word's box, in canvas pixels.
    const meanOver = () => page.evaluate(([x, y, w, h, k]) => {
      const c = document.getElementById("chart");
      const d = c.getContext("2d").getImageData(Math.round(x * k), Math.round(y * k), Math.max(1, Math.round(w * k)), Math.max(1, Math.round(h * k))).data;
      const m = [0, 0, 0];
      for (let i = 0; i < d.length; i += 4) for (let j = 0; j < 3; j++) m[j] += d[i + j];
      return m.map((v) => v / (d.length / 4));
    }, [ox + lamp[0] * scale, oy + lamp[1] * scale, lamp[2] * scale, lamp[3] * scale, dpr]);

    let s = await state();
    check(!s.error, `renders without error (${s.error || "none"})`);
    check(s.frames >= 1, `drew ${s.frames} frame(s)`);
    check(s.w === Math.ceil(s.css.width * dpr), `canvas is ${s.w} px for ${s.css.width} CSS px at ratio ${dpr}`);
    if (shots) await page.screenshot({ path: path.join(shots, `web-dpr${dpr}.png`) });

    const before = await meanOver();
    await page.mouse.click(s.css.x + ox + (lamp[0] + lamp[2] / 2) * scale, s.css.y + oy + (lamp[1] + lamp[3] / 2) * scale);
    await page.waitForFunction(() => !document.body.dataset.idle || document.body.dataset.error, null, { timeout: 5000 }).catch(() => {});
    await settle();
    const after = await meanOver();
    const s2 = await state();
    check(s2.frames - s.frames >= 3, `the click ran the fade over ${s2.frames - s.frames} frames and settled`);
    check(before[2] - after[2] > 15, `"${dump.word}" is highlighted (mean blue ${before[2].toFixed(1)} -> ${after[2].toFixed(1)})`);
    if (shots) await page.screenshot({ path: path.join(shots, `web-dpr${dpr}-selected.png`) });

    // Several separate zoom inputs, each settled, give latency samples.
    for (let i = 0; i < 5; i++) {
      const n = Number(await page.evaluate(() => document.body.dataset.frames));
      await page.keyboard.down("Control");
      await page.mouse.wheel(0, i % 2 ? 40 : -40);
      await page.keyboard.up("Control");
      await page.waitForFunction((k) => Number(document.body.dataset.frames) > k, n, { timeout: 5000 });
      await settle();
    }
    const s3 = await state();
    check(s3.frames > s2.frames, "ctrl-wheel zoom redrew");

    await page.setViewportSize({ width: 488, height: 900 });
    await page.waitForFunction((n) => Number(document.body.dataset.frames) > n, s3.frames, { timeout: 5000 });
    await settle();
    const s4 = await state();
    check(!s4.error && s4.w === Math.ceil(s4.css.width * dpr), `resized to ${s4.css.width} CSS px and redrew`);
    if (shots) await page.screenshot({ path: path.join(shots, `web-dpr${dpr}-narrow.png`) });
    // Idle: nothing may request a frame for two seconds after the last repaint.
    await settle();
    const idle0 = await page.evaluate(() => ({ raf: window.__raf, frames: Number(document.body.dataset.frames) }));
    await page.waitForTimeout(IDLE_MS);
    const idle1 = await page.evaluate(() => ({ raf: window.__raf, frames: Number(document.body.dataset.frames) }));
    const m = await page.evaluate(() => window.stavro.metrics());
    metrics[`dpr${dpr}`] = {
      devicePixelRatio: dpr,
      frames: m.frames,
      frame_ms: stats(m.frameMs),
      input_latency_ms: stats(m.latencyMs),
      wasm_heap_mb: Math.round(m.wasmHeapBytes / 1048.576) / 1000,
      js_heap_used_mb: m.jsHeapUsedBytes == null ? null : Math.round(m.jsHeapUsedBytes / 1048.576) / 1000,
      idle_seconds: IDLE_MS / 1000,
      idle_raf_requests: idle1.raf - idle0.raf,
      idle_frames_drawn: idle1.frames - idle0.frames,
    };
    console.log("  web metrics " + JSON.stringify(metrics[`dpr${dpr}`]));
    check(idle1.raf === idle0.raf && idle1.frames === idle0.frames, `idle: ${idle1.raf - idle0.raf} requestAnimationFrame requests and ${idle1.frames - idle0.frames} frames in ${IDLE_MS / 1000} s`);
    check(m.latencyMs.length >= 5, `measured input latency over ${m.latencyMs.length} events`);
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
