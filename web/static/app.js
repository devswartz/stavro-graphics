// Stavro Graphics web page glue (M0 chart ... M11 native integration).
// The Rust host (web/src/web.rs) owns every drawing area's engine, layout
// and drawing; this file only
//   * queues input as text lines per drawing area (CSS pixels,
//     performance.now() milliseconds; formats are parsed by web/src/host.rs),
//   * creates the WebGL 2 context an area draws into, or copies CPU frames,
//   * builds the HTML controls from the engine's command catalog and reflects
//     the engine's control state back into them,
//   * gives the engine's text target a hidden textarea, so the browser's
//     input methods and on-screen keyboard reach it,
//   * mirrors the engine's accessibility tree as DOM over the canvas,
//   * creates and disposes drawing areas (each: its own canvas and context).
// Several areas can live on the page. Rust-called functions act on the area
// the Rust loop selected with stavro.use(id); the test hooks (requestCapture,
// metrics, ...) take an optional area id and default to the first area.
"use strict";
(function () {
  const params = new URLSearchParams(location.search);
  // An embedding page's choice (packaging/npm/index.js); the address wins.
  if (window.stavroRenderer && !params.has("renderer")) params.set("renderer", window.stavroRenderer);
  const APPLE = /Mac|iPhone|iPad|iPod/.test(navigator.platform || navigator.userAgent);
  const status = document.getElementById("status");
  const toolbar = document.getElementById("toolbar");
  const areas = new Map(); // id -> Area
  const globalQueue = []; // "@new id" / "@close id", ahead of every area's input
  const summaryWaiters = [];
  const exportWaiters = [];
  const files = {};
  // The WebGL extensions Skia's WebGL backend uses here. Enabling one waits
  // for the GPU process, so the others Emscripten would enable (compressed
  // textures, clip control, ...) only make a new area slower.
  const SKIA_EXTENSIONS = ["EXT_color_buffer_float", "EXT_color_buffer_half_float", "EXT_texture_filter_anisotropic"];
  const enableExtensions = (gl) => { for (const e of SKIA_EXTENSIONS) gl.getExtension(e); };
  const stats = { created: 1, disposed: 0, webglContexts: 0, lostOnDispose: 0, glLosses: 0, glRecoveries: 0, warnings: [] };
  let resume = null; // set while the Rust loop is paused
  let cur = -1; // the area the Rust loop is working on (-1: the first)
  let nextId = 1;
  let active = null; // the area that last had focus (the toolbar acts on it)
  let failed = false;
  let tickAt = 0;
  let catalog = [];
  let alternates = [];
  let ui = null; // the built toolbar: { refs by command id }

  // Count the browser's own "too many WebGL contexts" warning.
  const warn = console.warn.bind(console);
  console.warn = (...a) => {
    const s = a.map(String).join(" ");
    if (/Too many active WebGL contexts/i.test(s)) stats.warnings.push(s);
    warn(...a);
  };

  const HOOKS = new Set(["capture", "damage-off", "damage-on", "partial-on", "partial-off", "sdk-check", "sdk-check-lost", "ink-summary", "motion-summary", "viewport-summary", "viewport-check", "curl-check", "curl-summary", "text-check", "text-geometry", "text-summary", "print-check", "perf-check", "perf-resume", "gl-lost", "gl-restored", "integration-check", "regression-check", "access-summary"]);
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
      this.work = null;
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
      this.warmUpMs = [];
      this.fence = null; // the GPU work a warm-up slice waits for
      this.wasmHeapBytes = 0;
      this.perfLoss = null;
      this.glLost = false; // between webglcontextlost and -restored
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
      this.syncText();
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
      this.fence = null; // it covers less than what is drawn now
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
  // The toolbar is generated from the engine's command catalog (the core's
  // CATALOG: id, label, group, kind, shortcut). Every command is sent as
  // `command <id> <ms>`; the engine answers with each command's enabled and
  // checked state, which `reflect` copies into the controls.
  const el = (tag, attrs, ...kids) => {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) {
      if (k === "text") e.textContent = v;
      else if (v !== null && v !== undefined && v !== false) e.setAttribute(k, v === true ? "" : String(v));
    }
    for (const k of kids) e.append(k);
    return e;
  };
  const targetArea = () => (active && areas.has(active.id) ? active : first());
  function command(id) {
    const a = targetArea();
    if (a) a.push(`command ${id} ${performance.now()}`);
  }
  const shortcutText = (s) => {
    if (!s) return "";
    const k = s.key.length === 1 ? s.key.toUpperCase() : s.key;
    return (s.command ? (APPLE ? "Cmd+" : "Ctrl+") : "") + (s.alt ? "Alt+" : "") + (s.shift ? "Shift+" : "") + k;
  };
  function buildToolbar(cat) {
    catalog = cat.commands;
    alternates = cat.alternates || [];
    toolbar.replaceChildren();
    ui = { cmd: {}, zoom: null, close: null };
    const by = (id) => catalog.find((c) => c.id === id);
    const title = (c) => (c.shortcut ? `${c.label} (${shortcutText(c.shortcut)})` : c.label);
    const fieldset = (name, label, role) => {
      const fs = el("fieldset", { "data-group": name, role: role || null, "aria-label": role ? label : null }, el("legend", { text: label }));
      toolbar.append(fs);
      return fs;
    };
    const button = (c, text) => {
      const b = el("button", { type: "button", "data-command": c.id, title: title(c), text: text || c.label });
      b.addEventListener("click", () => command(c.id));
      ui.cmd[c.id] = { item: c, button: b };
      return b;
    };
    const radio = (c, name, swatch) => {
      const input = el("input", { type: "radio", name, value: c.id, "data-command": c.id, "aria-label": swatch ? c.label : null, title: title(c) });
      input.addEventListener("change", () => input.checked && command(c.id));
      ui.cmd[c.id] = { item: c, input };
      return el("label", { class: swatch ? "choice swatch" : "choice", title: title(c) }, input, el("span", swatch ? { style: `background:${c.css}` } : { text: c.label }));
    };
    const check = (c) => {
      const input = el("input", { type: "checkbox", "data-command": c.id, title: title(c) });
      input.addEventListener("change", () => command(c.id));
      ui.cmd[c.id] = { item: c, input };
      return el("label", { class: "check", title: title(c) }, input, c.label);
    };
    const select = (label, ids) => {
      const sel = el("select", { "aria-label": label, "data-select": label });
      for (const id of ids) sel.append(el("option", { value: id, text: by(id).label }));
      sel.addEventListener("change", () => command(sel.value));
      for (const id of ids) ui.cmd[id] = { item: by(id), select: sel };
      return sel;
    };

    // Navigation: Back / Forward, and the card list.
    let fs = fieldset("navigate", "Navigation");
    fs.append(button(by("navigate.previous"), "Back"), select("Card", catalog.filter((c) => c.id.startsWith("navigate.") && c.id !== "navigate.previous" && c.id !== "navigate.next").map((c) => c.id)), button(by("navigate.next"), "Forward"));
    // Zoom.
    fs = fieldset("zoom", "Zoom");
    ui.zoom = el("output", { "aria-label": "Zoom level", text: "100%" });
    fs.append(button(by("view.zoom-out"), "−"), ui.zoom, button(by("view.zoom-in"), "+"), button(by("view.zoom-actual"), "Actual size"), button(by("view.zoom-125"), "125%"), check(by("view.eased")), button(by("view.print-preview"), "Print preview"));
    ui.cmd["view.zoom-out"].button.setAttribute("aria-label", "Zoom out");
    ui.cmd["view.zoom-in"].button.setAttribute("aria-label", "Zoom in");
    // Pen settings.
    fs = fieldset("tool", "Tool", "radiogroup");
    for (const id of ["pen.select", "pen.pen", "pen.highlighter", "pen.eraser"]) fs.append(radio(by(id), "tool", false));
    fs = fieldset("colour", "Pen colour", "radiogroup");
    for (const c of catalog.filter((c) => c.id.startsWith("pen.color-"))) fs.append(radio(c, "colour", true));
    fs = fieldset("pen", "Pen width");
    fs.append(el("label", { text: "Width " }, select("Pen width", catalog.filter((c) => c.id.startsWith("pen.width-")).map((c) => c.id))), check(by("pen.smoothing")));
    // Edit.
    fs = fieldset("edit", "Edit");
    fs.append(button(by("edit.undo")), button(by("edit.redo")), button(by("edit.clear")));
    // Page exports are page controls, not engine commands (M9).
    fs = fieldset("export", "Export");
    for (const [what, label, tip] of [
      ["pdf", "Page PDF", "The annotated page as PDF, in the paper the print preview shows (Ctrl/Cmd+P; A toggles Letter/A4). Print it at Actual size."],
      ["png", "Page PNG", "The annotated page as a 300 dpi PNG"],
    ]) {
      const b = el("button", { type: "button", "data-export": what, title: tip, text: label });
      b.addEventListener("click", () => {
        targetArea().push(`print-export ${what}`);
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
      fs.append(b);
    }
    // Drawing areas: create and close (the lifecycle the milestone checks).
    fs = fieldset("areas", "Drawing areas");
    const bn = el("button", { type: "button", id: "new-area", text: "New drawing area" });
    const bc = el("button", { type: "button", id: "close-area", text: "Close drawing area", disabled: true });
    bn.addEventListener("click", () => createArea());
    bc.addEventListener("click", () => closeLast());
    fs.append(bn, bc);
    ui.close = bc;
    for (const c of catalog) if (!ui.cmd[c.id]) ui.cmd[c.id] = null;
    reflect();
  }

  // Reflect the active area's control state into the controls.
  function reflect() {
    if (!ui) return;
    const a = targetArea();
    const s = (a && a.inkState) || null;
    const cmds = (s && s.commands) || {};
    for (const [id, ref] of Object.entries(ui.cmd)) {
      if (!ref) continue;
      const st = cmds[id];
      if (!st) continue;
      if (ref.button) {
        ref.button.disabled = !st.enabled;
        if (ref.item.id === "view.print-preview") ref.button.setAttribute("aria-pressed", String(st.checked));
      } else if (ref.input) {
        ref.input.checked = st.checked;
        ref.input.disabled = !st.enabled;
      } else if (ref.select && st.checked) {
        ref.select.value = id;
      }
    }
    if (s && ui.zoom) ui.zoom.textContent = `${Math.round(s.zoom_percent)}%`;
    if (ui.close) ui.close.disabled = areas.size < 2;
  }

  // ---- Accessibility mirror -----------------------------------------------
  // The engine's accessibility tree as DOM over the canvas. Updated only
  // when the tree changed (the page compares the JSON text), by node id.
  const ROLE = { heading: "heading", text: "paragraph", figure: "img", paragraph: "paragraph", button: "button", textbox: "textbox", image: "img", img: "img", group: "group", list: "list", listitem: "listitem", link: "button", document: "group" };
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
        const e = document.createElement("div");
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
  let ratio = devicePixelRatio;
  let ratioQuery = null; // kept referenced so the listener stays alive
  function ratioChanged() {
    if (devicePixelRatio === ratio) return;
    ratio = devicePixelRatio;
    for (const a of areas.values()) resized(a);
  }
  (function watchRatio() {
    ratioQuery = matchMedia(`(resolution: ${devicePixelRatio}dppx)`);
    ratioQuery.addEventListener("change", () => { ratioChanged(); watchRatio(); }, { once: true });
  })();
  // A browser may change the ratio without the media query firing (device
  // emulation, some zoom paths): a window resize checks it too.
  window.addEventListener("resize", ratioChanged);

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
        enableExtensionsByDefault: false,
      });
      if (!handle) return use("cpu", "no WebGL 2");
      const gl = GL.getContext(handle).GLctx;
      // Skia reads this list and takes what is in it for enabled.
      gl.getSupportedExtensions = () =>
        WebGL2RenderingContext.prototype.getSupportedExtensions.call(gl)?.filter((e) => SKIA_EXTENSIONS.includes(e)) ?? null;
      enableExtensions(gl);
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
        // A real loss (a driver reset, too many contexts, sleep). The
        // engine stops drawing and keeps the page, the ink and the zoom;
        // the browser gives the context back when it can.
        a.glLost = true;
        a.el.dataset.gl = "lost";
        if (a.fence) a.fence = null;
        stats.glLosses += 1;
        status.textContent = "The browser lost the WebGL context; waiting for it to come back. Nothing is lost: the drawing returns with it.";
        a.push("gl-lost");
      });
      a.canvas.addEventListener("webglcontextrestored", () => {
        if (a.closing) return;
        // A lost context forgets its extensions.
        enableExtensions(gl);
        if (a.glLost) {
          a.glLost = false;
          a.push("gl-restored");
          return;
        }
        if (!a.perfLoss) return;
        a.perfLoss = null;
        a.push("perf-resume");
      });
      return use("gl", "");
    },
    // Skia draws on the restored WebGL context.
    glRecovered() {
      const a = A();
      delete a.el.dataset.gl;
      stats.glRecoveries += 1;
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
    presented(pageWidth, gpuResourceBytes, work) {
      const a = A();
      a.work = work;
      a.gpuBytes = gpuResourceBytes;
      a.frameDone(pageWidth);
    },
    // CPU: copy the areas [x, y, w, h] the frame repainted to the canvas.
    blit(heap, address, w, h, areas, pageWidth, work) {
      const a = A();
      a.work = work;
      a.sizeCanvas(w, h);
      if (!a.ctx) a.ctx = a.canvas.getContext("2d");
      for (const [x, y, aw, ah] of areas) {
        // Whole rows out of wasm memory, of which the area is drawn.
        const rows = new Uint8ClampedArray(heap.buffer, address + y * w * 4, ah * w * 4).slice();
        a.ctx.putImageData(new ImageData(rows, w, ah), 0, y, x, 0, aw, ah);
      }
      a.blitPixels = areas.reduce((n, r) => n + r[2] * r[3], 0);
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
    // WebGL: an idle tick drew a card ahead of time to compile its shader
    // programs, and the page again over it. Not a page frame.
    warmedUp() { A().warmUpMs.push(performance.now() - tickAt); },
    // Hand the GPU what is drawn so far, without waiting for it. A flush
    // alone may leave the open render pass queued (ANGLE keeps it to add
    // more); a fence ends the pass, so the flush really starts the work.
    submitGpu() {
      const gl = A().canvas.getContext("webgl2");
      if (!gl) return;
      const fence = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
      gl.flush();
      if (fence) gl.deleteSync(fence);
    },
    // "1" once the GPU has finished all that this area drew. Asked before
    // each warm-up slice: a flush returns long before the work is done, and
    // input would wait behind the slices queued up. A lost context has
    // nothing to wait for.
    gpuIdle() {
      const a = A();
      const gl = a.canvas.getContext("webgl2");
      if (!gl || gl.isContextLost()) return "1";
      if (!a.fence) {
        a.fence = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
        gl.flush();
        return "0";
      }
      if (gl.clientWaitSync(a.fence, 0, 0) === gl.TIMEOUT_EXPIRED) return "0";
      gl.deleteSync(a.fence);
      a.fence = null;
      return "1";
    },
    // The Rust loop consumed input this tick and drew nothing for it.
    noFrame() {
      const a = A();
      a.syncText();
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
      a.syncText();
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
        warmUpMs: a.warmUpMs.slice(),
        latencyMs: a.latencyMs.slice(),
        latencyKinds: a.latencyKinds.slice(),
        inkLatencyMs: a.inkLatencyMs.slice(),
        pointerLines: a.pointerLines,
        coalescedExtra: a.coalescedExtra,
        predictedLines: a.predictedLines,
        wasmHeapBytes: a.wasmHeapBytes,
        gpuResourceBytes: a.gpuBytes,
        // Pixels the last CPU frame copied to the canvas.
        blitPixels: a.blitPixels,
        // What the last frame cost (the counters of `Work`): the frame's own,
        // and that of the images it caches.
        work: a.work,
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

  // ---- Text input -----------------------------------------------------------
  // While the engine has a text target (`ime` in its control state) a hidden
  // textarea beside the caret has the focus and holds the target's text, so
  // the browser gives what it gives any text field: input methods, dead keys,
  // the on-screen keyboard, autocorrect, dictation, paste and copy. Its
  // changes go to the engine as `preedit`, `commit` and `select` lines, and
  // the engine's answer is copied back into it. Physical keys still take the
  // keydown path below. The browser counts UTF-16 units, the engine UTF-8
  // bytes.
  const utf8 = new TextEncoder();
  const utf8Text = new TextDecoder();
  const byteOf = (text, unit) => utf8.encode(text.slice(0, unit)).length;
  const unitOf = (text, byte) => utf8Text.decode(utf8.encode(text).subarray(0, byte)).length;
  // The one replacement that turns `a` into `b`, as [start, end, inserted] in
  // UTF-16 units of `a`, never inside a surrogate pair.
  function change(a, b, caret) {
    const low = (s, i) => i > 0 && i < s.length && /[\uDC00-\uDFFF]/.test(s[i]) && /[\uD800-\uDBFF]/.test(s[i - 1]);
    // The common end is measured first and stops at the caret: a letter
    // typed beside an equal one belongs to the caret's side.
    let tail = 0;
    const most = Math.min(a.length, b.length - Math.min(caret, b.length));
    while (tail < most && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail += 1;
    let head = 0;
    while (head < Math.min(a.length, b.length) - tail && a[head] === b[head]) head += 1;
    while (low(a, head) || low(b, head)) head -= 1;
    while (tail > 0 && (low(a, a.length - tail) || low(b, b.length - tail))) tail -= 1;
    return [head, a.length - tail, b.slice(head, b.length - tail)];
  }
  const TEXT_LINE = /^(preedit|commit|finish|select|key|mkey|pointer|command|access|blur|focus) /;

  function attachText(area) {
    const { el: wrap, canvas } = area;
    const ta = el("textarea", { class: "ime", tabindex: -1, autocomplete: "off", autocapitalize: "sentences", spellcheck: "false", "aria-label": "Text", "aria-hidden": "true" });
    wrap.append(ta);
    let on = false; // the engine has a text target
    let composing = false; // the browser is composing
    let sent = false; // a preedit went to the engine
    let muted = false; // the browser is being told to drop its composition
    let start = 0; // where the composition began, UTF-16 units
    let known = ""; // the textarea's text the engine knows of
    let range = "0,0"; // and its selection
    const held = () => document.activeElement === ta;
    const now = () => performance.now();
    const selection = () => `${ta.selectionStart},${ta.selectionEnd}`;
    const note = () => { known = ta.value; range = selection(); };
    const commit = (from, to, text) => area.push(`commit ${now()} ${from === null ? "-" : `${byteOf(known, from)},${byteOf(known, to)}`} ${JSON.stringify(text)}`);
    // The engine ended the composition itself: make the browser drop it.
    // Focus stays inside the drawing area, so nothing else is told.
    const drop = () => {
      muted = true;
      wrap.focus({ preventScroll: true });
      if (on) ta.focus({ preventScroll: true });
      muted = composing = sent = false;
    };
    const grab = () => { if (!held()) ta.focus({ preventScroll: true }); };

    // Copy the engine's state in (called after every engine tick).
    area.syncText = () => {
      const t = (area.inkState && area.inkState.ime) || null;
      if (area.queue.some((l) => TEXT_LINE.test(l))) return; // it answers older input
      const was = on;
      on = t !== null;
      ta.setAttribute("aria-hidden", String(!on));
      if (!on) {
        if (composing) drop();
        else if (held()) wrap.focus({ preventScroll: true });
        if (was) { ta.value = ""; note(); }
        return;
      }
      const [x, y, w, h] = t.candidate;
      Object.assign(ta.style, { left: `${x}px`, top: `${y}px`, width: `${Math.max(2, w)}px`, height: `${Math.max(16, h)}px` });
      if (composing && sent && !t.marked) drop();
      if (composing) return; // the browser owns the text meanwhile
      if (ta.value !== t.value) ta.value = t.value;
      const [a, c] = [unitOf(t.value, t.anchor), unitOf(t.value, t.caret)];
      if (ta.selectionStart !== Math.min(a, c) || ta.selectionEnd !== Math.max(a, c)) {
        ta.setSelectionRange(Math.min(a, c), Math.max(a, c), a > c ? "backward" : "forward");
      }
      note();
      if (wrap.contains(document.activeElement)) grab();
    };

    ta.addEventListener("compositionstart", () => {
      if (muted) return;
      composing = true;
      sent = false;
      start = Math.min(ta.selectionStart, ta.selectionEnd);
    });
    let data = "";
    ta.addEventListener("compositionupdate", (e) => { data = e.data || ""; });
    const preedit = () => {
      const at = byteOf(data, Math.min(data.length, Math.max(0, ta.selectionStart - start)));
      sent = data !== "";
      area.push(`preedit ${now()} ${at},${at} ${JSON.stringify(data)}`);
    };
    ta.addEventListener("compositionend", (e) => {
      if (muted || !composing) return;
      composing = false;
      if (e.data) commit(null, null, e.data);
      else if (sent) area.push(`preedit ${now()} - ""`);
      sent = false;
      note();
    });
    ta.addEventListener("input", (e) => {
      if (muted) return;
      if (composing) return preedit();
      if (ta.value === known) return; // Safari repeats the composed text
      const [from, to, text] = change(known, ta.value, ta.selectionEnd);
      const typed = from === to && range === `${from},${from}`;
      if (text === "\n" || e.inputType === "insertLineBreak") area.push(`key Enter ${now()}`);
      else commit(typed ? null : from, to, text);
      note();
    });
    // The on-screen keyboard and screen readers move the caret this way.
    area.textSelection = () => {
      if (!on || composing || muted || !held() || selection() === range || ta.value !== known) return;
      range = selection();
      const [a, c] = ta.selectionDirection === "backward" ? [ta.selectionEnd, ta.selectionStart] : [ta.selectionStart, ta.selectionEnd];
      area.push(`select ${now()} ${byteOf(known, a)},${byteOf(known, c)}`);
    };

    // A press on the canvas keeps the text field (and the on-screen
    // keyboard); the engine keeps the composed text and starts afresh.
    canvas.addEventListener("pointerdown", () => {
      if (composing) {
        area.push(`finish ${now()}`);
        drop();
      } else if (!held()) {
        wrap.focus({ preventScroll: true });
      }
    });
    canvas.addEventListener("mousedown", (e) => { if (held()) e.preventDefault(); });
    // iOS shows its keyboard only for a focus made inside the touch itself,
    // before the engine has answered: guess from the text blocks under it.
    // A wrong guess is undone by the engine's next state.
    canvas.addEventListener("pointerup", (e) => {
      if (e.pointerType === "mouse") return;
      for (const { el: n } of area.nodes.values()) {
        if (n.dataset.role !== "textbox") continue;
        const r = n.getBoundingClientRect();
        if (e.clientX >= r.left && e.clientX < r.right && e.clientY >= r.top && e.clientY < r.bottom) return grab();
      }
    });
  }
  document.addEventListener("selectionchange", () => { for (const a of areas.values()) a.textSelection(); });

  // Keys go to the engine as the browser names them; the area routes them
  // (text card, catalog shortcut, chart key). Named keys and the space go
  // by name and repeat while held; a character goes as typed (Shift already
  // chose it) and does not repeat; Alt or the command key makes an `mkey`.
  // Only keys the area can use are claimed (preventDefault); Tab and the
  // browser's own shortcuts stay with the browser.
  const NAMED = new Set(["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End", "Backspace", "Delete", "Enter", "Escape"]);
  const CMD_KEYS = new Set(["p", "z", "y", "a", "[", "]", "arrowleft", "arrowright", "arrowup", "arrowdown", "home", "end", "backspace", "delete"]);
  function onKey(area, e) {
    // 229: the input method has the key (its name can be a plain letter).
    if (e.isComposing || e.keyCode === 229 || e.key === "Tab") return;
    const t = e.timeStamp;
    const m = modsOf(e);
    const named = NAMED.has(e.key) || e.key === " ";
    const single = [...e.key].length === 1;
    if (!named && !single) return; // Shift, F1, ...
    const field = e.key === " " ? "Space" : e.key;
    if (m.includes("c") || m.includes("a")) {
      if (!(m.includes("c") && CMD_KEYS.has(e.key.toLowerCase())) || m.includes("a")) return; // browser/OS shortcut
      e.preventDefault();
      if (!e.repeat || NAMED.has(e.key)) area.push(`mkey ${single ? e.key.toLowerCase() : field} ${m} ${t}`);
      return;
    }
    e.preventDefault();
    if (e.repeat && !named) return;
    if (e.repeat && (e.key === "Enter" || e.key === "Escape")) return;
    area.push(m && named && e.key !== " " ? `mkey ${field} ${m} ${t}` : `key ${field} ${t}`);
  }

  function attachInput(area) {
    const { canvas, el: wrap } = area;
    attachText(area);
    // Keys reach the engine only through the drawing area (the focused
    // component); a toolbar control that has focus keeps its own keys.
    wrap.addEventListener("keydown", (e) => onKey(area, e));
    wrap.addEventListener("focusin", () => {
      const was = active;
      active = area;
      if (!wrap.dataset.focused) {
        wrap.dataset.focused = "1";
        area.push(`focus 1 ${performance.now()}`);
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
    const id = k === "z" ? (e.shiftKey ? "edit.redo" : "edit.undo") : k === "y" ? "edit.redo" : null;
    const ref = id && ui && ui.cmd[id];
    if (!ref || ref.button.disabled) return;
    e.preventDefault();
    command(id);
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
