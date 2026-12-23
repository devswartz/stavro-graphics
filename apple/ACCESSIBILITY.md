# Accessibility on Apple (M11)

The chart is one drawn image. Since M11 the host exposes the area's
accessibility **tree** (`ChartController.accessTree()`, from the demo's
`chart_access`) as native elements; the library supplies roles, text,
geometry and actions, and the host owns the platform objects.

## The tree and its mapping

| Engine node | macOS (`NSAccessibilityElement`) | iPad (`UIAccessibilityElement`) |
|---|---|---|
| Document (root) | the `ChartNSView` itself: `AXGroup`, role description "document", label "Chord chart, zoom N%" | last element of the flat list, `.adjustable` (swipe up/down zooms) |
| Group (cards, lines) | `AXGroup` | labelled groups only (plain lines are skipped) |
| Heading | `AXHeading`, "heading level N" | `.header` |
| Static text | `AXStaticText` | `.staticText` |
| Button (lyric words) | `AXButton`, `AXPress` | `.button`, activate |
| Figure / image (staff, swatches) | `AXImage`, label = name + description | `.image`, label = name + description |
| Text input (rich-text blocks) | `AXTextArea`: value, selected range, number of characters, focusable | element with the value; activate focuses it |

Actions go back through `ChartController.accessAction(id:action:)`:

- Press/activate on a word sends `Click`; the engine selects the word.
- `AXIncrement` and `AXDecrement` on the document zoom in and out (iPad:
  `accessibilityIncrement` / `accessibilityDecrement` on the adjustable
  root element).
- Setting focus on a text block sends `Focus`.
- Cards offer a "Scroll Into View" custom action.

Frames are read from the tree when asked, so they are right after zoom, pan,
rewrap and window moves (screen coordinates on macOS, container coordinates
on iPad).

## Notifications

After a change the view posts `layoutChanged` (and `focusedUIElementChanged`
when the engine's focus moved), coalesced to one post per run-loop turn. Posts
wait while an animation runs (the selection fade, eased zoom) or a pointer is
down, and go out when the chart is at rest. `ChartNSView` counts posts per
name and any made while animating; the app's `--integration-check` asserts
posts happened and none during an animation.

## Verified in CI (macOS, `--integration-check`)

Children exist; each element's role matches the node's; frames are nonzero,
equal the node's bounds in screen space, and words lie in their lines;
`AXPress` selects a word; the text area's value and selected range match the
node; the staff's label carries its description; `AXIncrement` zooms and word
frames scale with the zoom; a pan shifts every frame by the same delta; a
narrow window rewraps with words inside the view.

## Still manual

- VoiceOver passes on Mac and iPad (reading order, rotor headings, word
  activation, text editing). See `docs/SCREEN-READERS.md`.
- The exported PDF has no structure tags (see `docs/KNOWN-GAPS.md`).
