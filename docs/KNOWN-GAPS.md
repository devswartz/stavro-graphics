# Known gaps

Logged, not fixed in this milestone.

- **Korean line breaking.** SkParagraph breaks Hangul between syllables
  (ICU default). Korean typography usually wants word-keeping (`keep-all`)
  so a break falls only at spaces. The fixture's Korean line is short and
  never wraps at the named widths, so M3 does not exercise it. Needs a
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
- **Ink is not printed.** The PDF sheet is built from a fresh chart, so
  Pencil ink and the current zoom/pan are not part of the export; it always
  prints the fixed comparison sheet.
- **Accessibility is a stub** (see `apple/ACCESSIBILITY.md`): no caching,
  change notifications or actions, and not yet tried with VoiceOver.
- **The iPad app target is built only in CI.** Without an iOS platform
  runtime, Xcode 26.3 offers no iOS destination and `actool` refuses the asset
  catalog. Locally the Swift package and the app sources are checked against
  the iPhoneOS SDK instead (`docs/APPLE.md`).
