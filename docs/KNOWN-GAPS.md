# Known gaps

Logged, not fixed in M0.

## Decide before real notation (M4, M8) or a release

- **Verovio is LGPL-3.0.** It is the candidate for real notation (M4 vector paths, M8 typography)
  (`verovio` / `verovio-sys` 0.3.6, vendored C++). A static link into the
  iPad app (TestFlight / App Store) brings LGPL section 4 relinking
  obligations: ship object files or the app source so users can relink. The
  repository is public, so this is doable, but it needs a deliberate
  decision. The alternative is to keep Verovio outside the app and ship
  pre-rendered SVG assets. iOS is not a listed target of the bindings, so it
  would also be our own cross-compile. Until decided, the M0 noteheads stay
  hand-placed from Bravura anchors.
- **Ligature ToUnicode gap.** The PDF is drawn from glyph IDs, so a ligature
  glyph (`fl`, `ff`) carries no text of its own and extraction drops it (see
  "Ligatures in PDF text extraction" below). It breaks search, copy and
  VoiceOver on exported PDFs; fix it before anyone relies on the PDFs as
  text, either by passing source text and clusters to SkPDF or by disabling
  these ligatures for PDF output.

## Other gaps

- **Korean line breaking.** SkParagraph breaks Hangul between syllables
  (ICU default). Korean typography usually wants word-keeping (`keep-all`)
  so a break falls only at spaces. The fixture's Korean line is short and
  never wraps at the named widths, so M0 does not exercise it (M8 typography). Needs a
  line-break policy in the `TextMeasure` facade.
- **Ligatures in PDF text extraction.** The PDF is drawn from glyph IDs, so
  a ligature glyph (`fl`, `ff`) has no text of its own and `pdftotext` drops
  it ("kitchen oor", "Co ee"). Rendering is correct. It matters for search,
  copy and VoiceOver on exported PDFs; fix by passing the source text and
  clusters to SkPDF (or disabling these ligatures for PDF output). The
  validator avoids words that contain them.
- **No IME composition (M8).** The text card takes committed characters
  only: typed text arrives as finished characters (winit `Key::Character`,
  the DOM `keydown` key, AppKit `characters`, UIKit `UIKey.characters`).
  Marked (pre-edit) text from an input method (Japanese, Chinese, Korean
  composition, the macOS accent popup, dictation) is not shown or
  committed through the card. A real editor needs a composition range in
  the app's storage and the platform text-input client (`NSTextInputClient`,
  `UITextInput`, a hidden DOM `textarea`/`EditContext`, winit `Ime`).
