// The npm entry point. The page glue (dist/app.js) and the Emscripten module
// are classic scripts that expect their elements to exist, so mount() builds
// those, then loads the two scripts in order.
import { markup } from "./dist/markup.js";

let mounted = null;

/** Show the drawing area in `container`. See index.d.ts. */
export function mount(container, options = {}) {
  if (mounted) return Promise.reject(new Error("stavro-graphics-web: already mounted on this page"));
  mounted = start(container, options);
  return mounted;
}

async function start(container, { baseUrl, renderer, toolbar = true }) {
  if (renderer !== undefined && renderer !== "gl" && renderer !== "cpu") {
    throw new TypeError(`stavro-graphics-web: unknown renderer ${renderer}`);
  }
  const base = new URL(baseUrl ?? new URL("./dist/", import.meta.url), document.baseURI);
  if (!base.pathname.endsWith("/")) base.pathname += "/";

  const root = document.createElement("div");
  root.className = "stavro-graphics";
  root.innerHTML = markup;
  root.querySelector("#toolbar").hidden = !toolbar;
  await stylesheet(new URL("stavro-graphics-web.css", base));
  container.append(root);

  if (renderer) window.stavroRenderer = renderer;
  const ready = started();
  await script(new URL("app.js", base));
  window.Module.locateFile = (file) => new URL(file, base).href;
  await Promise.all([script(new URL("stavro-graphics-web.js", base)), ready]);
  return { element: root, api: window.stavro };
}

// The glue reports its first frame, or a failure, on <body>.
function started() {
  const { dataset } = document.body;
  return new Promise((resolve, reject) => {
    const look = () => {
      if (dataset.error) reject(new Error(`stavro-graphics-web: ${dataset.error}`));
      else if (dataset.ready) resolve();
      else return;
      observer.disconnect();
    };
    const observer = new MutationObserver(look);
    observer.observe(document.body, { attributes: true });
    look();
  });
}

function loaded(element, url) {
  return new Promise((resolve, reject) => {
    element.onload = () => resolve();
    element.onerror = () => reject(new Error(`stavro-graphics-web: cannot load ${url}`));
    document.head.append(element);
  });
}

function script(url) {
  const element = document.createElement("script");
  element.src = url.href;
  return loaded(element, url);
}

function stylesheet(url) {
  const element = document.createElement("link");
  element.rel = "stylesheet";
  element.href = url.href;
  return loaded(element, url);
}
