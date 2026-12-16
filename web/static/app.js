// Stavro Graphics web page glue (M0 chart, M1 ink, M2 motion tile). The Rust host (web/src/web.rs) owns the
// view, layout and drawing; this file only queues input as text lines (CSS
// pixels, performance.now() milliseconds) and either creates the WebGL 2
// context the Rust host draws into or copies CPU frames to the canvas. Line
// formats are parsed by web/src/host.rs.
"use strict";
(function () {
  const canvas = document.getElementById("chart");
  const status = document.getElementById("status");
  // Renderer: "gl" (WebGL 2, Skia Ganesh draws into the canvas) or "cpu"
  // (Skia raster in wasm, copied with putImageData). ?renderer=cpu forces
  // the fallback; a missing WebGL 2 or a Skia GL failure falls back too.
  const params = new URLSearchParams(location.search);
  let renderer = null;
  let rendererWhy = "";
  let ctx = null; // the 2D context, CPU renderer only
  let gpuBytes = null; // Skia's GPU resource bytes, WebGL renderer only
  const captureWaiters = [];
  const queue = [];
  let resume = null; // set while the Rust loop is paused
  let page = null;
  let frames = 0;
  let failed = false;
  // Measurements for the CI smoke run (web/parity/run.mjs reads
  // stavro.metrics). They only record; nothing here schedules frames.
  const pendingInputs = []; // performance.now() of input not yet presented
  const latencyMs = []; // input event -> its frame copied to the canvas
  const latencyKinds = []; // the first word of the input each sample timed
  let pendingKind = null;
  let pendingInk = null; // performance.now() of the first pointer sample not yet presented
  const inkLatencyMs = []; // pointer sample -> its frame copied to the canvas
  let pointerLines = 0;
  let coalescedExtra = 0; // samples that arrived only through getCoalescedEvents()
  let predictedLines = 0;
  const frameMs = []; // input drained -> frame copied (handle + raster + copy)
  let tickAt = 0;
  let wasmHeapBytes = 0;
  let perfLoss = null; // the WEBGL_lose_context extension during an M10 loss

  function cssSize() {
    const r = canvas.getBoundingClientRect();
    return [Math.max(1, r.width), Math.max(1, r.height)];
  }
  const HOOKS = new Set(["capture", "ink-summary", "motion-summary", "viewport-summary", "viewport-check", "curl-check", "curl-summary", "text-check", "text-geometry", "text-summary", "print-check", "perf-check", "perf-resume"]);
  function push(line) {
    if (line.startsWith("resize ") && queue.length && queue[queue.length - 1].startsWith("resize ")) {
      queue[queue.length - 1] = line; // consecutive resizes collapse to the last
    } else {
      queue.push(line);
    }
    // Latency is timed from user input only. Test hooks (summaries, the
    // acceptance suite, captures) produce no frame of their own; timing
    // from them would charge the next real input with the test's own wait.
    if (!line.startsWith("resize ") && !HOOKS.has(line)) {
      if (!pendingInputs.length) pendingKind = line.split(" ", 1)[0];
      pendingInputs.push(performance.now());
    }
    if (line.startsWith("pointer ")) {
      pointerLines += 1;
      if (pendingInk === null) pendingInk = performance.now();
    }
    delete document.body.dataset.idle;
    if (resume) {
      const r = resume;
      resume = null;
      r();
    }
  }
  function local(e) {
    const r = canvas.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  }
  function report() {
    if (!failed && page) {
      const name = renderer === "gl" ? "WebGL 2 (Skia Ganesh, wasm)" : `CPU Skia raster (wasm)${rendererWhy ? ` (${rendererWhy})` : ""}`;
      status.textContent = `Renderer: ${name} · page ${page[0]} pt · devicePixelRatio ${devicePixelRatio} · ${frames} frames`;
    }
  }

  // A frame is on the canvas: the WebGL drawing buffer is complete (the
  // browser composites it when the frame callback returns), or the CPU
  // pixels were copied. Frame time and latency end here.
  function frameDone(pageWidth) {
    if (page) page[0] = pageWidth;
    const done = performance.now();
    frameMs.push(done - tickAt);
    if (pendingInputs.length) {
      latencyMs.push(done - pendingInputs[0]);
      latencyKinds.push(pendingKind);
    }
    pendingInputs.length = 0;
    if (pendingInk !== null) inkLatencyMs.push(done - pendingInk);
    pendingInk = null;
    frames += 1;
    wasmHeapBytes = HEAPU8.buffer.byteLength; // eslint-disable-line no-undef
    document.body.dataset.frames = String(frames);
    report();
  }

  let inkState = null;
  const summaryWaiters = [];
  const toolbar = document.getElementById("toolbar");
  for (const b of toolbar.querySelectorAll("button[data-line]")) {
    b.addEventListener("click", () => {
      const l = b.dataset.line;
      push(`control ${l === "smooth" ? `smooth ${inkState && inkState.smoothing ? "off" : "on"}` : l} ${performance.now()}`);
      canvas.focus();
    });
  }

  // M9: page exports. The wasm build renders the annotated page to PDF or
  // PNG (the same bytes the native targets write) and hands them here.
  const exportWaiters = [];
  const files = {};
  for (const b of document.querySelectorAll("button[data-export]")) {
    b.addEventListener("click", () => {
      push(`print-export ${b.dataset.export}`);
      exportWaiters.push((name, bytes) => {
        const type = name.endsWith(".pdf") ? "application/pdf" : "image/png";
        const url = URL.createObjectURL(new Blob([bytes], { type }));
        const a = document.createElement("a");
        a.href = url;
        a.download = name;
        document.body.append(a);
        a.click();
        a.remove();
        setTimeout(() => URL.revokeObjectURL(url), 60000);
      });
      canvas.focus();
    });
  }

  window.stavro = {
    size() {
      const [w, h] = cssSize();
      return `${w} ${h} ${devicePixelRatio}`;
    },
    take() {
      tickAt = performance.now();
      const s = queue.join("\n");
      queue.length = 0;
      return s;
    },
    paused(resumeLoop) {
      if (queue.length) {
        resumeLoop();
      } else {
        resume = resumeLoop;
        document.body.dataset.idle = "1";
      }
    },
    ready(w, h) {
      page = [w, h];
      document.body.dataset.ready = "1";
      report();
    },
    // Called once by the Rust host before the first frame.
    startRenderer() {
      const want = params.get("renderer");
      const glError = params.get("glerror");
      const use = (r, why) => {
        renderer = r;
        rendererWhy = why;
        document.body.dataset.renderer = r;
        if (why) document.body.dataset.rendererWhy = why;
        return r;
      };
      if (glError) return use("cpu", `WebGL failed: ${glError}`);
      if (want === "cpu") return use("cpu", "?renderer=cpu");
      if (typeof GL === "undefined" || typeof WebGL2RenderingContext === "undefined") return use("cpu", "no WebGL 2");
      // Emscripten's GL library creates the context, so Skia's GL calls
      // reach it; nothing is preserved between frames (no readback).
      const handle = GL.createContext(canvas, {
        majorVersion: 2, minorVersion: 0, alpha: true, depth: false, stencil: true,
        antialias: false, premultipliedAlpha: true, preserveDrawingBuffer: false,
      });
      if (!handle) return use("cpu", "no WebGL 2");
      GL.makeContextCurrent(handle);
      canvas.addEventListener("webglcontextlost", (e) => {
        e.preventDefault();
        if (perfLoss) {
          // M10's simulated loss: ask for the context back; the suite
          // resumes on webglcontextrestored.
          setTimeout(() => perfLoss.restoreContext(), 0);
          return;
        }
        window.stavro.fail("the WebGL context was lost; reload the page (or open it with ?renderer=cpu)");
      });
      canvas.addEventListener("webglcontextrestored", () => {
        if (!perfLoss) return;
        perfLoss = null;
        push("perf-resume");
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
    sizeCanvas(w, h) {
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
      }
    },
    // WebGL: the frame is in the drawing buffer; the browser presents it
    // when the frame callback returns.
    presented(pageWidth, gpuResourceBytes) {
      gpuBytes = gpuResourceBytes;
      frameDone(pageWidth);
    },
    // CPU: copy the finished frame to the canvas.
    blit(heap, address, w, h, pageWidth) {
      window.stavro.sizeCanvas(w, h);
      if (!ctx) ctx = canvas.getContext("2d");
      const bytes = new Uint8ClampedArray(heap.buffer, address, w * h * 4).slice();
      ctx.putImageData(new ImageData(bytes, w, h), 0, 0);
      frameDone(pageWidth);
    },
    // M10: a suite frame on the CPU renderer (not a page frame, so not in
    // the smoke metrics).
    perfBlit(heap, address, w, h) {
      window.stavro.sizeCanvas(w, h);
      if (!ctx) ctx = canvas.getContext("2d");
      const bytes = new Uint8ClampedArray(heap.buffer, address, w * h * 4).slice();
      ctx.putImageData(new ImageData(bytes, w, h), 0, 0);
    },
    // M10: lose the WebGL context on purpose (WEBGL_lose_context).
    loseContext() {
      const gl = canvas.getContext("webgl2");
      const ext = gl && gl.getExtension("WEBGL_lose_context");
      if (!ext) return "no WEBGL_lose_context";
      perfLoss = ext;
      ext.loseContext();
      return "ok";
    },
    // M10: what the page can see of the machine (the test runner adds the
    // CPU model, which a browser does not expose).
    machine() {
      const m = { user_agent: navigator.userAgent, logical_cores: navigator.hardwareConcurrency || null, device_memory_gb: navigator.deviceMemory || null };
      if (renderer === "gl") {
        const gl = canvas.getContext("webgl2");
        const info = gl && gl.getExtension("WEBGL_debug_renderer_info");
        m.gl_renderer = gl ? gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER) : null;
      }
      return JSON.stringify(m);
    },
    // Test hook (M10): the shared performance suite on this renderer.
    requestPerfCheck() {
      return new Promise((resolve) => { summaryWaiters.push(resolve); push("perf-check"); });
    },
    // The Rust loop consumed input this tick and drew nothing for it.
    noFrame() {
      pendingInputs.length = 0;
      pendingInk = null;
    },
    // Test hook (parity and smoke runs only): redraw and read the frame back
    // as RGBA. On WebGL this is the one place pixels leave the GPU.
    requestCapture() {
      return new Promise((resolve) => { captureWaiters.push(resolve); push("capture"); });
    },
    captured(heap, address, w, h) {
      const data = new Uint8Array(heap.buffer, address, w * h * 4).slice();
      const r = captureWaiters.shift();
      if (r) r({ width: w, height: h, data });
    },
    metrics() {
      const m = performance.memory; // Chromium only
      return {
        renderer,
        frames,
        frameMs: frameMs.slice(),
        latencyMs: latencyMs.slice(),
        latencyKinds: latencyKinds.slice(),
        inkLatencyMs: inkLatencyMs.slice(),
        pointerLines,
        coalescedExtra,
        predictedLines,
        wasmHeapBytes,
        gpuResourceBytes: gpuBytes,
        jsHeapUsedBytes: m ? m.usedJSHeapSize : null,
      };
    },
    // The Rust host reports the ink controls' state after each change.
    ink(state) {
      inkState = state;
      for (const b of toolbar.querySelectorAll("button[data-line]")) {
        const [kind, value] = b.dataset.line.split(" ");
        let on = false;
        if (kind === "select" || kind === "pen" || kind === "highlighter" || kind === "eraser") on = state.tool === kind;
        else if (kind === "color") on = value === state.color.slice(0, 3).join(",");
        else if (kind === "width") on = Number(value) === state.width;
        else if (kind === "smooth") on = state.smoothing;
        if (b.hasAttribute("aria-pressed")) b.setAttribute("aria-pressed", String(on));
        if (kind === "undo") b.disabled = !state.can_undo;
        if (kind === "redo") b.disabled = !state.can_redo;
      }
      document.body.dataset.tool = state.tool;
    },
    inkState() { return inkState; },
    // Test hook: queue a request for the committed ink (replay summary).
    requestSummary() {
      return new Promise((resolve) => { summaryWaiters.push(resolve); push("ink-summary"); });
    },
    // Test hook (M2): the motion tile, its home and the view transform.
    requestMotion() {
      return new Promise((resolve) => { summaryWaiters.push(resolve); push("motion-summary"); });
    },
    // Test hooks (M3): the viewport state, and the shared acceptance suite.
    requestViewport() {
      return new Promise((resolve) => { summaryWaiters.push(resolve); push("viewport-summary"); });
    },
    requestPathsCheck() {
      return new Promise((resolve) => { summaryWaiters.push(resolve); push("paths-check"); });
    },
    // Test hooks (M5): the shared image/offscreen suite, and the board's
    // drawing and offscreen counters.
    requestImagesCheck() {
      return new Promise((resolve) => { summaryWaiters.push(resolve); push("images-check"); });
    },
    requestImages() {
      return new Promise((resolve) => { summaryWaiters.push(resolve); push("images-summary"); });
    },
    // Test hooks (M6): the shared nested-view suite, and the desk's
    // counters, focus, captures and child positions.
    requestNestedCheck() {
      return new Promise((resolve) => { summaryWaiters.push(resolve); push("nested-check"); });
    },
    requestNested() {
      return new Promise((resolve) => { summaryWaiters.push(resolve); push("nested-summary"); });
    },
    // Test hooks (M7): the shared page curl suite, and the book's page,
    // turn, counters and grab points.
    requestCurlCheck() {
      return new Promise((resolve) => { summaryWaiters.push(resolve); push("curl-check"); });
    },
    requestCurl() {
      return new Promise((resolve) => { summaryWaiters.push(resolve); push("curl-summary"); });
    },
    // Test hooks (M8): the shared rich text suite, the full paragraph
    // geometry, and the text card's caret, selection and probe points.
    requestTextCheck() {
      return new Promise((resolve) => { summaryWaiters.push(resolve); push("text-check"); });
    },
    requestTextGeometry() {
      return new Promise((resolve) => { summaryWaiters.push(resolve); push("text-geometry"); });
    },
    requestText() {
      return new Promise((resolve) => { summaryWaiters.push(resolve); push("text-summary"); });
    },
    // Test hooks (M9): the shared print suite. Every exported file (PDFs,
    // PNGs, ops texts, the preview capture) arrives through printFile
    // before the report; takeFiles() hands them to the test runner.
    requestPrintCheck() {
      return new Promise((resolve) => { summaryWaiters.push(resolve); push("print-check"); });
    },
    requestExport(what) {
      return new Promise((resolve) => {
        exportWaiters.push((name, bytes) => resolve({ name, bytes }));
        push(`print-export ${what}`);
      });
    },
    printFile(name, heap, address, length) {
      files[name] = new Uint8Array(heap.buffer, address, length).slice();
    },
    exported(name) {
      const w = exportWaiters.shift();
      if (w) w(name, files[name]);
      delete files[name];
    },
    takeFiles() {
      const out = Object.assign({}, files);
      for (const k of Object.keys(files)) delete files[k];
      return out;
    },
    requestViewportCheck() {
      return new Promise((resolve) => { summaryWaiters.push(resolve); push("viewport-check"); });
    },
    summary(v) {
      const w = summaryWaiters.shift();
      if (w) w(v);
    },
    // Queue raw replay lines (tests and recorded sessions).
    replay(text) {
      for (const l of text.split("\n").map((x) => x.trim())) if (l && !l.startsWith("#")) push(l);
    },
    fail(message) {
      failed = true;
      status.textContent = "Error: " + message;
      status.className = "error";
      document.body.dataset.error = message;
      console.error("stavro:", message);
    },
  };

  // Size and density. A devicePixelRatio change (browser zoom, moving to
  // another display) only changes the raster size, never the layout.
  function resized() {
    const [w, h] = cssSize();
    push(`resize ${w} ${h} ${devicePixelRatio}`);
  }
  new ResizeObserver(resized).observe(canvas);
  (function watchRatio() {
    matchMedia(`(resolution: ${devicePixelRatio}dppx)`).addEventListener(
      "change", () => { resized(); watchRatio(); }, { once: true });
  })();

  // Pointer: every sample goes to the Rust host as a `pointer` line with its
  // id, device, timestamp, pressure (pens only: a mouse reports a fixed 0.5
  // and most touch screens a fixed value), tilt and eraser button. Moves
  // expand getCoalescedEvents() so every sample between two frames arrives
  // in order; getPredictedEvents() feeds the display-only predicted tail.
  // The host's router decides: the view claims a contact (ink) and we keep
  // pointer capture on it, or it falls back to tap-to-select, drag-to-pan
  // with a fling on release, and two-finger pinch about the midpoint (M3:
  // the same shared router as every native host, so nothing pinches here).
  // Modifiers (M8): `c` is the platform's command key, Cmd on Apple
  // platforms and Ctrl elsewhere.
  const APPLE = /Mac|iPhone|iPad|iPod/.test(navigator.platform || navigator.userAgent);
  function modsOf(e) {
    return (e.shiftKey ? "s" : "") + (e.altKey ? "a" : "") + ((APPLE ? e.metaKey : e.ctrlKey) ? "c" : "");
  }
  const kindOf = (e) => (e.pointerType === "pen" ? "pen" : e.pointerType === "touch" ? "touch" : "mouse");
  const num = (v) => Math.round(v * 1000) / 1000;
  function sampleLine(e, phase, ev) {
    const [x, y] = local(ev);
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
  canvas.addEventListener("pointerdown", (e) => {
    canvas.focus();
    if (e.pointerType === "mouse" && e.button !== 0) return;
    canvas.setPointerCapture(e.pointerId);
    push(sampleLine(e, "down", e));
  });
  canvas.addEventListener("pointermove", (e) => {
    if (!canvas.hasPointerCapture(e.pointerId)) return; // hover
    const all = e.getCoalescedEvents ? e.getCoalescedEvents() : [];
    const samples = all.length ? all : [e];
    coalescedExtra += samples.length - 1;
    for (const c of samples) push(sampleLine(e, "move", c));
    const predicted = e.getPredictedEvents ? e.getPredictedEvents() : [];
    if (predicted.length) {
      predictedLines += 1;
      push(`predict ${e.pointerId} ${num(e.timeStamp)} ` + predicted.map((p) => local(p).map(num).join(",")).join(" "));
    }
  });
  function lift(e, phase) {
    if (e.pointerType === "mouse" && e.button !== 0 && phase === "up") return;
    push(sampleLine(e, phase, e));
  }
  canvas.addEventListener("pointerup", (e) => lift(e, "up"));
  canvas.addEventListener("pointercancel", (e) => lift(e, "cancel"));
  // Focus loss cancels every captured contact: no stroke is left open.
  window.addEventListener("blur", () => push(`blur ${performance.now()}`));
  document.addEventListener("visibilitychange", () => { if (document.hidden) push(`blur ${performance.now()}`); });

  // Wheel (M3): ctrl-wheel, which is also how browsers report a trackpad
  // pinch (fractional deltas), zooms about the pointer by the exact factor
  // exp(-deltaY / 100); every sample keeps its own anchor and timestamp. A
  // line or page wheel (a mouse notch) scrolls by an eased step; a pixel
  // wheel (trackpad two-finger scroll, smooth-scrolling mice) pans at once,
  // so the content follows the fingers. Browsers expose no momentum phase,
  // so the trackpad's own momentum events keep arriving as pixel pans.
  canvas.addEventListener("wheel", (e) => {
    e.preventDefault();
    const [x, y] = local(e);
    const t = num(e.timeStamp);
    if (e.ctrlKey) {
      const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 400 : 1;
      push(`zoom ${x} ${y} ${Math.exp(-e.deltaY * unit * 0.01)} ${t}`);
    } else if (e.deltaMode === 1 || e.deltaMode === 2) {
      const unit = e.deltaMode === 1 ? 40 / 3 : 400;
      // Shift turns a vertical notch horizontal, as browsers do for pages.
      const [dx, dy] = e.shiftKey && e.deltaX === 0 ? [e.deltaY, 0] : [e.deltaX, e.deltaY];
      push(`scroll ${dx * unit} ${dy * unit} ${t}`);
    } else {
      push(`pan ${-e.deltaX} ${-e.deltaY} ${t}`);
    }
  }, { passive: false });

  // Keys: one unmodified printable key press, no auto-repeat or composition.
  // Ink shortcuts: V P H E tools, 1-4 colours, [ ] width, S smoothing,
  // Ctrl/Cmd+Z undo, Ctrl/Cmd+Shift+Z or Ctrl+Y redo.
  const TOOLS = { v: "select", p: "pen", h: "highlighter", e: "eraser" };
  function shortcut(e) {
    const k = e.key.toLowerCase();
    if (e.ctrlKey || e.metaKey) {
      if (k === "z") return e.shiftKey ? "redo" : "undo";
      if (k === "y") return "redo";
      return null;
    }
    if (e.altKey || e.shiftKey) return null;
    if (TOOLS[k]) return TOOLS[k];
    if (k === "s" && inkState) return `smooth ${inkState.smoothing ? "off" : "on"}`;
    const b = toolbar.querySelector(`button[data-key="${k}"]`);
    if (b) return b.dataset.line;
    if ((k === "[" || k === "]") && inkState) {
      const widths = [...toolbar.querySelectorAll("button[data-line^='width ']")].map((x) => Number(x.dataset.line.split(" ")[1]));
      const i = Math.max(0, widths.indexOf(inkState.width));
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
  function textKey(e) {
    const t = e.timeStamp;
    const m = modsOf(e);
    if (TEXT_NAMED.has(e.key) || e.key === " ") {
      if (e.repeat && (e.key === "Enter" || e.key === "Escape")) return true;
      const field = e.key === " " ? "Space" : e.key;
      push(m && e.key !== " " ? `mkey ${field} ${m} ${t}` : `key ${field} ${t}`);
      return true;
    }
    if ([...e.key].length !== 1) return false; // Shift, Tab, F1, ...
    if (m.replace("s", "")) {
      if (!e.repeat) push(`mkey ${e.key.toLowerCase()} ${m} ${t}`);
      return true;
    }
    if (!e.repeat) push(`key ${e.key} ${t}`);
    return true;
  }
  canvas.addEventListener("keydown", (e) => {
    if (e.isComposing) return;
    // M9: Ctrl+P (Cmd+P on Apple) opens and closes the in-app print
    // preview instead of the browser's print dialog; while the preview is
    // open it takes every key (+ - 0 zoom, A paper, Escape closes).
    if ((APPLE ? e.metaKey : e.ctrlKey) && !e.altKey && e.key.toLowerCase() === "p") {
      e.preventDefault();
      if (!e.repeat) push(`mkey p c ${e.timeStamp}`);
      return;
    }
    if (inkState && inkState.preview_open) {
      if (textKey(e)) e.preventDefault();
      return;
    }
    if (inkState && inkState.text_focused) {
      if (textKey(e)) e.preventDefault();
      return;
    }
    // Held arrows repeat (each repeat is one more eased scroll step).
    if (e.key.startsWith("Arrow") && !(e.ctrlKey || e.metaKey || e.altKey)) {
      e.preventDefault();
      push(`key ${e.key} ${e.timeStamp}`);
      return;
    }
    if (e.repeat) return;
    const c = shortcut(e);
    if (c) {
      e.preventDefault();
      push(`control ${c} ${e.timeStamp}`);
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    // Navigation (M3): + / - zoom about the centre, 0 goes home, I toggles
    // eased / immediate; Z is the M0 shortcut.
    if (e.key.length !== 1 || /\s/.test(e.key)) return;
    push(`key ${e.key} ${e.timeStamp}`);
  });

  // The Emscripten module (stavro-graphics-web.js) reads this.
  window.Module = {
    print: (s) => console.log(s),
    printErr: (s) => console.warn(s),
    onAbort: (what) => window.stavro.fail("wasm aborted: " + what),
  };
})();