- **No hyphenation (M8).** The roadmap row mentions hyphenation; M8 breaks
  lines at ICU line-break opportunities (UAX #14) only, through SkParagraph.
  Hyphenation needs dictionaries per language and a soft-hyphen policy in
  the `TextMeasure` facade. Korean `keep-all` (above) is the same kind of
  policy.
- **No on-screen keyboard on iPad (M8).** `ChartUIView` takes hardware
  keyboard presses (`pressesBegan`) but does not adopt `UIKeyInput`, so
  focusing the text card does not bring up the software keyboard. Caret
  placement and selection by touch and Pencil work without it.
- **No key repeat on iPad (M8).** UIKit's `pressesBegan` gives one press
  per key; hardware key repeat for arrows and Backspace is not synthesised.
  The Mac and the other hosts repeat named editing keys.
- **Ctrl+letter is not typed on macOS (M8).** The shared Swift `TextKey`
  rules drop Control combinations (they are Emacs bindings in Cocoa text
  views, which the card does not implement); Cmd is the shortcut modifier.
- **Text caret and selection reach only some screen readers (M11).** The
  rich-text blocks are text inputs on every host, with their value. The caret
  and selection are native text ranges on macOS (`AXTextArea` value and
  selected range) and in GTK (`GtkAccessibleText`). On Windows the AccessKit
  node carries the value only (no UIA `TextPattern` selection). On the web the
  textbox's `aria-description` names the caret and selection in words, not as
  a DOM selection. On iPad the element has the value but does not adopt
  `UIAccessibilityReadingContent` or `UITextInput`.
- **Selection by long press and handles (M8).** Touch places the caret by
  tap and drags it by starting on the caret; there is no long-press word
  selection, loupe or pair of selection handles yet. Pencil follows the
  pointer path (like the mouse).
- **Selection switches abruptly.** Clicking a different word starts that
  word's highlight from zero and drops the previous one at once; only
  toggling the same word fades out.
- **Wrapped lines reserve a chord row** even when they carry no chord.
- **Apple hosts render on the CPU and redraw the whole view.** Every
  repaint (including each fade frame) rasterises the full view at the
  backing scale and swaps the layer contents. Fine for the fixture, too slow
  for long scores at 2x on large windows. A Metal `Surface` with damage
  regions is the fix.
- **The PDF rasterizes filtered layers.** On the M5 page (page 3), a layer
  with a soft mask or a shadow is written by SkPDF as an image with an
  `/SMask`, at 288 dpi (`stavro_graphics_skia::pdf::RASTER_DPI`); text and
  shapes outside such layers stay vector. The board keeps its page text
  vector by casting the page's shadow from the paper rectangle alone. The
  offscreen caches are never printed: print draws every view directly.
- **Desktop GPU is proven only on a software GL in CI.** The Windows and
  Linux windows render with Skia Ganesh over OpenGL (falling back to the
  CPU). CI runs that path on Mesa llvmpipe; real drivers, vsync feel and
  multi-monitor scale changes are hands-on rows ([DESKTOP-GPU.md](DESKTOP-GPU.md)).
  The winit demo on macOS stays on the CPU (Metal is the Apple hosts' task).
  On llvmpipe the M11 shell on `--renderer=gpu` misses the shell budgets:
  - Windows: frame p95 and p99, warm and cold create, and memory growth.
  - Linux: memory growth.

  The cause is a fresh GL context per window, which recompiles Skia's
  programs and warms up the driver. It is informational: the judged Windows
  M11 run is the CPU fallback, which passes. A shared context is the fix if a
  real GPU shows it too.
- **Offscreen caches on Apple are CPU raster.** The Apple hosts render
  through the CPU raster surface, so their board caches are raster images
  too (no GPU, nothing to read back). WebGL 2 keeps its caches as textures
  on the same context.
- **Ink is not printed.** The PDF sheet is built from a fresh chart, so
  Pencil ink and the current zoom/pan are not part of the export; it always
  prints the fixed comparison sheet.
- **The iPad app target is built only in CI.** Without an iOS platform
  runtime, Xcode 26.3 offers no iOS destination and `actool` refuses the asset
  catalog. Locally the Swift package and the app sources are checked against
  the iPhoneOS SDK instead (`docs/APPLE.md`).
- **No native print on Windows or Linux (M9).** The winit host has no print
  dialog; on those targets the page is printed from the exported PDF
  (`--print-check <dir>`) in the system's PDF viewer at Actual size. The
  macOS and iPad apps print the same PDF bytes natively (`PDFDocument`,
  `UIPrintInteractionController`) from an explicit Print button. A Win32
  (`PrintDlgEx` and XPS) or GTK print path would be a host-only addition.
- **The M9 page is one page, not a paginator (M9).** The annotated page is a
  fixed 522 × 720 pt content box centred on Letter or A4. There is no flow of
  long content across pages, user-set margins or a scale-to-fit control in
  the app; the preview's zoom only moves the view, and the native dialogs'
  own scaling options apply when printing. The M0 PDF sheet remains the
  multi-page export.
- **The M9 page's ink is the committed set (M9).** The page prints the
  annotations in `assets/print/annotations.txt`, so every target draws the
  same strokes; ink drawn live in the app is not added to it (as with the
  M0 sheet above).
- **No damage-region repaint (M10).** The ROADMAP's M10 row lists
  damage-region repaint. M10 instead makes a full frame cheap: it culls
  off-screen pages, draws settled pages from a byte-budget page cache, and
  re-renders only the page a stroke commits to. Every host still rasterises
  and presents the whole window each frame. Partial present (softbuffer's
  damage rectangles, `setNeedsDisplayInRect`, a scissored GL pass) would be
  a host-side addition and would need a dirty-rectangle reply from the view.
- **Desktop M10 and the judged M11 Windows run measure the CPU path.** The
  GPU renderer is merged (Windows and Linux winit windows and the M11
  Windows shell, [DESKTOP-GPU.md](DESKTOP-GPU.md)), but `--perf-check` stays
  on the CPU renderer into softbuffer (it refuses `--renderer=gpu`). The M10
  desktop budgets and results are for that path, and resource loss on the
  desktop is simulated by recreating the softbuffer surface, raster target
  and offscreen pool; a real GL context loss is untested. The judged M11
  Windows shell runs on `auto`, which on the runner's GDI GL is the CPU
  fallback; the shell on Mesa llvmpipe is an informational CI step.
- **Apple resource loss is CPU-only (M10).** The Apple hosts render on the
  CPU through the FFI (see above), so there is no GPU context to lose. The
  app's `--perf-check` exercises the same purge-and-recreate path as the
  desktop. A real Metal or GL context loss is untested until an Apple GPU
  renderer exists. iOS memory warnings are not yet wired to
  `DocView::purge`.
- **Web GL performance is measured on SwiftShader (M10).** CI has no GPU,
  so the WebGL 2 numbers measure the GPU code path running on the CPU.
  Frame time includes a wait for the GPU per frame (Skia's sync plus a
  one-pixel read, because WebGL's `finish` does not block), so GPU work is
  counted rather than deferred. Pages for the page cache are rastered on the
  CPU and uploaded as textures under WebGL; on a real GPU, rendering them
  through Ganesh may be faster, which is unmeasured. Numbers on a real GPU and display are a
  pending hands-on row in [M10-ACCEPTANCE.md](M10-ACCEPTANCE.md).
- **The web GL median depends on the runner's CPU (M10).** SwiftShader
  runs the GPU work on whichever CPU the hosted runner draws. Before the
  overdraw cuts, the median was 9.9 to 14.2 ms on most SKUs but missed the
  16 ms budget on an AMD EPYC 7763 (16.6 ms) and an Intel Xeon Platinum
  8573C (16.8 ms). Two overdraw cuts lowered it on each SKU measured again,
  for example the 8573C from 16.8 to 14.5 ms, the 7763 from 16.6 to 15.1 ms
  and the Xeon 6975P-C from 12.6–12.9 to 10.9 ms. A slower SKU can still
  miss. Such a miss stays a FAIL: the message names the CPU and core
  count, and the summary prints it. The budget and the judged metric are
  unchanged. See "Two flaky misses on 56b5e46" in
  [M10-ACCEPTANCE.md](M10-ACCEPTANCE.md).
- **The M10 suite runs on a controlled clock (M10).** `--perf-check` feeds
  the view 60 Hz ticks and measures wall time around each frame and each
  input. It does not wait for vsync or the compositor, so presentation
  latency after the host hands the frame over is not included. During the
  resize gesture, the window host resizes its surface buffers without
  waiting for the window manager to apply the new outer size. On the web,
  the canvas backing store is resized while its CSS box stays put.
- **The 100-page document is the only paginated view (M10).** `DocView`
  shows generated pages for measuring. It is not a document format or an
  editor, and its ink is not saved between sessions.
- **macOS judges M10 growth on the physical footprint, not RSS.** On
  macOS, libmalloc's medium zone keeps freed pages resident but clean, so
  RSS between identical runs moves by anything up to about +15 MB while
  the physical footprint stays within about 1 MB. The demo and the app are
  judged on `phys_footprint` (read with `vmmap`) with a judged Core
  Animation leak guard, against the unchanged 8 MB budget; RSS is still
  reported. The footprint also counts the medium zone's dirty free pages,
  which swung one run by +9.9 MB after the loss purge. So the judged
  figure is the footprint less `MALLOC_MEDIUM` dirty, plus any rise in live
  malloc bytes. A real leak still raises the allocated bytes, and the unit
  tests check that it fails. See departures 13 and 15 in
  [M10-ACCEPTANCE.md](M10-ACCEPTANCE.md).
- **softbuffer leaks a layer per macOS surface.** softbuffer 0.4 adds a
  Core Animation sublayer for each surface it creates on macOS and never
  removes it, so the demo's simulated loss keeps the window surface there
  instead of recreating it (departure 14).
- **The page-turn shadow is simplified (M10).** To keep a 100-page turn
  inside the frame budget, the curl's shadow over the page below is a few
  translucent filled paths instead of the M7 gradient strip, and the
  already-turned page's back is the page image mirrored, not a separate
  render. The M7 book (`book.rs`) and its `--curl-check` keep the full
  shadow; only the 100-page document uses the cheaper one.
- **Windows menus are visible to screen readers through MSAA, not UIA
  (M11).** The native menu bar (muda, a Win32 `HMENU`) does not appear as a
  UIA `MenuBar` in the window's tree, and UIA sees the open F10 drop-down as
  an unnamed `Pane` (class `#32768`). AccessKit answers `WM_GETOBJECT` for the
  UIA root and `OBJID_CLIENT`; `OBJID_MENU` falls through to `DefWindowProc`,
  so MSAA exposes the menu bar with every menu by name and the drop-down's
  rows by name. Both MSAA views are judged in CI (`scripts/windows-uia.ps1`),
  and the UIA gaps are recorded in its report (`screen_reader`). A judged
  check that the drop-down is a UIA `Menu` with named `MenuItem`s failed in
  CI (run 49957331633) and was replaced by the two MSAA checks; the UIA gap
  stays open. NVDA reads
  MSAA menus; Narrator may announce an unnamed pane. There is no cheap safe
  fix: it would mean answering `OBJID_MENU` with our own provider. Narrator
  and NVDA are pending hands-on rows in
  [M11-ACCEPTANCE.md](M11-ACCEPTANCE.md).
- **Windows has no toolbar while native menus are on (M11).** With the
  default `native-menu` feature, the Windows window has a menu bar and a
  context menu but no toolbar; the drawn tool strip is shown only in a build
  without native menus. Every toolbar command is in the menus with its
  shortcut.
- **Hosts must share one FontBook per thread (M11).** Skia's HarfBuzz face
  cache (`gHBFaceCache`, 100 entries) keeps typefaces alive, and
  `purge_all_caches` does not clear it, so loading the bundled fonts per area
  grew the web heap 17.56 MB over the create/dispose loop (87.56 →
  105.12 MB). `bundled::book()` now loads them once per thread, which fixes
  this. The Apple FFI runs one engine thread per window, so it still loads
  one book per window. Its memory row passes, but a host that makes many
  threads, each loading its own fonts, would grow.
- **GTK presentation dominates frame time under llvmpipe (M11).** On the CI
  runner (no GPU, Mesa llvmpipe) the GTK host at `GDK_SCALE=2` misses
  three rows, as honest FAILs. On the measured commit `b0c925c` (run
  49971219716, AMD EPYC 7763):
  - frame median 25.41 ms (≤ 25) and p95 58.63 ms (≤ 50); p99 passes;
  - first-input latency max 107.98 ms (≤ 100);
  - warm create median 184.21 ms (≤ 150).

  At the median frame, Stavro's own work is 8.69 ms and GTK/GSK 15.16 ms.
  GTK/GSK holds most of the tail (p95 41.69 ms). On `7d441f8` (run
  49964550573, Intel Xeon 6975P-C) only the median failed, at 32.0 ms. The
  merge between them changed nothing on the GTK timed path, and code-identical
  paths were also slower on the 7763. That is consistent with a slower runner
  but does not prove it. GSK redraws for 15–20 ms per frame even when no
  texture is uploaded, so the tiled, changed-tiles-only upload cannot close
  the gap. GSK's Cairo renderer is not a reliable fix: its median ranged
  17.9–31.8 ms over four runs, with steady latency up to 40.8 ms. A real GPU
  is a pending hands-on row. Details in
  [M11-ACCEPTANCE.md](M11-ACCEPTANCE.md).
- **The GTK first create on an empty Mesa shader cache is slow (M11).** On a
  fresh llvmpipe cache the first area takes 1518–2022 ms to its first
  painted frame (budget 500; 2022 ms on `b0c925c`), almost all of it GSK
  compiling shaders. The judged row uses a cache filled by a prior launch
  (313 ms at scale 1, 359 ms at scale 2 on `b0c925c`; departure 22). A true first launch on a real GPU is pending.
- **The area renders on the CPU in every native host (M11).** GTK uploads
  each frame as a texture, Windows presents through softbuffer, and the
  Apple hosts set a CPU image on the layer. Only WebGL draws on the GPU.
- **The web page has two moderate axe findings (M11).** axe-core reports
  `landmark-one-main` (the page has no `main` landmark) and `region` (content
  outside a landmark), one node each, on both renderers. Section 14 fails only
  on serious or critical findings; these two are page structure around the
  drawing area, not the area's mirror.
