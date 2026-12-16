# M8 acceptance, per target

This file covers roadmap M8, "Typography" ([ROADMAP.md](ROADMAP.md)). A milestone is complete only when **all four targets pass**. Each M8 item is listed below for every target, with the evidence behind each cell.

The same CI runs also repeat the M0 to M7 checks unchanged:
- M0 web parity stays at maximum difference 0 in every category, with draw ops compared exactly (see [WEB.md](WEB.md)).
- All M1 ink fixtures and the M2 motion and M3 viewport replay fixtures still match.
- These checks still pass: the M2 `--motion-check`, M3 `--viewport-check`, M4 `--paths-check`, M5 `--images-check`, M6 `--nested-check` and M7 `--curl-check`.

See [M0-ACCEPTANCE.md](M0-ACCEPTANCE.md) to [M7-ACCEPTANCE.md](M7-ACCEPTANCE.md). The M0 chart's recorded ops are still pinned by hash per OS (`demo/tests/m0_ops.rs`) and still match.

**Status: not complete.** Windows, Linux and the web pass in CI. macOS (the demo binary and the AppKit app through the FFI) has not run M8 in CI: every hosted macOS job for this revision was cancelled in the queue before starting. The macOS column says so; it needs one Apple run on this revision.

**Revision under test:** `f1cc9b7a56f752d79d8d0a7bbf8ec03e5d84ed6f`. The next commit adds this file, the roadmap status and design paragraph, the M8 notes in WEB.md and KNOWN-GAPS.md, and the `unicode-segmentation` note in ROADMAP.md. It changes no code.

**CI runs (all on this revision):**
- Desktop (Windows and Linux): run 49809008116, success.
- Web (WebGL 2 and CPU): run 49809008187, success on attempt 2. Attempt 1 passed every check, then GitHub's artifact service returned an HTML error page while finalizing the upload; only that job was re-run.
- Apple (macOS app, iPad build): run 49809008075, cancelled twice in the queue (GitHub: "The job was not acquired by Runner of type hosted"; macOS capacity); run 49815644413 on the docs commit 671e092 (same code) was cancelled in the queue the same way, twice (attempt 1 and its one re-run). **macOS has not run M8 in CI.** The only Apple run that started, 49807404628 on 2e694b8, built and ran the workspace tests on macOS: the paragraph geometry matched the reference everywhere except the 19 chord numbers, which commit f1cc9b7 fixes (as on Windows).. Attempt 1 was cancelled in the queue before any step started and was re-run once.

Cell values:
- **pass**: a check ran in CI on that target and passed.
- **fail**: a check ran and failed.
- **pending**: needs a person with real hardware.
- **n/a**: the target has no such path.

## What is under test

### The library: selectable rich paragraphs

The library adds one module, `stavro_graphics::paragraph` (`src/paragraph.rs`), one `TextMeasure` method and small input types. `Painter` is unchanged; `View` gains one defaulted method.

- **`TextMeasure::paragraph(text, spans, base, max_width) -> Paragraph`.**
  - `TextSpan`s style consecutive byte ranges of the text (font, size, colour) and must tile it (`validate_spans`). `Direction` is the paragraph's base direction (UAX #9 level): it decides alignment, the order of mixed runs and which way "forward" goes at line ends.
  - The Skia backend (`skia/src/shaper.rs`) runs SkParagraph: HarfBuzz shaping with ligatures and marks, ICU bidi and line breaking, and font fallback **through the bundled faces only** (Noto Sans, Serif, Bold, KR, Hebrew, Arabic, Devanagari and the monochrome Noto Emoji; never system fonts, so every OS shapes with the same bytes). It reports what it drew: glyph runs per line and one box per shaping cluster. A character no bundled face has is an error (`TextError::MissingGlyph`), not a tofu box.
  - The recorder's monospace measure implements it as well for left-to-right text (tests without fonts) and refuses a right-to-left base.
