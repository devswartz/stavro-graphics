# Accessibility plan (M0 hosting: stub plus plan)

Per `docs/REVISIONS.md`, M0 needs only the hooks and a plan. The chart is one
drawn image, so without help VoiceOver sees an empty view.

## What exists

- **Engine hook (real, tested).** `ChartEngine.textElements()` returns the
  chart's text in reading order. The elements are:
  - title, sections, chord rows, lyric lines and the staff;
  - each with a `TextRole`, its plain text, its bounds in **view points**
    after zoom and pan, and a `visible` flag.
  - They come from the demo view (`FixtureChart::text_elements`), so they
    follow re-wrap, zoom and pan. Covered by `demo/tests/native_input.rs` and
    `ffi/tests/engine.rs`.
- **Host stub** (`StavroGraphicsKit/ChartAccessibility.swift`):
  - macOS: `ChartNSView` is an `AXGroup` labelled "Chart". Its children are
    static-text `NSAccessibilityElement`s built from the visible elements,
    with frames converted to screen space.
  - iPad: `ChartUIView` is an accessibility container whose
    `accessibilityElements` are `UIAccessibilityElement`s with frames in
    container space. Title and sections carry the `.header` trait.
  - Elements are kept (AppKit does not retain returned children) and
    rebuilt only when the visible engine elements change. The macOS frames
    are given in parent space, flipped by hand, because parent space is
    bottom-up even for a flipped view.
  - On macOS, the accessibility API (System Events) lists the "Chart" group
    with 29 static texts in reading order, top-down on screen, and they
    move when the toolbar zooms. Not yet tried with VoiceOver.

## Plan

1. **Notify.** After layout, zoom, pan or re-wrap changes the elements, post
   `NSAccessibility.post(element:notification: .layoutChanged)` on macOS and
   `UIAccessibility.post(notification: .layoutChanged, argument:)` on iPad.
   The selection fade must not trigger these posts.
2. **Read chords with their words.** VoiceOver should read "Chord G, on
   *lamp*". The demo already knows each chord's anchor syllable. Add the
   anchor's text range to `TextElement` so a lyric line can be read with its
   chords inline, or the chord row on its own as a choice in the rotor.
3. **Headings rotor.** Use title and sections as headings: `.header` on iPad;
   on macOS, `AXHeading` role elements or a custom rotor.
4. **Word selection as an action.** Each lyric word becomes an element with an
   activate action that sends the same `click` the pointer would, at the
   word's centre. Selection then works without a pointer. Announce the
   selected word.
5. **Zoom.** Map the accessibility zoom actions to the toolbar steps
   (`ZoomButton`): `accessibilityPerformZoom` and `accessibilityIncrement` and
   `accessibilityDecrement` on the group. Keep the focused element on screen
   by panning after a zoom.
6. **Staff.** Give the staff a description from the demo, such as
   "Staff: two quarter notes, G4 and B4". The music decisions stay in the
   demo, per CLAUDE.md.
7. **Exported PDF.** The PDF has no structure tags and loses the text of
   ligatures (see `docs/KNOWN-GAPS.md`). Tagged PDF from SkPDF
   (`SkPDF::Metadata` structure tree) is a separate item.
8. **Tests.**
   - Unit-test the element mapping in `StavroGraphicsKitTests`: counts, roles
     and frames after zoom.
   - XCUITest on macOS: query `app.groups["Chart"].staticTexts`.
   - Manual VoiceOver passes on Mac and iPad, recorded in the milestone report.

The boundary stays the same: the library supplies text and geometry, and the
native host owns the platform accessibility objects.
