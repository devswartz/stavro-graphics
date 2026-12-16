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
- **Offscreen caches on Apple are CPU raster.** The Apple hosts render
  through the CPU raster surface, so their board caches are raster images
  too (no GPU, nothing to read back). WebGL 2 keeps its caches as textures
  on the same context.
- **Ink is not printed.** The PDF sheet is built from a fresh chart, so
  Pencil ink and the current zoom/pan are not part of the export; it always
  prints the fixed comparison sheet.
- **Accessibility is a stub** (see `apple/ACCESSIBILITY.md`): no change
  notifications or actions, and not yet tried with VoiceOver.
- **The iPad app target is built only in CI.** Without an iOS platform
  runtime, Xcode 26.3 offers no iOS destination and `actool` refuses the asset
  catalog. Locally the Swift package and the app sources are checked against
  the iPhoneOS SDK instead (`docs/APPLE.md`).