- **`Paragraph`** is plain data (comparable, cacheable). It turns the cluster boxes into **UAX #29 grapheme boxes** (`unicode-segmentation`):
  - a letter with its combining marks, a Hangul syllable, a Devanagari consonant with its vowel sign and an emoji ZWJ or skin-tone sequence are each one grapheme: one caret step, one deletion;
  - a ligature cluster over several graphemes (`ffi` in Noto Sans) is split evenly in its direction, so a caret can stand inside it;
  - graphemes are ordered visually per line with **shared edges**, so the position between two neighbours is one number whichever grapheme the caret attaches to.
- **`Caret { offset, affinity }`**: a byte offset at a grapheme boundary and an `Affinity`.
  - `Downstream` (the default) is the leading edge of the grapheme that starts at the offset; `Upstream` the trailing edge of the one that ends there. They differ at a **soft wrap** (end of one line, start of the next) and where the **direction changes**.
  - `Paragraph::caret` gives the canonical form: offset 0 is downstream, the end of the text is upstream, after a hard break is downstream, and inside a run (where both agree) downstream. Two canonical carets with the same offset are at different places.
- **Questions, all answered from the one measurement**:
  - `caret_rect(caret)`: line, x, top and bottom;
  - `hit(point)` and `hit_line(line, x)`: the caret attached to the grapheme the point is over;
  - `move_caret(caret, motion, goal_x)`: `Left`/`Right` are **visual** (they follow the screen across bidi runs), `LineStart`/`LineEnd` logical, `Up`/`Down` keep a goal x, `Start`/`End`;
  - `selection_rects(range)`: one rectangle per visual piece per line, so a selection over mixed directions shows as several pieces;
  - `draw(painter, origin)` and `placed(origin)`: glyph runs coloured per span;
  - `carets()`, `is_boundary`, `snap`, `line_at_y`, `color_at`.
- **Input:** `Modifiers { shift, alt, command }` (command is Ctrl on Windows and Linux, Cmd on Apple), `Event::ModifiedKey { key, modifiers }` delivered to `View::on_modified_key` (default: unhandled), and `PointerSample::modifiers` (`with_modifiers`). Plain keys stay `Event::Key`.

### The demo: text storage, editing, undo and the card

`demo/src/text.rs` owns everything about the text. The library holds no text state.

- **The card** (576 × 440) sits under the M7 book; **8** eases the document viewport down to it, and **0** comes back. It holds two blocks wrapped at 360 card units:
  - block 0, left to right: serif, bold and sans spans in several sizes and colours, an `ffi` ligature, Hebrew (`שלום`), Arabic (`مرحبا`), Devanagari, Hangul (`한글`), a combining accent (`é` as `e` + U+0301) and emoji (`👩‍👩‍👧‍👦`, `👍🏽`), with **chords in a lane above each line placed from the same paragraph's caret positions**;
  - block 1, right to left, with English inside.
- **Storage and editing** (`Doc`): the strings and their span list; insert, Backspace and Delete by grapheme or selection, Enter as a hard break; span and chord offsets follow edits. **Undo and redo** keep whole states.
- **Input policy:**
  - mouse or pen: a press places the caret (Shift extends), a drag selects, across lines and directions;
  - touch: a tap places the caret, a touch that starts on the caret drags the selection's moving end, other touches pan the chart;
  - keys while a block has focus: arrows (visual left and right, sticky column up and down), Home and End (logical line start and end), Shift extends, Ctrl/Cmd with Left/Right acts as Home/End and with Up/Down goes to the block's start or end, Ctrl/Cmd+A selects the block, Ctrl/Cmd+Z undoes and Shift+Z or Y redoes; typing inserts, also letters that are ink shortcuts elsewhere; Escape leaves the text;
  - the caret does not blink, so an idle card asks for no frames.

## Evidence names

