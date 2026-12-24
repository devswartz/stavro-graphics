// The benchmark for a named device in the browser: index.html?device-check
// (docs/DEVICE-RESULTS.md). index.html loads it for that address only. It runs
// the M10 performance suite on the page's own renderer, then opens and
// closes 5 + 50 drawing areas (M11), judges both by the budgets the web CI
// uses and shows what the browser and device are with the results. Nothing
// is sent anywhere: the report is copied or saved by whoever runs it.
"use strict";
(() => {
  const S = window.stavro;
  // docs/M11-BUDGETS.md, the web rows. The M10 budgets are in the engine.
  const M11 = {
    gl: { cold: 1000, median: 300, p95: 500 },
    cpu: { cold: 1000, median: 400, p95: 600 },
    dispose: { median: 50, p95: 100 },
    growthMb: 8,
  };
  const round = (v) => (Number.isFinite(v) ? Math.round(v * 100) / 100 : null);
  const pct = (values, q) => {
    const v = [...values].sort((a, b) => a - b);
    return v.length ? v[Math.max(1, Math.ceil(q * v.length)) - 1] : NaN;
  };
  const frame = () => new Promise((r) => requestAnimationFrame(r));
  async function until(what, condition, ms = 30000) {
    const end = performance.now() + ms;
    while (!condition()) {
      if (document.body.dataset.error) throw new Error(document.body.dataset.error);
      if (performance.now() > end) throw new Error(`${what}: nothing after ${ms / 1000} s`);
      await frame();
    }
  }

  function identity(renderer) {
    const m = JSON.parse(S.machine());
    const ua = navigator.userAgentData;
    return {
      os: (ua && ua.platform) || navigator.platform || null,
      user_agent: m.user_agent,
      // Browsers do not name the CPU: the table's own column has it.
      cpu: null,
      logical_cores: m.logical_cores,
      device_memory_gb: m.device_memory_gb,
      gpu: m.gl_renderer || null,
      gpu_is_software: m.gl_renderer ? /swiftshader|llvmpipe|softpipe|software|basic render/i.test(m.gl_renderer) : null,
      renderer,
      device_pixel_ratio: devicePixelRatio,
      screen: [screen.width, screen.height],
      window: [innerWidth, innerHeight],
    };
  }

  async function lifecycle(renderer, say) {
    const live = S.stats().live;
    const create = [];
    const dispose = [];
    let warmHeap = 0;
    for (let i = 0; i < 55; i++) {
      if (i % 5 === 0) say(`Opening and closing drawing areas: ${i} of 55 …`);
      const t0 = performance.now();
      const id = S.createArea();
      await until("a new area", () => { const m = S.metrics(id); return m && m.frames > 0; });
      const t1 = performance.now();
      S.closeArea(id);
      await until("closing an area", () => S.stats().live === live);
      create.push(t1 - t0);
      dispose.push(performance.now() - t1);
      if (i === 4) warmHeap = S.stats().heapBytes;
    }
    const growth = (S.stats().heapBytes - warmHeap) / 1048576;
    const b = M11[renderer];
    const checks = [
      ["create_cold", create[0], b.cold],
      ["create_warm_median", pct(create.slice(5), 0.5), b.median],
      ["create_warm_p95", pct(create.slice(5), 0.95), b.p95],
      ["dispose_median", pct(dispose.slice(5), 0.5), M11.dispose.median],
      ["dispose_p95", pct(dispose.slice(5), 0.95), M11.dispose.p95],
      ["heap_growth_mb", growth, M11.growthMb],
    ].map(([check, v, budget]) => ({ check, measured: round(v), budget, pass: v <= budget }));
    return { cycles: 50, checks, pass: checks.every((c) => c.pass) };
  }

  const show = (v) => (typeof v === "object" ? JSON.stringify(v) : String(v));

  async function run() {
    const out = document.createElement("section");
    out.id = "device-check";
    out.style.cssText = "position:fixed;inset:8% 6%;z-index:9;overflow:auto;padding:16px;background:#fff;border:2px solid #20272f;border-radius:6px";
    out.hidden = true;
    const status = document.getElementById("status");
    const say = (t) => { status.textContent = t; };
    document.body.append(out);
    const report = { check: "device-check", app: "stavro-graphics-web", pass: false };
    try {
      await until("the page", () => document.body.dataset.ready && document.body.dataset.idle, 180000);
      const renderer = S.metrics(0).renderer;
      report.identity = identity(renderer);
      say("Performance suite: about a minute. Leave this tab in front …");
      const m10 = await S.requestPerfCheck();
      report.m10 = m10;
      report.m11 = await lifecycle(renderer, say);
      report.pass = m10.pass === true && report.m11.pass;
    } catch (e) {
      report.error = String((e && e.message) || e);
    }
    present(out, report);
    say(report.pass ? "Device check: every budget is met." : "Device check: something did not pass, see the table.");
    window.stavroDeviceCheck = report;
    document.body.dataset.deviceCheck = report.pass ? "pass" : "fail";
  }

  function present(out, report) {
    const text = JSON.stringify(report, null, 2);
    const add = (tag, content, to = out) => { const e = document.createElement(tag); if (content != null) e.textContent = content; to.append(e); return e; };
    add("h2", `Device check: ${report.pass ? "passed" : "not passed"}`);
    if (report.error) add("p", `Stopped: ${report.error}`);
    const table = add("table");
    const row = (cells, tag = "td") => { const r = add("tr", null, table); for (const c of cells) add(tag, show(c), r).style.cssText = "text-align:left;padding:2px 12px 2px 0"; };
    for (const [k, v] of Object.entries(report.identity || {})) row([k, v === null ? "not known" : v]);
    row(["Check", "Measured", "Budget", "Result"], "th");
    for (const c of [...((report.m10 || {}).checks || []), ...((report.m11 || {}).checks || [])]) {
      if (typeof c.measured === "number") row([c.check, c.measured, c.budget, c.pass ? "pass" : "FAIL"]);
      else row([c.check, "", "", c.pass ? "pass" : "FAIL"]);
    }
    if (report.identity && report.identity.gpu_is_software) add("p", "WebGL runs in software here, so this does not describe a graphics card.");
    const copy = add("button", "Copy report");
    copy.addEventListener("click", () => navigator.clipboard.writeText(text).then(() => { copy.textContent = "Copied"; }, () => { copy.textContent = "Copy refused: use Save"; }));
    const save = add("a", "Save report");
    save.href = URL.createObjectURL(new Blob([text + "\n"], { type: "application/json" }));
    save.download = "device-check-web.json";
    save.style.marginLeft = "12px";
    out.hidden = false;
  }

  run();
})();
