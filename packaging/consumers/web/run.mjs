// Serves this folder and checks the installed package in headless Chromium,
// on WebGL 2 (SwiftShader) and on the CPU.
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { chromium } from "playwright";

const root = import.meta.dirname;
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm" };
const server = http.createServer((req, res) => {
  const name = decodeURIComponent(new URL(req.url, "http://x").pathname);
  const file = path.join(root, name === "/" ? "index.html" : name);
  if (!file.startsWith(root + path.sep) || !fs.existsSync(file)) return void res.writeHead(404).end();
  res.writeHead(200, { "content-type": types[path.extname(file)] ?? "application/octet-stream" });
  fs.createReadStream(file).pipe(res);
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
const base = `http://127.0.0.1:${server.address().port}`;
const browser = await chromium.launch({
  args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
});

function check(ok, what) {
  if (!ok) throw new Error(`failed: ${what}`);
  console.log(`  ok  ${what}`);
}

try {
  for (const want of ["gl", "cpu"]) {
    const page = await browser.newPage({ viewport: { width: 800, height: 600 } });
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    page.on("requestfailed", (r) => errors.push(`${r.url()} failed`));
    page.on("response", (r) => r.ok() || errors.push(`${r.url()} is ${r.status()}`));
    await page.goto(`${base}/?want=${want}`);
    // The toolbar appears with the first frame and shrinks the canvas; the
    // engine follows and then stops asking for frames.
    await page.evaluate(() => window.result);
    await page.waitForFunction(() => document.body.dataset.idle);
    const got = await page.evaluate(async () => {
      const { api, element } = await window.result;
      const shot = await api.requestCapture();
      const colours = new Set();
      for (let i = 0; i < shot.data.length; i += 4) colours.add(shot.data.slice(i, i + 3).join());
      const canvas = element.querySelector("canvas").getBoundingClientRect();
      return {
        renderer: document.body.dataset.renderer,
        size: [shot.width, shot.height],
        canvas: [Math.round(canvas.width), Math.round(canvas.height)],
        colours: colours.size,
        buttons: element.querySelectorAll("#toolbar button").length,
        nodes: element.querySelectorAll(".mirror [data-node]").length,
        again: await window.again,
      };
    });
    console.log(want, JSON.stringify(got));
    check(got.renderer === want, `the ${want} renderer runs`);
    check(got.canvas[0] === 800 - 16 && got.canvas[1] > 200, "the drawing area fills its container");
    // A fractional CSS size rounds to a whole pixel.
    check(got.size.every((v, i) => Math.abs(v - got.canvas[i]) <= 1), "a frame has the canvas's pixels");
    check(got.colours > 20, `the view drew (${got.colours} colours)`);
    check(got.buttons > 0 && got.nodes > 0, "the toolbar and the accessibility tree are there");
    check(/already mounted/.test(got.again), "a second mount is refused");
    check(errors.length === 0, `no page errors ${errors.join("; ")}`);
    await page.close();
  }
} finally {
  await browser.close();
  server.close();
}
