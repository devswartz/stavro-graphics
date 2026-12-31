# stavro-graphics-web

**Companion demo artifact.** This package is not part of the Graphics SDK, which is the Rust crates `stavro-graphics` and `stavro-graphics-skia`. It holds the project's demonstration chart and the experimental companion `stavro-application`.

The browser build of [Stavro Graphics](https://github.com/devswartz/stavro-graphics): the drawing area, its toolbar and its accessibility tree, rendered by Skia compiled to WebAssembly.

```html
<div id="chart" style="height: 600px"></div>
<script type="module">
  import { mount } from "./node_modules/stavro-graphics-web/index.js";
  const { api } = await mount(document.getElementById("chart"));
</script>
```

Serve the page over HTTP; browsers do not load WebAssembly from `file://`.

**With a bundler**, copy `node_modules/stavro-graphics-web/dist` to your public folder and pass its address, because the engine loads its own files at run time:

```js
import { mount } from "stavro-graphics-web";
await mount(element, { baseUrl: "/stavro/" });
```

## What it shows

The package contains the project's demonstration chart. A page cannot add its own view from JavaScript: a view is Rust code, compiled into the WebAssembly file with the `stavro-graphics`, `stavro-application` (experimental) and `stavro-graphics-skia` crates. The repository's `web/` folder is a complete host to copy.

One mount per page. `index.d.ts` documents the options and what `mount` returns.

## Licence

MIT OR Apache-2.0. The WebAssembly file contains third-party software (`THIRD-PARTY-NOTICES`) and fonts under the SIL Open Font License 1.1 (`dist/fonts`). Ship those notices with your application.
