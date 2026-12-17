// Stavro Graphics web page glue (M0 chart ... M11 native integration).
// The Rust host (web/src/web.rs) owns every drawing area's engine, layout
// and drawing; this file only
//   * queues input as text lines per drawing area (CSS pixels,
//     performance.now() milliseconds; formats are parsed by web/src/host.rs),
//   * creates the WebGL 2 context an area draws into, or copies CPU frames,
//   * builds the HTML controls from the engine's command catalog and reflects
//     the engine's control state back into them,
//   * mirrors the engine's accessibility tree as DOM over the canvas,
//   * creates and disposes drawing areas (each: its own canvas and context).
// Several areas can live on the page. Rust-called functions act on the area
// the Rust loop selected with stavro.use(id); the test hooks (requestCapture,
// metrics, ...) take an optional area id and default to the first area.
"use strict";
(function () {
  const params = new URLSearchParams(location.search);
  const APPLE = /Mac|iPhone|iPad|iPod/.test(navigator.platform || navigator.userAgent);
  const status = document.getElementById("status");
  const toolbar = document.getElementById("toolbar");
  const areas = new Map(); // id -> Area
  const globalQueue = []; // "@new id" / "@close id", ahead of every area's input
  const summaryWaiters = [];
  const exportWaiters = [];
  const files = {};
  const stats = { created: 1, disposed: 0, webglContexts: 0, lostOnDispose: 0, warnings: [] };
  let resume = null; // set while the Rust loop is paused
  let cur = -1; // the area the Rust loop is working on (-1: the first)
  let nextId = 1;
  let active = null; // the area that last had focus (the toolbar acts on it)
  let failed = false;
  let tickAt = 0;
  let catalog = [];
  let ui = null; // the built toolbar: { refs by command id }

  // Count the browser's own "too many WebGL contexts" warning.
  const warn = console.warn.bind(console);
  console.warn = (...a) => {
    const s = a.map(String).join(" ");
    if (/Too many active WebGL contexts/i.test(s)) stats.warnings.push(s);
    warn(...a);
  };

  const HOOKS = new Set(["capture", "ink-summary", "motion-summary", "viewport-summary", "viewport-check", "curl-check", "curl-summary", "text-check", "text-geometry", "text-summary", "print-check", "perf-check", "perf-resume", "integration-check", "regression-check", "access-summary"]);
  const num = (v) => Math.round(v * 1000) / 1000;

  class Area {
    constructor(id, el) {
      this.id = id;
      this.el = el;
      this.canvas = el.querySelector("canvas");
      this.mirror = el.querySelector(".mirror");
      this.live = el.querySelector(".live");
      this.queue = [];
      this.renderer = null;
      this.rendererWhy = "";
      this.ctx = null; // 2D context, CPU renderer only
      this.glHandle = 0;
      this.gpuBytes = null;
      this.captureWaiters = [];
      this.page = null;
      this.frames = 0;
      this.closing = false;
      this.pendingInputs = [];
      this.latencyMs = [];
      this.latencyKinds = [];
      this.pendingKind = null;
      this.pendingInk = null;
      this.inkLatencyMs = [];
      this.pointerLines = 0;
      this.coalescedExtra = 0;
      this.predictedLines = 0;
      this.frameMs = [];
      this.wasmHeapBytes = 0;
      this.perfLoss = null;
      this.inkState = null; // the engine's control state (JSON)
      this.nodes = new Map(); // access tree id -> { el, json }
      this.lastTree = "";
      this.announced = { zoom: null, selected: null };
      this.announceTimer = 0;
    }
    cssSize() {
      const r = this.canvas.getBoundingClientRect();
      return [Math.max(1, r.width), Math.max(1, r.height)];
    }
    local(e) {
      const r = this.canvas.getBoundingClientRect();
      return [e.clientX - r.left, e.clientY - r.top];
    }
    push(line) {
      if (this.closing) return;
      const q = this.queue;
      if (line.startsWith("resize ") && q.length && q[q.length - 1].startsWith("resize ")) {
        q[q.length - 1] = line; // consecutive resizes collapse to the last
      } else {
        q.push(line);
      }
      // Latency is timed from user input only. Test hooks (summaries, the
      // acceptance suite, captures) produce no frame of their own.
      if (!line.startsWith("resize ") && !HOOKS.has(line) && !line.startsWith("focus ") && !line.startsWith("blur")) {
        if (!this.pendingInputs.length) this.pendingKind = line.split(" ", 1)[0];
        this.pendingInputs.push(performance.now());
      }
      if (line.startsWith("pointer ")) {
        this.pointerLines += 1;
        if (this.pendingInk === null) this.pendingInk = performance.now();
      }
      wake();
    }
    frameDone(pageWidth) {
      if (this.page) this.page[0] = pageWidth;
      const done = performance.now();
      this.frameMs.push(done - tickAt);
      if (this.pendingInputs.length) {
        this.latencyMs.push(done - this.pendingInputs[0]);
        this.latencyKinds.push(this.pendingKind);
      }
      this.pendingInputs.length = 0;
      if (this.pendingInk !== null) this.inkLatencyMs.push(done - this.pendingInk);
      this.pendingInk = null;
      this.frames += 1;
      this.wasmHeapBytes = HEAPU8.buffer.byteLength; // eslint-disable-line no-undef
      if (this.id === 0) document.body.dataset.frames = String(this.frames);
      this.el.dataset.frames = String(this.frames);
      report();
    }
    sizeCanvas(w, h) {
      if (this.canvas.width !== w || this.canvas.height !== h) {
        this.canvas.width = w;
        this.canvas.height = h;
      }
    }
  }

  const first = () => areas.get(0);
  const A = () => (cur >= 0 && areas.get(cur)) || first();
  const pick = (id) => (id == null ? first() : areas.get(id));

  function wake() {
    delete document.body.dataset.idle;
    if (resume) {
      const r = resume;
      resume = null;
      r();
    }
  }
  function anyQueued() {
    return globalQueue.length > 0 || [...areas.values()].some((a) => a.queue.length > 0);
  }
  function report() {
    const a = first();
    if (!failed && a && a.page) {
      const name = a.renderer === "gl" ? "WebGL 2 (Skia Ganesh, wasm)" : `CPU Skia raster (wasm)${a.rendererWhy ? ` (${a.rendererWhy})` : ""}`;
      status.textContent = `Renderer: ${name} · page ${a.page[0]} pt · devicePixelRatio ${devicePixelRatio} · ${a.frames} frames` + (areas.size > 1 ? ` · ${areas.size} drawing areas` : "");
    }
  }

  // ---- Controls -----------------------------------------------------------
  // The toolbar is generated from the engine's command catalog (id, label,
  // group, shortcut, kind). `send` is the input line the command stands for.
  const el = (tag, attrs, ...kids) => {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) {
      if (k === "text") e.textContent = v;
      else if (v !== null && v !== undefined && v !== false) e.setAttribute(k, v === true ? "" : String(v));
    }
    for (const k of kids) e.append(k);
    return e;
  };
  const targetArea = () => active && areas.has(active.id) ? active : first();
  function command(item, extra) {
    const a = targetArea();
    if (!a) return;
    const send = item.send || `command ${item.id}`;
    a.push(`${send}${extra ? " " + extra : ""} ${performance.now()}`);
  }
  function group(name, label) {
    const fs = el("fieldset", { "data-group": name }, el("legend", { text: label }));
    toolbar.append(fs);
    return fs;
  }
  function buildToolbar(items) {
    catalog = items;
    toolbar.replaceChildren();
    ui = { cmd: {} };
    const groups = {};
    const fieldset = (g) => groups[g] || (groups[g] = group(g, g));
    let toolN = 0;
    for (const item of items) {
      const g = item.group || "Other";
      const fs = fieldset(g);
      const title = item.shortcut ? `${item.label} (${item.shortcut})` : item.label;
      let ref;
      switch (item.kind) {
        case "card": {
          let sel = fs.querySelector("select[data-card]");
          if (!sel) {
            sel = el("select", { "data-card": true, "aria-label": "Card" });
            sel.addEventListener("change", () => {
              const it = catalog.find((c) => c.id === sel.value);
              if (it) command(it);
            });
            fs.append(sel);
          }
          sel.append(el("option", { value: item.id, text: item.label }));
          ref = { select: sel };
          break;
        }
        case "tool":
        case "colour": {
          const name = item.kind;
          const input = el("input", { type: "radio", name: `${name}-group`, value: item.id, "data-line": (item.send || "").replace(/^control /, ""), "aria-label": item.kind === "colour" ? item.label : null, title });
          const label = el("label", { class: item.kind === "colour" ? "choice swatch" : "choice", title }, input, el("span", item.kind === "colour" ? { style: `background:${item.css || "#888"}` } : { text: item.label }));
          input.addEventListener("change", () => input.checked && command(item));
          if (name === "tool") toolN += 1;
          fs.dataset.kind = name;
          fs.querySelector("legend").textContent = name === "tool" ? "Tool" : "Colour";
          fs.setAttribute("role", "radiogroup");
          fs.setAttribute("aria-label", name === "tool" ? "Tool" : "Colour");
          fs.append(label);
          ref = { input };
          break;
        }
        case "width": {
          let sel = fs.querySelector("select[data-width]");
          if (!sel) {
            const lab = el("label", { text: "Width " });
            sel = el("select", { "data-width": true, "aria-label": "Pen width" });
            sel.addEventListener("change", () => {
              const it = catalog.find((c) => c.id === sel.value);
              if (it) command(it);
            });
            lab.append(sel);
            fs.append(lab);
          }
          sel.append(el("option", { value: item.id, text: item.label }));
          ref = { select: sel };
          break;
        }
        case "toggle": {
          const input = el("input", { type: "checkbox", "data-line": (item.send || "").replace(/^control /, ""), title });
          input.addEventListener("change", () => command(item, input.checked ? "on" : "off"));
          fs.append(el("label", { class: "check", title }, input, item.label));
          ref = { input };
          break;
        }
        default: {
          const b = el("button", { type: "button", "data-line": (item.send || "").replace(/^control /, ""), title, text: item.label });
          if (item.kind === "action" || item.kind === "step") b.dataset.id = item.id;
          b.addEventListener("click", () => command(item));
          fs.append(b);
          ref = { button: b };
          if (item.id === "zoom-out") {
            ui.zoom = el("output", { "aria-label": "Zoom", text: "100%" });
            fs.append(ui.zoom);
            ui.zoomAfter = true;
          }
        }
      }
      ui.cmd[item.id] = Object.assign(ref, { item });
    }
    // Page exports are page controls, not engine commands (M9).
    const ex = group("Export", "Export");
    for (const [what, label, title] of [
      ["pdf", "Page PDF", "The annotated page as PDF, in the paper the print preview shows (Ctrl/Cmd+P; A toggles Letter/A4). Print it at Actual size."],
      ["png", "Page PNG", "The annotated page as a 300 dpi PNG"],
    ]) {
      const b = el("button", { type: "button", "data-export": what, title, text: label });
      b.addEventListener("click", () => {
        const a = targetArea();
        a.push(`print-export ${what}`);
        exportWaiters.push((name, bytes) => {
          const type = name.endsWith(".pdf") ? "application/pdf" : "image/png";
          const url = URL.createObjectURL(new Blob([bytes], { type }));
          const link = document.createElement("a");
          link.href = url;
          link.download = name;
          document.body.append(link);
          link.click();
          link.remove();
          setTimeout(() => URL.revokeObjectURL(url), 60000);
        });
      });
      ex.append(b);
    }
    // Drawing areas: create and close (the lifecycle the milestone checks).
    const ar = group("Areas", "Drawing areas");
    const bn = el("button", { type: "button", id: "new-area", text: "New drawing area" });
    const bc = el("button", { type: "button", id: "close-area", text: "Close drawing area", disabled: true });
    bn.addEventListener("click", () => createArea());
    bc.addEventListener("click", () => closeLast());
    ar.append(bn, bc);
    ui.close = bc;
    reflect();
  }

  // Reflect the active area's control state into the controls.
  function reflect() {
    if (!ui) return;
    const a = targetArea();
    const s = (a && a.inkState) || {};
    for (const ref of Object.values(ui.cmd)) {
      const id = ref.item.id;
      const kind = ref.item.kind;
      if (kind === "tool") ref.input.checked = s.tool === ref.item.value;
      else if (kind === "colour") ref.input.checked = s.color && ref.item.value === s.color.slice(0, 3).join(",");
      else if (kind === "toggle") ref.input.checked = !!s.smoothing;
      else if (kind === "action" && (id === "undo" || id === "redo")) ref.button.disabled = !s[`can_${id}`];
    }
    for (const sel of toolbar.querySelectorAll("select[data-width]")) {
      const hit = Object.values(ui.cmd).find((r) => r.item.kind === "width" && Number(r.item.value) === s.width);
      if (hit) sel.value = hit.item.id;
    }
    if (ui.zoom && typeof s.zoom === "number") ui.zoom.textContent = `${Math.round(s.zoom * 100)}%`;
    if (ui.close) ui.close.disabled = areas.size < 2;
  }

  // ---- Accessibility mirror -----------------------------------------------
  // The engine's accessibility tree as DOM over the canvas. Updated only
  // when the tree changed (the page compares the JSON text), by node id.
  const ROLE = { heading: "heading", paragraph: "paragraph", button: "button", textbox: "textbox", image: "img", img: "img", group: "group", list: "list", listitem: "listitem", link: "button", document: "group" };
  function boundsOf(n) {
    const b = n.bounds;
    if (Array.isArray(b)) return b;
    return b ? [b.x, b.y, b.w ?? b.width, b.h ?? b.height] : [0, 0, 0, 0];
  }
  function applyNode(area, n, e) {
    const role = ROLE[n.role] || "group";
    if (e.dataset.role !== role) {
      e.dataset.role = role;
      e.setAttribute("role", role);
    }
    const set = (k, v) => (v === null || v === undefined || v === false ? e.removeAttribute(k) : e.setAttribute(k, String(v)));
    const text = role === "heading" || role === "paragraph" || role === "textbox" ? n.value ?? n.label ?? "" : null;
    if (text !== null) {
      if (e.textContent !== text) e.textContent = text;
      if (role === "textbox") set("aria-label", n.label);
      else e.removeAttribute("aria-label");
    } else {
      set("aria-label", n.label);
    }
    set("aria-description", [n.description, n.caret != null && role === "textbox" ? `caret ${n.caret}` : null, n.selection && n.selection[0] !== n.selection[1] ? `selected ${n.selection[0]} to ${n.selection[1]}` : null].filter(Boolean).join(", ") || null);
    if (role === "heading") set("aria-level", n.level || 2);
    if (role === "textbox") set("aria-multiline", "true");
    set("aria-current", n.focused ? "true" : null);
    set("aria-selected", n.selected && role === "listitem" ? "true" : null);
    if (role === "button") e.tabIndex = -1;
    e.dataset.node = n.id;
  }
  function applyTree(area, tree) {
    const nodes = tree.nodes || [];
    const byId = new Map(nodes.map((n) => [n.id, n]));
    const live = new Set();
    // Create or update in tree order; remove what vanished.
    for (const n of nodes) {
      live.add(n.id);
      let entry = area.nodes.get(n.id);
      if (!entry) {
        const e = document.createElement(n.role === "heading" ? "div" : "div");
        entry = { el: e, json: "" };
        area.nodes.set(n.id, entry);
        if (n.actions && n.actions.includes("click")) {
          e.addEventListener("click", () => area.push(`access ${n.id} click ${performance.now()}`));
        }
      }
      const json = JSON.stringify(n);
      if (entry.json !== json) {
        entry.json = json;
        applyNode(area, n, entry.el);
      }
      const parent = n.parent != null && n.parent !== n.id ? area.nodes.get(n.parent) : null;
      const host = parent ? parent.el : area.mirror;
      const [x, y, w, h] = boundsOf(n);
      const [px, py] = parent ? boundsOf(byId.get(n.parent)) : [0, 0];
      const st = entry.el.style;
      st.left = `${x - px}px`; st.top = `${y - py}px`; st.width = `${w}px`; st.height = `${h}px`;
      if (entry.el.parentNode !== host) host.append(entry.el);
    }
    for (const [id, entry] of area.nodes) {
      if (!live.has(id)) {
        entry.el.remove();
        area.nodes.delete(id);
      }
    }
    // Keep sibling order equal to tree order (reading order).
    let last = null;
    for (const n of nodes) {
      const e = area.nodes.get(n.id).el;
      const parent = e.parentNode;
      const expect = last && last.parentNode === parent ? last.nextSibling : parent.firstChild;
      if (e !== expect && (!last || last.parentNode === parent)) parent.insertBefore(e, expect);
      last = e;
    }
  }
  function announce(area, text) {
    clearTimeout(area.announceTimer);
    area.announceTimer = setTimeout(() => { area.live.textContent = text; }, 300);
  }

  // ---- Areas: create and dispose -------------------------------------------
  function newAreaElement(id) {
    const wrap = el("div", { class: "area", id: `area-${id}`, "data-area": id, tabindex: 0, role: "application", "aria-roledescription": "drawing area", "aria-label": `Drawing area ${id + 1}` });
    wrap.append(
      el("canvas", { id: `chart-${id}`, tabindex: -1, "aria-hidden": "true" }),
      el("div", { class: "mirror", role: "group", "aria-label": "Drawing area contents" }),
      el("div", { class: "live", role: "status", "aria-live": "polite", "aria-atomic": "true" }),
    );
    return wrap;
  }
  function createArea() {
    const id = nextId++;
    const wrap = newAreaElement(id);
    document.getElementById("extras").append(wrap);
    const area = new Area(id, wrap);
    areas.set(id, area);
    attachInput(area);
    stats.created += 1;
    globalQueue.push(`@new ${id}`);
    observe(area);
    reflect();
    wake();
    return id;
  }
  function closeLast() {
    const ids = [...areas.keys()].filter((i) => i !== 0 && !areas.get(i).closing);
    if (ids.length) closeArea(ids[ids.length - 1]);
  }
  function closeArea(id) {
    const a = areas.get(id);
    if (!a || id === 0 || a.closing) return;
    a.closing = true;
    globalQueue.push(`@close ${id}`);
    wake();
  }
  // Rust dropped the area's engine and surface: release the context, the
  // canvas and every listener.
  function disposed() {
    const a = A();
    if (!a || a.id === 0) return;
    if (a.renderer === "gl") {
      const gl = a.canvas.getContext("webgl2");
      const ext = gl && gl.getExtension("WEBGL_lose_context");
      if (ext) {
        ext.loseContext();
        stats.lostOnDispose += 1;
      }
      if (typeof GL !== "undefined" && a.glHandle && GL.deleteContext) GL.deleteContext(a.glHandle);
      stats.webglContexts -= 1;
    }
    a.ro.disconnect();
    if (active === a) active = first();
    a.el.remove();
    areas.delete(a.id);
    stats.disposed += 1;
    cur = -1;
    reflect();
    report();
  }
  function observe(area) {
    area.ro = new ResizeObserver(() => resized(area));
    area.ro.observe(area.canvas);
  }
  function resized(area) {
    const [w, h] = area.cssSize();
    area.push(`resize ${w} ${h} ${devicePixelRatio}`);
  }
  // A devicePixelRatio change (browser zoom, moving to another display) only
  // changes the raster size, never the layout.
  (function watchRatio() {
    matchMedia(`(resolution: ${devicePixelRatio}dppx)`).addEventListener(
      "change", () => { for (const a of areas.values()) resized(a); watchRatio(); }, { once: true });
  })();

  // ---- window.stavro --------------------------------------------------------
  const api = {
    // -- called by the Rust loop (act on the area selected by use()) --
    use(id) {
      cur = id;
      const a = areas.get(id);
      if (a && a.renderer === "gl" && a.glHandle) GL.makeContextCurrent(a.glHandle);
    },
    size() {
      const [w, h] = A().cssSize();
      return `${w} ${h} ${devicePixelRatio}`;
    },
    take() {
      tickAt = performance.now();
      const out = globalQueue.splice(0);
      for (const a of areas.values()) {
        for (const l of a.queue) out.push(`@${a.id} ${l}`);
        a.queue.length = 0;
      }
      return out.join("\n");
    },
    paused(resumeLoop) {
      if (anyQueued()) {
        resumeLoop();
      } else {
        resume = resumeLoop;
        document.body.dataset.idle = "1";
      }
    },
    ready(w, h) {
      const a = A();
      a.page = [w, h];
      a.el.dataset.ready = "1";
      if (a.id === 0) document.body.dataset.ready = "1";
      report();
    },
    // Called by the Rust host before an area's first frame.
    startRenderer() {
      const a = A();
      const want = params.get("renderer");
      const glError = params.get("glerror");
      const use = (r, why) => {
        a.renderer = r;
        a.rendererWhy = why;
        a.el.dataset.renderer = r;
        if (a.id === 0) {
          document.body.dataset.renderer = r;
          if (why) document.body.dataset.rendererWhy = why;
        }
        return r;
      };
      if (glError) return use("cpu", `WebGL failed: ${glError}`);
      if (want === "cpu") return use("cpu", "?renderer=cpu");
      if (typeof GL === "undefined" || typeof WebGL2RenderingContext === "undefined") return use("cpu", "no WebGL 2");
      // Emscripten's GL library creates the context, so Skia's GL calls
      // reach it; nothing is preserved between frames (no readback).
      const handle = GL.createContext(a.canvas, {
        majorVersion: 2, minorVersion: 0, alpha: true, depth: false, stencil: true,
        antialias: false, premultipliedAlpha: true, preserveDrawingBuffer: false,
      });
      if (!handle) return use("cpu", "no WebGL 2");
      a.glHandle = handle;
      GL.makeContextCurrent(handle);
      stats.webglContexts += 1;
      a.canvas.addEventListener("webglcontextlost", (e) => {
        e.preventDefault();
        if (a.closing) return;
        if (a.perfLoss) {
          // M10's simulated loss: ask for the context back; the suite
          // resumes on webglcontextrestored.
          setTimeout(() => a.perfLoss.restoreContext(), 0);
          return;
        }
        cur = a.id;
        api.fail("the WebGL context was lost; reload the page (or open it with ?renderer=cpu)");
      });
      a.canvas.addEventListener("webglcontextrestored", () => {
        if (!a.perfLoss) return;
        a.perfLoss = null;
        a.push("perf-resume");
      });
      return use("gl", "");
    },
    // Skia could not use the WebGL context: reload on the CPU renderer.
    glFailed(message) {
      const url = new URL(location.href);
      url.searchParams.set("renderer", "cpu");
      url.searchParams.set("glerror", message);
      console.warn("stavro: WebGL renderer failed, falling back to CPU:", message);
      location.replace(url.href);
    },
    // WebGL: size the drawing buffer to the backing store before a frame.
    sizeCanvas(w, h) { A().sizeCanvas(w, h); },
    // WebGL: the frame is in the drawing buffer; the browser presents it
    // when the frame callback returns.
    presented(pageWidth, gpuResourceBytes) {
      const a = A();
      a.gpuBytes = gpuResourceBytes;
      a.frameDone(pageWidth);
    },
    // CPU: copy the finished frame to the canvas.
    blit(heap, address, w, h, pageWidth) {
      const a = A();
      a.sizeCanvas(w, h);
      if (!a.ctx) a.ctx = a.canvas.getContext("2d");
      const bytes = new Uint8ClampedArray(heap.buffer, address, w * h * 4).slice();
      a.ctx.putImageData(new ImageData(bytes, w, h), 0, 0);
      a.frameDone(pageWidth);
    },
    // M10: a suite frame on the CPU renderer (not a page frame).
    perfBlit(heap, address, w, h) {
      const a = A();
      a.sizeCanvas(w, h);
      if (!a.ctx) a.ctx = a.canvas.getContext("2d");
      const bytes = new Uint8ClampedArray(heap.buffer, address, w * h * 4).slice();
      a.ctx.putImageData(new ImageData(bytes, w, h), 0, 0);
    },
    // M10: lose the WebGL context on purpose (WEBGL_lose_context).
    loseContext() {
      const a = A();
      const gl = a.canvas.getContext("webgl2");
      const ext = gl && gl.getExtension("WEBGL_lose_context");
      if (!ext) return "no WEBGL_lose_context";
      a.perfLoss = ext;
      ext.loseContext();
      return "ok";
    },
    machine() {
      const a = A();
      const m = { user_agent: navigator.userAgent, logical_cores: navigator.hardwareConcurrency || null, device_memory_gb: navigator.deviceMemory || null };
      if (a.renderer === "gl") {
        const gl = a.canvas.getContext("webgl2");
        const info = gl && gl.getExtension("WEBGL_debug_renderer_info");
        m.gl_renderer = gl ? gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER) : null;
      }
      return JSON.stringify(m);
    },
    // The Rust loop consumed input this tick and drew nothing for it.
    noFrame() {
      const a = A();
      a.pendingInputs.length = 0;
      a.pendingInk = null;
    },
    captured(heap, address, w, h) {
      const data = new Uint8Array(heap.buffer, address, w * h * 4).slice();
      const r = A().captureWaiters.shift();
      if (r) r({ width: w, height: h, data });
    },
    // The engine's command catalog (JSON), once, before the first frame.
    setCatalog(items) { if (!ui) buildToolbar(items); },
    // The engine's control state after each change (JSON).
    ink(state) {
      const a = A();
      a.inkState = state;
      if (a.id === 0) document.body.dataset.tool = state.tool;
      if (a === targetArea()) reflect();
      if (state.zoom != null) {
        const z = Math.round(state.zoom * 100);
        if (a.announced.zoom !== null && a.announced.zoom !== z) announce(a, `Zoom ${z}%`);
        a.announced.zoom = z;
      }
    },
    // The engine's accessibility tree (JSON) after a change.
    access(tree) {
      const a = A();
      const text = JSON.stringify(tree);
      if (text === a.lastTree) return;
      a.lastTree = text;
      applyTree(a, tree);
      const sel = (tree.nodes || []).find((n) => n.selected && n.role !== "textbox");
      const key = sel ? sel.id : null;
      if (a.announced.selected !== key) {
        if (key !== null && a.announced.selected !== undefined) announce(a, `Selected ${sel.label || ""}`.trim());
        a.announced.selected = key;
      }
    },
    printFile(name, heap, address, length) {
      files[name] = new Uint8Array(heap.buffer, address, length).slice();
    },
    exported(name) {
      const w = exportWaiters.shift();
      if (w) w(name, files[name]);
      delete files[name];
    },
    disposed,
    summary(v) {
      const w = summaryWaiters.shift();
      if (w) w(v);
    },
    fail(message) {
      failed = true;
      status.textContent = "Error: " + message;
      status.className = "error";
      document.body.dataset.error = message;
      console.error("stavro:", message);
    },

    // -- test hooks and page API (act on area `id`, default the first) --
    metrics(id) {
      const a = pick(id);
      const m = performance.memory; // Chromium only
      return {
        renderer: a.renderer,
        frames: a.frames,
        frameMs: a.frameMs.slice(),
        latencyMs: a.latencyMs.slice(),
        latencyKinds: a.latencyKinds.slice(),
        inkLatencyMs: a.inkLatencyMs.slice(),
        pointerLines: a.pointerLines,
        coalescedExtra: a.coalescedExtra,
        predictedLines: a.predictedLines,
        wasmHeapBytes: a.wasmHeapBytes,
        gpuResourceBytes: a.gpuBytes,
        jsHeapUsedBytes: m ? m.usedJSHeapSize : null,
      };
    },
    inkState(id) { return pick(id).inkState; },
    requestCapture(id) {
      const a = pick(id);
      return new Promise((resolve) => { a.captureWaiters.push(resolve); a.push("capture"); });
    },
    hook(name, id) {
      const a = pick(id);
      return new Promise((resolve) => { summaryWaiters.push(resolve); a.push(name); });
    },
    requestExport(what) {
      return new Promise((resolve) => {
        exportWaiters.push((name, bytes) => resolve({ name, bytes }));
        first().push(`print-export ${what}`);
      });
    },
    takeFiles() {
      const out = Object.assign({}, files);
      for (const k of Object.keys(files)) delete files[k];
      return out;
    },
    replay(text, id) {
      const a = pick(id);
      for (const l of text.split("\n").map((x) => x.trim())) if (l && !l.startsWith("#")) a.push(l);
    },
    // Drawing areas (the M11 lifecycle).
    createArea,
    closeArea,
    areaIds() { return [...areas.keys()]; },
    stats() {
      return { live: areas.size, canvases: document.querySelectorAll(".area canvas").length, ...stats, warnings: stats.warnings.slice(), heapBytes: typeof HEAPU8 === "undefined" ? 0 : HEAPU8.buffer.byteLength }; // eslint-disable-line no-undef
    },
    catalog() { return catalog; },
  };
  // The older per-suite request functions are the generic hook.
  for (const [fn, line] of Object.entries({
    requestPerfCheck: "perf-check", requestSummary: "ink-summary", requestMotion: "motion-summary",
    requestViewport: "viewport-summary", requestPathsCheck: "paths-check", requestImagesCheck: "images-check",
    requestImages: "images-summary", requestNestedCheck: "nested-check", requestNested: "nested-summary",
    requestCurlCheck: "curl-check", requestCurl: "curl-summary", requestTextCheck: "text-check",
    requestTextGeometry: "text-geometry", requestText: "text-summary", requestPrintCheck: "print-check",
    requestViewportCheck: "viewport-check", requestIntegrationCheck: "integration-check",
    requestAccess: "access-summary",
  })) api[fn] = (id) => api.hook(line, id);
  window.stavro = api;

  // ---- Input ----------------------------------------------------------------
  // Modifiers (M8): `c` is the platform's command key, Cmd on Apple
  // platforms and Ctrl elsewhere.
  function modsOf(e) {
    return (e.shiftKey ? "s" : "") + (e.altKey ? "a" : "") + ((APPLE ? e.metaKey : e.ctrlKey) ? "c" : "");
  }
  const kindOf = (e) => (e.pointerType === "pen" ? "pen" : e.pointerType === "touch" ? "touch" : "mouse");
  function sampleLine(area, e, phase, ev) {
    const [x, y] = area.local(ev);
    let line = `pointer ${e.pointerId} ${kindOf(e)} ${phase} ${num(x)} ${num(y)} ${num(ev.timeStamp)}`;
    if (e.pointerType === "pen") {
      if (phase !== "up" && phase !== "cancel" && ev.pressure > 0) line += ` p=${num(ev.pressure)}`;
      if (typeof ev.altitudeAngle === "number" && typeof ev.azimuthAngle === "number") {
        line += ` tilt=${num(ev.altitudeAngle)},${num(ev.azimuthAngle)}`;
      }
      if (ev.buttons & 32 || ev.button === 5) line += " eraser";
    }
    const m = modsOf(e);
    if (m) line += ` mods=${m}`;
    return line;
  }

  // Keys: one unmodified printable key press, no auto-repeat or composition.
  // Ink shortcuts: V P H E tools, 1-4 colours, [ ] width, S smoothing,
  // Ctrl/Cmd+Z undo, Ctrl/Cmd+Shift+Z or Ctrl+Y redo.
  const TOOLS = { v: "select", p: "pen", h: "highlighter", e: "eraser" };
  function shortcut(area, e) {
    const k = e.key.toLowerCase();
    const s = area.inkState;
    if (e.ctrlKey || e.metaKey) {
      if (k === "z") return e.shiftKey ? "redo" : "undo";
      if (k === "y") return "redo";
      return null;
    }
    if (e.altKey || e.shiftKey) return null;
    if (TOOLS[k]) return TOOLS[k];
    if (k === "s" && s) return `smooth ${s.smoothing ? "off" : "on"}`;
    const it = catalog.find((c) => c.kind === "colour" && c.shortcut === k);
    if (it) return it.send.replace(/^control /, "");
    if ((k === "[" || k === "]") && s) {
      const widths = catalog.filter((c) => c.kind === "width").map((c) => Number(c.value));
      const i = Math.max(0, widths.indexOf(s.width));
      return `width ${widths[Math.min(widths.length - 1, Math.max(0, i + (k === "]" ? 1 : -1)))]}`;
    }
    return null;
  }
  // Text keys (M8), while the text card has focus: named editing keys and
  // the space go by name and repeat while held; a character goes as typed
  // (Shift already chose it); a held Alt or command key, or any modifier on
  // a named key, makes it an `mkey` line. Ink shortcuts stand aside. IME
  // composition is not handled (a documented M8 gap).
  const TEXT_NAMED = new Set(["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End", "Backspace", "Delete", "Enter", "Escape"]);
  function textKey(area, e) {
    const t = e.timeStamp;
    const m = modsOf(e);
    if (TEXT_NAMED.has(e.key) || e.key === " ") {
      if (e.repeat && (e.key === "Enter" || e.key === "Escape")) return true;
      const field = e.key === " " ? "Space" : e.key;
      area.push(m && e.key !== " " ? `mkey ${field} ${m} ${t}` : `key ${field} ${t}`);
      return true;
    }
    if ([...e.key].length !== 1) return false; // Shift, Tab, F1, ...
    if (m.replace("s", "")) {
      if (!e.repeat) area.push(`mkey ${e.key.toLowerCase()} ${m} ${t}`);
      return true;
    }
    if (!e.repeat) area.push(`key ${e.key} ${t}`);
    return true;
  }
  function onKey(area, e) {
    if (e.isComposing) return;
    // Tab and Shift+Tab leave the drawing area, as in any page.
    if (e.key === "Tab") return;
    // M9: Ctrl+P (Cmd+P on Apple) opens and closes the in-app print
    // preview instead of the browser's print dialog; while the preview is
    // open it takes every key (+ - 0 zoom, A paper, Escape closes).
    if ((APPLE ? e.metaKey : e.ctrlKey) && !e.altKey && e.key.toLowerCase() === "p") {
      e.preventDefault();
      if (!e.repeat) area.push(`mkey p c ${e.timeStamp}`);
      return;
    }
    const s = area.inkState;
    if (s && s.preview_open) {
      if (textKey(area, e)) e.preventDefault();
      return;
    }
    if (s && s.text_focused) {
      if (textKey(area, e)) e.preventDefault();
      return;
    }
    // Held arrows repeat (each repeat is one more eased scroll step).
    if (e.key.startsWith("Arrow") && !(e.ctrlKey || e.metaKey || e.altKey)) {
      e.preventDefault();
      area.push(`key ${e.key} ${e.timeStamp}`);
      return;
    }
    if (e.repeat) return;
    const c = shortcut(area, e);
    if (c) {
      e.preventDefault();
      area.push(`control ${c} ${e.timeStamp}`);
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    // Navigation (M3): + / - zoom about the centre, 0 goes home, I toggles
    // eased / immediate; Z is the M0 shortcut.
    if (e.key.length !== 1 || /\s/.test(e.key)) return;
    area.push(`key ${e.key} ${e.timeStamp}`);
  }

  function attachInput(area) {
    const { canvas, el: wrap } = area;
    // Keys reach the engine only through the drawing area (the focused
    // component); a toolbar control that has focus keeps its own keys.
    wrap.addEventListener("keydown", (e) => onKey(area, e));
    wrap.addEventListener("focusin", () => {
      const was = active;
      active = area;
      if (!wrap.dataset.focused) {
        wrap.dataset.focused = "1";
      }
      if (was !== area) reflect();
    });
    wrap.addEventListener("focusout", (e) => {
      if (e.relatedTarget && wrap.contains(e.relatedTarget)) return;
      delete wrap.dataset.focused;
      // Leaving the area cancels every captured contact: no stroke is left
      // open (the engine also stops treating keys as its own).
      area.push(`blur ${performance.now()}`);
    });
    canvas.addEventListener("pointerdown", (e) => {
      wrap.focus({ preventScroll: true });
      if (e.pointerType === "mouse" && e.button !== 0) return;
      canvas.setPointerCapture(e.pointerId);
      area.push(sampleLine(area, e, "down", e));
    });
    canvas.addEventListener("pointermove", (e) => {
      if (!canvas.hasPointerCapture(e.pointerId)) return; // hover
      const all = e.getCoalescedEvents ? e.getCoalescedEvents() : [];
      const samples = all.length ? all : [e];
      area.coalescedExtra += samples.length - 1;
      for (const c of samples) area.push(sampleLine(area, e, "move", c));
      const predicted = e.getPredictedEvents ? e.getPredictedEvents() : [];
      if (predicted.length) {
        area.predictedLines += 1;
        area.push(`predict ${e.pointerId} ${num(e.timeStamp)} ` + predicted.map((p) => area.local(p).map(num).join(",")).join(" "));
      }
    });
    const lift = (e, phase) => {
      if (e.pointerType === "mouse" && e.button !== 0 && phase === "up") return;
      area.push(sampleLine(area, e, phase, e));
    };
    canvas.addEventListener("pointerup", (e) => lift(e, "up"));
    canvas.addEventListener("pointercancel", (e) => lift(e, "cancel"));
    // Wheel (M3): ctrl-wheel, which is also how browsers report a trackpad
    // pinch (fractional deltas), zooms about the pointer by the exact factor
    // exp(-deltaY / 100); every sample keeps its own anchor and timestamp. A
    // line or page wheel (a mouse notch) scrolls by an eased step; a pixel
    // wheel (trackpad two-finger scroll, smooth-scrolling mice) pans at once.
    canvas.addEventListener("wheel", (e) => {
      e.preventDefault();
      const [x, y] = area.local(e);
      const t = num(e.timeStamp);
      if (e.ctrlKey) {
        const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 400 : 1;
        area.push(`zoom ${x} ${y} ${Math.exp(-e.deltaY * unit * 0.01)} ${t}`);
      } else if (e.deltaMode === 1 || e.deltaMode === 2) {
        const unit = e.deltaMode === 1 ? 40 / 3 : 400;
        // Shift turns a vertical notch horizontal, as browsers do for pages.
        const [dx, dy] = e.shiftKey && e.deltaX === 0 ? [e.deltaY, 0] : [e.deltaX, e.deltaY];
        area.push(`scroll ${dx * unit} ${dy * unit} ${t}`);
      } else {
        area.push(`pan ${-e.deltaX} ${-e.deltaY} ${t}`);
      }
    }, { passive: false });
  }

  // The window or tab losing focus cancels every captured contact.
  window.addEventListener("blur", () => { for (const a of areas.values()) a.push(`blur ${performance.now()}`); });
  document.addEventListener("visibilitychange", () => { if (document.hidden) for (const a of areas.values()) a.push(`blur ${performance.now()}`); });

  // Page-level shortcuts: only the modified shortcuts the page declares
  // (undo, redo) and only when focus is outside every drawing area (inside
  // one, the area has already handled or declined the key). A control that
  // handles the key itself (a text field) is left alone.
  document.addEventListener("keydown", (e) => {
    if (e.defaultPrevented || e.isComposing || e.repeat) return;
    if (e.target.closest && e.target.closest(".area")) return;
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    if (e.target.matches && e.target.matches("input[type=text], input[type=search], textarea, [contenteditable]")) return;
    const k = e.key.toLowerCase();
    const id = k === "z" ? (e.shiftKey ? "redo" : "undo") : k === "y" ? "redo" : null;
    const ref = id && ui && ui.cmd[id];
    if (!ref || ref.button.disabled) return;
    e.preventDefault();
    command(ref.item);
  });

  const primary = new Area(0, document.getElementById("primary"));
  areas.set(0, primary);
  active = null;
  attachInput(primary);
  observe(primary);
  stats.webglContexts += 0;

  // The Emscripten module (stavro-graphics-web.js) reads this.
  window.Module = {
    print: (s) => console.log(s),
    printErr: (s) => console.warn(s),
    onAbort: (what) => window.stavro.fail("wasm aborted: " + what),
  };
})();
