# Stavro revisions to M0

Decisions from Devon and the Stavro manager. Where they conflict with `M0.md`, these take precedence.

## Purpose
The first real user is **Revive Song**: charts with lyrics, chords, section labels and simple notation, drawn and printed. Notivelo is a possible later user (shared ink and page-backdrop painting inside its native views). That is explicitly **not a goal now**: Notivelo keeps native text and CoreGraphics ink.

## Platforms
M0 targets **iPad (iPadOS) plus macOS**, then Windows. Linux is deferred: keep it building in CI if cheap, but there is no packaging or acceptance requirement for it.

## Embedded hosting
Prove the engine hosted **inside native views**: a SwiftUI/UIKit view on iPad and AppKit on Mac (WinUI 3 SwapChainPanel or similar on Windows later), with native toolbars around it. A standalone winit window is fine as a dev harness, but it is not the acceptance target.

## Real text
Proportional fonts with proper shaping and kerning (e.g. Skia's text shaping or HarfBuzz) and a text measure API. Include non-Latin lyrics: at least one Spanish line with accents and one Korean line. Chords anchor to exact syllables or characters, and lines wrap to the available width. The monospace `x = 48 + 12*i` fixture may stay as a unit test only.

## Input
Tap, pinch-zoom with focal point, pan, and Apple Pencil (pressure available to the view; coalesced and predicted touches stay in the host), as well as mouse and keyboard.

## Fixture
A short real chart (written for the fixture, not copyrighted) with a title, 2 sections, about 6 lyric lines, chords over syllables and one small staff with the two noteheads. Render at two widths: iPad portrait and Mac window.

## PDF
Keep the same-view-to-PDF export and the cross-platform comparison. Drop the physical print-and-overlay requirement, and trim the very detailed wheel-sample timing spec to a simple ordered-samples test.

## Accessibility
Design hooks so the native host can expose chart text to VoiceOver. M0 needs only the plan, not a full implementation.

## Keep
- The View / Painter / Surface split.
- Skia via `skia-safe`.
- SMuFL Bravura.
- The recorder plus real-render tests.
- Idle with no frames when settled.
- `#![forbid(unsafe_code)]` in the portable crates.

## Workflow
GitHub Actions workflows live in `ci/` until someone with the `workflow` token scope moves them into `.github/workflows/`. The local gh token lacks that scope, so do not push `.github/workflows/`.
