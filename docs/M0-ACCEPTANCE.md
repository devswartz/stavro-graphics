# M0 acceptance, per target

Roadmap M0, "Visual and typographic parity" ([ROADMAP.md](ROADMAP.md)). A milestone is complete only when **all four targets pass**; a green build alone covers only the checks it ran. This file lists every roadmap item against every target and says what evidence backs each cell.

**Revision under test:** `5019ef9` (code; later commits change only documentation)
**CI runs (all green on this revision; the Apple run on main 11a42fe passed on its second attempt after the first was cancelled by the runner after 15 minutes with no step started):** [Stavro Graphics M0 (Linux, Windows) 49711184836](https://github.com/devswartz/stavro-graphics/actions/runs/49711184836) · [Stavro Graphics Apple (macOS, iPad) 49711184837](https://github.com/devswartz/stavro-graphics/actions/runs/49711184837) · [web 49711184854](https://github.com/devswartz/stavro-graphics/actions/runs/49711184854). The per-platform figures quoted below are from the first smoke runs of this change (M0 49709197690, Apple 49709197789), same code.

Cell values:

- **pass**: a check ran in CI on that target and passed.
- **fail**: a check ran and failed.
- **pending**: needs hands-on verification on real hardware; nobody has done it yet.
- **missing**: no check exists yet.

**W** is the web CI run ([Stavro Graphics M0 · web](https://github.com/devswartz/stavro-graphics/actions/runs/49711184854), [docs/WEB.md](WEB.md)): the same Rust chart compiled to WebAssembly runs in headless Chromium and its recorded layout (line breaks, baselines, chord anchors, glyph, notehead, stem and clip operations) is compared with the native build at 100% and 125% and at device pixel ratios 1, 1.25 and 2; the largest difference of every measure is 0. A smoke test renders, clicks a word, waits for the fade, ctrl-wheel zooms and resizes. Frame time, memory, idle frames in 2 s and input latency are measured in the same run (see the verification rules). Hands-on browser and touch checks are pending. M0 is therefore **not complete** until the missing and pending cells are resolved.

## Evidence names

- **T:name** is a Rust test run by `cargo test --workspace --locked` on every Rust CI job (Linux and Windows in `m0-desktop.yml`, macOS in `apple.yml` through `scripts/macos.sh check`). The tests are in `demo/tests/` and `skia/tests/`.
- **S** is the scripted window run `stavro-graphics-demo --smoke` (Linux under a virtual display, Windows and macOS on the runner's desktop session): it replays recorded input through the window host's own handlers, waits two idle seconds and prints frame times, memory and the idle-frame count.
- **P** is the PDF validation by poppler (`scripts/validate-pdf.py`) that every `package` step runs on the extracted app.
- **A** is the native macOS AppKit app and its own headless `--export-pdf` (`scripts/macos.sh package`).

## Page content

| Roadmap item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| Title | pass | pass | pass | pass (geometry parity, W) | T:the_bundled_fixture_parses_into_the_expected_chart, T:text_elements_cover_title_sections_chords_lyrics_and_staff_in_reading_order; P checks the text in the PDF |
| Subtitle | pass | pass | pass | pass (geometry parity, W) | T:subtitle_and_styled_paragraphs_use_their_own_faces; P |
| Styled paragraphs (italic and bold) | pass | pass | pass | pass (geometry parity, W) | T:subtitle_and_styled_paragraphs_use_their_own_faces (Noto Sans Italic and Bold faces drawn, paragraph wraps); P checks the font names embedded in the PDF |
| Accented Spanish and Korean | pass | pass | pass | pass (geometry parity, W) | T:spanish_and_korean_render_with_the_right_faces_and_no_missing_glyph; P extracts both lines |
| Chords above syllables | pass | pass | pass | pass (geometry parity, W) | T:chords_sit_over_the_exact_syllable_under_real_shaping, T:chord_names_and_target_characters_match_the_source |
| Five-line staff, filled quarter note, hollow half note | pass | pass | pass | pass (geometry parity, W) | T:the_staff_has_five_lines_and_two_bravura_noteheads_with_stems_at_their_anchors; T:display_density_preserves_the_logical_layout checks the quarter note has more ink than the hollow half note |
| Lines of different widths | pass | pass | pass | pass (geometry parity, W) | T:lines_of_different_widths_cover_their_width_at_every_density (0.5, 1, 2 and 4 unit lines, measured pixel coverage at density 1, 1.5, 2) |
| Rectangles | pass | pass | pass | pass (geometry parity, W) | T:overlapping_translucent_rectangles_blend_to_the_standard_formula, T:painter_records_page_scoped_clip_and_positioned_glyphs |
| Transparency | pass | pass | pass | pass (geometry parity, W) | T:overlapping_translucent_rectangles_blend_to_the_standard_formula (A only, B only and overlap pixels against the source-over formula, tolerance 3 of 255; overlap darker than either) |
| Clipping with a checked boundary | pass | pass | pass | pass (geometry parity, W) | T:the_clip_boundary_is_exact_at_every_density (ink inside, paper two device pixels outside, edge position within 0.6 device pixel at density 1, 1.5, 2), T:nested_chart_composes_transforms_intersects_clips_and_maps_clicks |

## Hosting and PDF

| Roadmap item | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| Drawing area embedded in a host | pass (build and scripted run); pending (hands-on) | pass (build); pending (hands-on) | pass (build and scripted run); pending (hands-on) | pass (scripted browser run); pending (hands-on) | Windows and Linux: winit + softbuffer window "Stavro Graphics M0", software rendering, driven by S in CI. macOS: the AppKit app builds and runs headless in CI (A); a person has not yet used its window since this audit. WinUI and GTK embedding is M11. |
| Basic PDF comparison sheet on each desktop | pass | pass | pass | n/a (PDF is a desktop deliverable) | P in each package step; sheets in [proofs/](../proofs/README.md); T:export_pdf_from_another_directory_passes_the_poppler_validation |
| Downloadable app built by GitHub Actions | pass (zip) | pass (tar.gz, unsigned) | pass (tar.gz with README, binary and fonts) | pass (ZIP) | Run summaries link the app and the PDF as separate artifacts |

## Parity pass condition

"The same fonts, content and page width produce matching line breaks, baselines, chord anchors, notehead positions, stem joins and clip boundaries at 100% and 125%. Changing display density preserves the logical layout. Compare the screen and PDF samples at equivalent scales."

| Check | Windows | macOS | Linux | Web | Evidence and tolerance |
|---|---|---|---|---|---|
| Line breaks, baselines, chord anchors, notehead positions, stem joins and clip rectangles identical at 100% and 125% | pass | pass | pass | pass (W) | T:layout_at_125_percent_matches_100_percent_apart_from_the_transform: the recorded painter operations at 125% equal those at 100% except the one page transform (exact equality, widths 440, 768 and 1000); T:print_sheet_matches_both_screen_states_in_points; T:z_toggles_zoom_with_the_origin_fixed_and_hits_follow |
| Display density 1, 1.5 and 2 preserves the logical layout | pass | pass | pass | pass (W, DPR 1, 1.25, 2) | T:display_density_preserves_the_logical_layout: staff-line centroids and notehead centroids from the raster, scaled back to logical units, agree with density 1 within 0.3 and 0.25 logical units; ink area within 20%. T:device_scale_multiplies_logical_geometry (skia). Real displays at 125% and 150% are pending. |
| Screen sample against PDF sample at the same scale | pass | pass | pass | n/a (no PDF on the web) | T:the_screen_sample_matches_the_pdf_sample_at_the_same_scale: the Letter sheet through the CPU raster surface at 2x and through poppler at 144 dpi, compared on a 6-pixel grid; mean darkness difference of inked cells below 16 of 255 and 99th percentile below 45 (antialiasing differs between rasterisers, geometry must not). The measured values are printed by the test. |
| Selection fade as baseline interaction | pass | pass | pass | pass (W smoke: click, fade settles) | T:clicking_a_real_word_selects_it_with_a_200_ms_fade, T:fade_preserves_page_operations_and_requests_one_last_paint; S replays a click and waits for the fade on Windows, Linux and macOS |

## Verification rules

| Rule | Windows | macOS | Linux | Web | Evidence |
|---|---|---|---|---|---|
| Same revision, fonts, content, logical dimensions, recorded input | pass | pass | pass | pass | One commit; bundled font hashes checked by T:bundled_font_hashes_match_readme (skia); one fixture file; S replays the same scripted input (click on a word, Z, second click, fractional zoom with an anchor) on Windows, Linux and macOS (winit host); the native AppKit app is covered by its headless export and the shared tests. |
| Compare geometry, line breaks, glyph positions, interaction | pass | pass | pass | pass | The tests above |
| Document tolerances | pass | pass | pass | pass (W: max abs diff 0) | This file; every tolerance sits next to its check |
| Frame times and memory measured and printed in CI | pass | pass | pass | pass | S prints min, median and max draw time and resident memory in the run summary ("Window smoke run"); macOS runs the same winit host (`scripts/macos.sh smoke`) in `apple.yml`. Software rendering, 1000×700 window: Linux median 2.28 ms (max 4.06), 35.5 MB; Windows 2.29 ms (max 5.61), 33.7 MB; macOS arm64 runner 4.16 ms (max 42.87, first frames), 100.3 MB. Web (headless Chromium, CPU Skia in wasm, run summary "Browser smoke run"): frame median 17.0 ms at ratio 1 and 26.5 ms at 1.25 (max 28 and 41), wasm heap 23.9 MB, JS heap 22 and 38 MB. |
| No frames requested in 2 idle seconds after the final repaint | pass | pass | pass | pass | S counts frames the app requested after the script; the run fails if any (macOS idle_frames_requested 0). Web: the smoke test counts `requestAnimationFrame` requests and drawn frames over 2 s after settling; both 0, and the run fails otherwise. T:no_frames_are_requested_during_two_idle_seconds_after_the_final_repaint (simulated 60 Hz ticks); T:a_chart_with_no_interaction_requests_no_frames |
| Input latency | pass (CI-measurable part; hands-on pending) | pass (CI-measurable part; hands-on pending) | pass (CI-measurable part; hands-on pending) | pass (CI-measurable part; hands-on pending) | Measured in the scripted runs from the injected input event to the frame being presented: desktop `--smoke` times the portable event handler, redraw decision, CPU raster and the softbuffer `present()` call for 4 events (Linux median 3.37 ms, max 4.51; Windows 5.18, max 5.79; macOS 5.38, max 10.90). Web: Playwright mouse and wheel events, DOM handler to `putImageData` complete, 6 events (median 17.3 ms at ratio 1, 26.6 ms at 1.25). These exclude OS event delivery, compositor and display scan-out. **Hands-on latency on real displays and pointing devices is pending.** The native AppKit app is not separately timed (it uses the same engine; the macOS figure is the winit host). |
| Hands-on checks on real hardware (real 125% and 150% displays, trackpad pinch, Pencil, VoiceOver) | pending | pending | pending | pending | Recorded as pending until a person runs them |
| GitHub Actions builds, tests and publishes downloadable desktop apps | pass | pass | pass | pass | Run links above; proofs/README.md has the commit and checksums |

## Not covered by this milestone

- GPU rendering: software rendering is enough for M0 (M10).
- Native Windows and GTK shells: M11.
- Hands-on checks and end-to-end (scan-out) input latency: pending above, not claimed.