- **T:name**: a Rust test run by `cargo test --workspace --locked` in every Rust CI job:
  - `src/paragraph.rs`: `ltr_carets_round_trip_and_wrap_affinity`, `bidi_boundaries_have_two_positions_and_movement_is_visual`, `rtl_paragraph_ends_and_line_movement`, `ligatures_split_and_combining_marks_stay_whole`, `hard_breaks_empty_lines_and_vertical_goal`, `spans_must_tile_the_text`;
  - `src/recording.rs`: `monospace_paragraphs_break_at_newlines_and_refuse_rtl`;
  - `src/lib.rs`: `modified_keys_default_to_unhandled_and_reach_the_view`;
  - `skia/tests/paragraph.rs` (real shaping): `complex_characters_are_whole_graphemes_and_ligatures_split`, `every_caret_maps_to_screen_and_back`, `glyphs_sit_inside_their_grapheme_boxes`, `walking_right_and_left_visits_every_position`, `layout_is_deterministic_and_reports_missing_glyphs`;
  - `demo/tests/text.rs`: `layout_fits_and_chords_sit_on_their_syllables`, `doc_replace_moves_spans_and_chords`;
  - `demo/src/text_check.rs`: `m8_acceptance_passes` (the whole suite) and `web_sequence_holds` (the browser's section 11 sequence, natively);
  - `ffi/tests/engine.rs`: `text_card_through_the_ffi`, `text_check_passes_through_the_ffi`.
- **TC**: `--text-check [dir]`, the M8 acceptance run, headless (`demo/src/text_check.rs`).
  - It drives the real chart and its text card through the chart's own `View` entry points, in view coordinates, on a controlled clock, as a host does. Geometry comes from the library's `Paragraph` (what the card draws, hits and selects with) and from the recorder (what the painter was asked to draw); pixels from the CPU raster.
  - It prints a JSON report and exits 1 on any failure. With a directory it writes `text-check.json`, `m8-geometry.json` (every line break, glyph, grapheme box and caret rectangle of both blocks, pretty-printed so files compare byte for byte) and the capture `m8-text.png`. CI uploads them as `m8-comparison-<platform>-<sha>-r<attempt>`.
  - Where it runs: the packaged binary on Windows (`scripts/windows.ps1`) and Linux (`scripts/linux.sh`); the demo binary on macOS (`scripts/macos.sh smoke`); the AppKit app through the FFI (`"Stavro Graphics M0" --text-check` in `scripts/macos.sh package`); inside the wasm build in Chromium on both renderers (W).
  - Its sections:
    - **layout**: lines, line starts, graphemes, glyphs and carets per block, with digests of the glyph positions and the caret rectangles.
    - **roundtrip**, at zoom 100%, 125% (one pinch sample) and 161.051% (five keyboard steps of 1.1): a mouse press at every caret's screen position gives back a caret at that position (the same caret where the position is unique), and a touch tap the same.
    - **affinity**: at every soft wrap and direction change the two affinities stand at different places; End lands upstream at a wrap and Home downstream; each is hit back.
    - **movement**: Left and Right visit every visual slot and come back; Home/End; Up/Down keep their column; Shift extends; Cmd/Ctrl combinations; Left/Right collapse a selection.
    - **selection** at the three zooms: a mouse drag across a wrapped line, a Shift+click over three lines and a selection over mixed-direction runs. Every selected grapheme, and no other, lies under the selection rectangles.
    - **graphemes**: the combining accent, Hangul, the ZWJ family, the skin-tone emoji, a Devanagari consonant with its vowel sign and an Arabic letter are each one step and one Backspace (undo restores); the `ffi` ligature is one glyph with carets at four ordered places, and a press inside it lands at offsets 1 and 2.
    - **zoom**: at the three zooms × device scales 1, 1.25 and 2, the recorded glyphs and selection rectangles are the paragraph's mapped through the chart transform, and the raster shows the selection colour under every selected grapheme and under no other, and the caret where it is.
    - **chords** and **editing**: typing (including `p`, an ink shortcut), Backspace, Enter (3 lines become 4), undo and redo through Ctrl/Cmd keys, Escape, a refused character with no bundled face (U+2713), an empty block; the 6 chords stay over their syllables after each edit.
    - **idle**: 0 frames requested in the 2 s after interaction.
    - **reference**: the card with a selection at device scale 1 against the committed `assets/reference/m8-text.png` (rendered on Linux x86_64), with the M4 tolerance: mean ≤ 1.0 and at most 0.4% of pixels over 48.
    - **geometry**: the target's own geometry text (what it writes as `m8-geometry.json`: 2,431 numbers, 71,954 bytes) against the committed `assets/reference/m8-geometry.json`, **byte for byte**. On a difference it fails with the count, the largest difference and the first line. So every target that runs TC (both desktop binaries, the app through the FFI and both web renderers) compares itself with the same file.
    - **timings**: chart render with the card, hit test, drag sample and card render at 2x.
- **G**: the geometry files themselves, uploaded from every target. TC's `geometry` section already compares each with the reference. On macOS, CI also compares the demo binary's file with the app's using `cmp`, and the files were compared again after download (`sha256sum`, see below).
- **SW**: Swift package tests against the real engine (`ControllerTests.swift`): `testTextCheckPassesThroughTheEngine` (TC through the FFI), `testTextKeyFollowsTheSharedRules` (the AppKit/UIKit key mapping) and `testTextCardThroughTheController` (click, arrows, Shift, typing, Cmd+Z, Escape through `ChartController`).
- **S**: the winit window smoke run (`--smoke`). Its `text` segment runs through the window's real input and draw paths: **8**; a mouse click at a probe caret; ArrowRight; Shift+ArrowDown; a mouse drag across the right-to-left block over 3 rows; typing `x` (one relayout) and Ctrl/Cmd+Z; Escape. It reports frame time, input latency (first and steady) and RSS; the two idle seconds come from the whole run.
- **W**: the web CI run (`web/parity/run.mjs`, section 11) on both renderers (WebGL 2 and `?renderer=cpu`), each at device pixel ratios 1, 1.25 and 2, with real Chromium input (see [WEB.md](WEB.md)): TC inside the wasm build; a real click at a probe; arrows, Shift+ArrowDown, End upstream and Home downstream; a real drag across the right-to-left block (≥ 3 rows, screenshot kept); typing `p` with the ink tool unchanged, Ctrl/Cmd+Z, Escape; metrics; two idle seconds; no page errors. Renderer parity adds `text` and `textsel` states.
- **P**: web parity (`web/parity/diff.mjs`) adds the `paragraph` case: the full geometry and the card's draw ops at rest, with the caret inside `ffi` and with a right-to-left selection, native against wasm, **compared exactly**.

## Demonstration

| Item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| A selectable paragraph with mixed fonts, sizes and colours | pass | not run (no hosted macOS runner) | pass | pass | TC `layout` (five styles: serif, bold, sans, script and italic, in four sizes (17 to 24) and five colours); `m8-text.png`; W screenshots |
| Ligatures (`ffi` in "official") | pass | not run (no hosted macOS runner) | pass | pass | TC `graphemes.ligature`: one glyph, carets at 4 ordered places, a press inside lands at offsets 1 and 2 |
| Combining marks, Hangul, emoji ZWJ and skin tone, Devanagari | pass | not run (no hosted macOS runner) | pass | pass | TC `graphemes`: each one grapheme, one step and one Backspace; T `complex_characters_are_whole_graphemes_and_ligatures_split` |
| Bidirectional text (Hebrew and Arabic in a left-to-right block; a right-to-left block with English inside) | pass | not run (no hosted macOS runner) | pass | pass | TC `affinity` (4 direction changes), `movement`, `selection` (mixed pieces 2) |
| Font fallback through the bundled faces | pass | not run (no hosted macOS runner) | pass | pass | TC `layout`: Hebrew, Arabic, Devanagari, Hangul and emoji fall back to their bundled faces from each span's font list; U+2713 refused with `MissingGlyph`; T `layout_is_deterministic_and_reports_missing_glyphs` |
| Click between characters, move the caret, select across wrapped lines | pass | not run (no hosted macOS runner) | pass | pass | TC `roundtrip`, `movement`, `selection`; S `text` (click caret 44, drag [4, 102] over 3 rows); W (click 44, ArrowRight 44 → 61, Shift+ArrowDown [61, 140] in 2 boxes, drag [4, 102] on 3 rows) |
| One measurement for rendering, selection and chord placement | pass | not run (no hosted macOS runner) | pass | pass | design: the card draws, hits, selects and places chords from one `Paragraph` per block (chord names are one-span paragraphs); TC `zoom` (recorded glyphs and selection rectangles are the paragraph's), `chords_on_syllables` 6 |
| The application owns text storage, editing and undo | pass | not run (no hosted macOS runner) | pass | pass | design (`demo/src/text.rs`, `Doc`); TC `editing` (typed `p8e+ `, Enter 3 → 4 lines, 4 undo steps, chords follow) |

## Pass criteria

| Condition | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| Every valid caret maps from text to screen and back | pass (171 carets × 3 zooms; mouse and touch hit back; bar offset 0) | not run (no hosted macOS runner) | pass | pass (TC in wasm, GL and CPU, DPR 1, 1.25 and 2) | TC `roundtrip`; T `every_caret_maps_to_screen_and_back` |
| Ambiguous boundaries have a defined affinity | pass (4 soft wraps and 4 direction changes; the two affinities stand apart and each is hit back; End upstream, Home downstream) | not run (no hosted macOS runner) | pass | pass (and a real End lands at [130, upstream], Home at [40, downstream]) | TC `affinity`; W |
| Left/Right/Home/End/Up/Down, Shift and Ctrl/Cmd combinations | pass (88 and 77 visual slots walked both ways; Up/Down keep their column) | not run (no hosted macOS runner) | pass | pass | TC `movement`; S; W |
| Selection follows the visible glyphs at 100%, 125% and 161.051%, at DPR 1, 1.25 and 2 | pass (selected 45 / other 40 graphemes, 2 rectangles, every zoom × device scale) | not run (no hosted macOS runner) | pass | pass (and GL against CPU `textsel` flat max 0, edge 0 pixels over 48) | TC `selection`, `zoom`; W renderer parity |
| Drag and Shift+click across wrapped lines and mixed-direction runs | pass (drag [12, 73] over 2 lines, Shift+click [12, 132] over 3, mixed [21, 39] in 2 pieces) | not run (no hosted macOS runner) | pass | pass (real drag [4, 102] on 3 rows) | TC `selection`; S; W |
| Complex characters and right-to-left runs | pass | not run (no hosted macOS runner) | pass | pass | TC `graphemes`, `affinity`; block 1 throughout |
| Geometry, line breaks, glyph positions, caret and selection rectangles and hits identical across targets | pass (byte-identical, sha256 `f1e22dcb…`) | not run (no hosted macOS runner) | pass (byte-identical) | pass (GL and CPU files byte-identical; paragraph categories 0 in P) | TC `geometry` (2,431 numbers against `assets/reference/m8-geometry.json`); G; P |
| Reference capture | pass (mean 0.242, 0.03% strong, max 144) | not run (no hosted macOS runner) | pass (mean 2.4e-5, max 1; the reference machine) | pass (mean 2.4e-5, max 1 in wasm, GL and CPU) | TC `reference` (`assets/reference/m8-text.png`) |

## Every target

| Item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| M0 re-run (parity Δ = 0, draw ops exact) | pass | not run (no hosted macOS runner) | pass | pass (17 categories, every one 0; 139,020 values; PARITY OK) | Same CI jobs; T `m0_chart_ops_are_unchanged` |
| M1 to M7 checks | pass | not run (no hosted macOS runner) | pass | pass | `--replay-check`, `--motion-check`, `--viewport-check`, `--paths-check`, `--images-check`, `--nested-check`, `--curl-check`, S, W sections 1 to 10 |
| `--text-check` | pass | not run (no hosted macOS runner) | pass | pass (wasm, GL and CPU, DPR 1, 1.25 and 2) | TC |
| Chart render with the card (CPU raster) | 14.3 ms | not run (no hosted macOS runner) | 6.3 ms | wasm card reference render 20 ms (GL page), 19.5 ms (CPU page) | TC `timings`, `reference.render_ms` |
| Hit test / drag sample / typing | 0.072 µs / 6.2 µs / 0.52 ms per character | not run (no hosted macOS runner) | 0.056 µs / 3.9 µs / 0.26 ms | suite 0.9 to 1.0 s in wasm | TC `timings`, `editing` |
| Frame time (text segment) | median 3.83 ms (p95 4.58, max 5.10; 24 frames); whole run draw median 6.02 ms | not run (no hosted macOS runner) | median 3.64 ms (p95 4.05, max 4.75; 24 frames); whole run 3.09 ms | GL median 0.7 / 0.8 / 0.8 ms; CPU 14.1 / 21.2 / 52.8 ms (DPR 1 / 1.25 / 2) | S `text.frame_ms`; W `text metrics` |
| Input latency, first / steady median | text 3.94 / 3.80 ms (23 samples); whole run 4.88 / 6.86 ms | not run (no hosted macOS runner) | text 3.80 / 3.62 ms; whole run 3.46 / 4.75 ms | GL 1.6 / 14.4, 2.3 / 15.9, 5.3 / 15.2 ms; CPU 15.5 / 27.8, 37.7 / 34.8, 68.8 / 66.4 ms (DPR 1 / 1.25 / 2; steady keys wait for the next animation frame) | S `text.input_latency_ms`; W |
| Memory | RSS 51.6 MB | not run (no hosted macOS runner) | RSS 42.9 MB | wasm heap 67.75 to 71 MB; JS heap 9.5 MB | S `rss_mb`; W |
| 0 frames requested in 2 idle seconds | pass | not run (no hosted macOS runner) | pass | pass (0 rAF, 0 frames; GL and CPU, three DPRs) | S `idle_frames_requested` 0; TC `idle`; W |
| CI publishes apps, web ZIP and comparison files | pass | not run (no hosted macOS runner) | pass | pass | Artifacts `m8-comparison-<platform>-<sha>-r<attempt>` (`text-check.json`, `m8-geometry.json`, `m8-text*.png`), `m8-comparison-web-<sha>-r<attempt>` (geometry and suite per renderer, text screenshots) |

## Hands-on rows (PENDING, for Devon)

| Check | Windows | macOS | Linux | Web | iPad |
|---|---|---|---|---|---|
| 8 eases to the text card; both paragraphs look right: fonts, sizes, colours, the `ffi` ligature, accents, Hebrew, Arabic, Devanagari, Hangul and emoji, the right-to-left block aligned right; 0 comes back | pending | pending | pending | pending | pending |
| A click between two characters puts the caret there, also inside `ffi`, at either side of a Hebrew or Arabic word, and after an emoji family | pending | pending | pending | pending | pending (finger tap and Pencil) |
| Left and Right move one visible character at a time, also through the right-to-left words; Home and End; Up and Down keep the column | pending | pending | pending | pending | pending (hardware keyboard) |
| At a wrapped line, End shows the caret at the end of the line and Home at the start of the next | pending | pending | pending | pending | pending (hardware keyboard) |
| Shift+arrows, Shift+click and a drag select across wrapped lines and mixed-direction runs; the highlight sits under the visible glyphs | pending | pending | pending | pending | pending (Pencil drag; touch: drag from the caret) |
| The same at another zoom (pinch, Ctrl/Cmd+wheel or +/−) and on a display with another scale | pending | pending | pending | pending | pending (pinch) |
| Typing, Backspace on an accent, an emoji family and a Hangul syllable, Enter, Ctrl/Cmd+Z and redo; the chords stay over their syllables | pending | pending | pending | pending | pending (hardware keyboard; no on-screen keyboard, see notes) |
| While the text has focus, ink shortcuts type letters; Escape gives them back | pending | pending | pending | pending | pending |
| Clicking, moving and selecting feel immediate; an idle card does not keep the machine busy | pending | pending | pending | pending | pending |

## Departures and notes

- **Paragraph x positions are snapped to whole font units.** This is the one place where the maths differs between targets. The Windows build of Skia gives glyph advances that differ from the Linux, macOS and wasm builds by 3 to 6e-5 px per glyph (f32 rounding in its shaper). The true advance is a whole number of font units × size / units-per-em. So `skia/src/shaper.rs` (`snap_to_font_units`) takes every gap between neighbouring glyph and cluster edges on a line and rounds it to whole units of the font that draws there. It anchors the line at its start edge (snapped to 1/1024 px) and adds the gaps up again in f64. Glyph positions, cluster boxes and line extents all come from those edges, so carets, hits, selection rectangles, chords and drawn glyphs still share one measurement. Each value moves by under 0.002 px, and kerning and ligature positions are kept because they are whole font units too. Chord names are shaped the same way (one-span paragraphs). The M0 `layout()` path is unchanged, so the M0 ops stay pinned by hash per OS as before. y values (line tops, bottoms and baselines) already agreed on every target and are not touched.
- **The geometry files are compared as text.** Each target writes its geometry with the same Rust serializer (`text_check::geometry_text`). In the browser, the wasm build returns that text and the page saves it unchanged, rather than re-serializing it with `JSON.stringify` (which writes `131` where Rust writes `131.0`). The reference is `assets/reference/m8-geometry.json`.
- **Raster tolerances.** Geometry, line breaks, glyph positions, caret and selection rectangles and hit results are compared exactly. Pixels are not. The TC reference capture uses the M4 tolerance (mean ≤ 1.0, at most 0.4% of pixels over 48). The zoom section's coverage test asks for the selection colour under every selected grapheme's box (inset 1 device px) and under no other. Web renderer parity (GL against CPU) uses the M4 GL tolerance for the `text` and `textsel` states.
- **Caret affinity rules.** `Downstream` is the leading edge of the grapheme that starts at the offset, and `Upstream` the trailing edge of the one that ends there. At a soft wrap that puts `Upstream` at the end of the earlier line and `Downstream` at the start of the next; at a direction change it puts each with its own run. A click takes the nearest edge of the grapheme under the pointer and attaches the caret to that grapheme, so a click on the right half of a wrapped line's last grapheme stays on that line. End gives upstream and Home downstream.
- **A ligature is split evenly.** Noto Sans draws `ffi` as one glyph with no caret positions inside it (no GDEF ligature caret table is read), so the three graphemes share its advance evenly. The same rule applies on every target.
- **Touch and Pencil.** The card takes every `PointerKind` through one path. CI drives it with mouse events, plus touch taps in TC's roundtrip. A finger tap places the caret, and a finger drag that starts on the caret moves the selection's end; any other finger drag pans the chart. Pencil works like a mouse. Hands-on rows check these on the iPad.
- **iPad keyboard.** Keys reach the card from a hardware keyboard (`pressesBegan`). There is no on-screen keyboard (no `UIKeyInput`) and no key repeat yet. See [KNOWN-GAPS.md](KNOWN-GAPS.md), which also lists IME composition (not supported on any target) and hyphenation.
- **Font fallback uses the bundled faces only.** Characters that no bundled face covers are refused with `MissingGlyph` (U+2713 in the editing check), rather than borrowing a system font that differs between machines.
