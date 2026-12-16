// Stavro Graphics M0 web page glue. The Rust host (web/src/web.rs) owns the
// view, layout and drawing; this file only queues input as text lines (CSS
// pixels, performance.now() milliseconds) and copies finished frames to the
// canvas. Line formats are parsed by web/src/host.rs.
"use strict";
(function () {
  const canvas = document.getElementById("chart");
  const status = document.getElementById("status");
  const ctx = canvas.getContext("2d");
  const queue = [];
  let resume = null; // set while the Rust loop is paused
  let page = null;
  let frames = 0;
  let failed = false;
  // Measurements for the CI smoke run (web/parity/run.mjs reads
  // stavro.metrics). They only record; nothing here schedules frames.
  const pendingInputs = []; // performance.now() of input not yet presented
  const latencyMs = []; // input event -> its frame copied to the canvas
  const frameMs = []; // input drained -> frame copied (handle + raster + copy)
  let tickAt = 0;
  let wasmHeapBytes = 0;

  function cssSize() {
    const r = canvas.getBoundingClientRect();
    return [Math.max(1, r.width), Math.max(1, r.height)];
  }
  function push(line) {
    if (line.startsWith("resize ") && queue.length && queue[queue.length - 1].startsWith("resize ")) {
      queue[queue.length - 1] = line; // consecutive resizes collapse to the last
    } else {
      queue.push(line);
    }
    if (!line.startsWith("resize ")) pendingInputs.push(performance.now());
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
      status.textContent = `Renderer: CPU Skia raster (wasm) · page ${page[0]} pt · devicePixelRatio ${devicePixelRatio} · ${frames} frames`;
    }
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
    blit(heap, address, w, h, pageWidth) {
      if (page) page[0] = pageWidth;
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
      }
      const bytes = new Uint8ClampedArray(heap.buffer, address, w * h * 4).slice();
      ctx.putImageData(new ImageData(bytes, w, h), 0, 0);
      const done = performance.now();
      frameMs.push(done - tickAt);
      if (pendingInputs.length) latencyMs.push(done - pendingInputs[0]);
      pendingInputs.length = 0;
      frames += 1;
      wasmHeapBytes = heap.buffer.byteLength;
      document.body.dataset.frames = String(frames);
      report();
    },
    metrics() {
      const m = performance.memory; // Chromium only
      return {
        frames,
        frameMs: frameMs.slice(),
        latencyMs: latencyMs.slice(),
        wasmHeapBytes,
        jsHeapUsedBytes: m ? m.usedJSHeapSize : null,
      };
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

  // Pointer: a tap or click selects, one-finger drag pans, two fingers pinch.
  const pointers = new Map(); // id -> { start, last }
  let moved = false;
  let pinch = null;
  function pinchState() {
    const [a, b] = [...pointers.values()].map((p) => p.last);
    return { d: Math.hypot(a[0] - b[0], a[1] - b[1]), m: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2] };
  }
  canvas.addEventListener("pointerdown", (e) => {
    canvas.focus();
    canvas.setPointerCapture(e.pointerId);
    const p = local(e);
    pointers.set(e.pointerId, { start: p, last: p });
    moved = pointers.size > 1;
    pinch = pointers.size === 2 ? pinchState() : null;
  });
  canvas.addEventListener("pointermove", (e) => {
    const rec = pointers.get(e.pointerId);
    if (!rec) return;
    const p = local(e);
    if (pointers.size === 1 && !moved) {
      if (Math.hypot(p[0] - rec.start[0], p[1] - rec.start[1]) <= 4) return; // still a tap
      moved = true;
    }
    const prev = rec.last;
    rec.last = p;
    if (pointers.size === 2 && pinch) {
      const next = pinchState();
      if (pinch.d > 0 && next.d > 0 && next.d !== pinch.d) {
        push(`zoom ${next.m[0]} ${next.m[1]} ${next.d / pinch.d} ${e.timeStamp}`);
      }
      push(`pan ${next.m[0] - pinch.m[0]} ${next.m[1] - pinch.m[1]} ${e.timeStamp}`);
      pinch = next;
    } else if (pointers.size === 1) {
      push(`pan ${p[0] - prev[0]} ${p[1] - prev[1]} ${e.timeStamp}`);
    }
  });
  function lift(e, cancelled) {
    if (!pointers.has(e.pointerId)) return;
    const p = local(e);
    if (!cancelled && !moved && pointers.size === 1 && e.button === 0) {
      push(`click ${p[0]} ${p[1]} ${e.timeStamp}`);
    }
    pointers.delete(e.pointerId);
    pinch = pointers.size === 2 ? pinchState() : null;
    if (pointers.size === 0) moved = false;
  }
  canvas.addEventListener("pointerup", (e) => lift(e, false));
  canvas.addEventListener("pointercancel", (e) => lift(e, true));

  // Wheel: ctrl-wheel (and trackpad pinch, which browsers report as
  // ctrl-wheel with fractional deltas) zooms about the pointer with the exact
  // fractional factor; a plain wheel or two-finger scroll pans.
  canvas.addEventListener("wheel", (e) => {
    e.preventDefault();
    const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 400 : 1;
    const [x, y] = local(e);
    if (e.ctrlKey) {
      push(`zoom ${x} ${y} ${Math.exp(-e.deltaY * unit * 0.01)} ${e.timeStamp}`);
    } else {
      push(`pan ${-e.deltaX * unit} ${-e.deltaY * unit} ${e.timeStamp}`);
    }
  }, { passive: false });

  // Keys: one unmodified printable key press, no auto-repeat or composition.
  canvas.addEventListener("keydown", (e) => {
    if (e.repeat || e.isComposing || e.ctrlKey || e.metaKey || e.altKey) return;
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
