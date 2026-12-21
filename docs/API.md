## M11.55.W04 · Windows verification approved and integrated

Scott approved W04.06 on Windows. W04.07 passed all 18 platform jobs. The parent merge retains the tested implementation and excludes the temporary validation workflows and review pins. Rally and production dependencies are unchanged.

## M11.55.W04.07 · Six-platform commercial validation passed

[Graphics](https://github.com/scott1717/stavro-graphics/actions/runs/50714104942) · [Verse Core](https://github.com/scott1717/stavro-verse-core/actions/runs/50714983544) · [StavroNative](https://github.com/scott1717/stavro-native/actions/runs/50715170500)

Windows, macOS, Linux, WebAssembly, iOS and Android passed in all three workflows. The review branch built the default configuration without fetching or linking the recorder. Scans checked packaged binaries for diagnostic readers, detailed trace strings and recording UI. The Windows-only diagnostic tool remains opt-in.

The private w0407 packages are for integration only. Verse uses the checked Graphics revision. The host first restored the original pinned dependencies, then checked public headers and web bindings against the review binaries before testing them with unchanged Rally 0.1.0-dev.6. Production pins and release channels remain unchanged.

Mobile checks used the iPad simulator and Android emulator. Physical device review and renderer optimization remain separate.

## M11.55.W04.01–05 · Windows x64

[Recorder](https://github.com/scott1717/stavro-diagnostics/actions/runs/50711201325) · [Graphics](https://github.com/scott1717/stavro-graphics/actions/runs/50711362599) · [Verse](https://github.com/scott1717/stavro-verse-core/actions/runs/50712131965) · [Host](https://github.com/scott1717/stavro-native/actions/runs/50712954368) · [Windows ZIP](https://github.com/scott1717/stavro-native/actions/runs/50712954368/artifacts/17400634022)

Graphics and Verse link the same pinned development archive inside independent DLLs. Commercial configurations build without it and retain 72 and 13 production exports respectively. Only development variants add a v1 reader. The host owns recording controls and file output. The app slot optionally supplies a reader. New producers must require no changes to the recorder, generic collector or diagnostics menu.

Windows Actions passed contract, commercial exclusion, synthetic app, switching and real recording checks. The host also passed with [prior v1 binaries](https://github.com/scott1717/stavro-native/actions/runs/50711588908). Verified ZIP sha256:dda1159b7352ebc4a585f9687805a1ecd3a8cceaa81670c7e3e984bb30de2024. Rally matched W03 byte for byte. No renderer optimization or commercial release.

## M11.55.W02–W03 · Windows diagnostics

Only the diagnostics feature exports the v1 pull interface in the separate diagnostic header. The Windows host defines STAVRO_DIAGNOSTICS for the recorder build. Both libraries start disabled and hold a 32 KiB queue on the owner thread. Op 0 returns version 1, op 1 toggles recording, op 2 assigns a frame, op 3 drains up to eight UTF-8 bytes packed little-endian with zero padding, op 4 clears and op 5 returns dropped lines. No user callbacks or foreign memory. Only the host saves files. Device callbacks on other threads may lack owner-thread trace context. A CPU path can still use DX12 presentation. Detailed Graphics timing fields 17–21 are unavailable and read zero in commercial builds. The asynchronous GPU sample can lag the current frame.

# Painter quick start · 0.1.0-dev.1.95

ABI 1 remains additive. M0–M9 callers can continue using their existing entry points and command batches. For new views, use a single Painter per pass. Require this package or a compatible successor before importing its new symbols. The C header, C++ header, Swift binding and JS module with TypeScript declarations ship beside the binary. The package checks the M9 declaration prefixes against commit 68e6fd96. Breaking signature, layout, ownership or semantic changes require a new ABI, side-by-side migration instructions and old-consumer tests before release.

## Drawing a view

| Purpose | C | C++ | Swift | TypeScript |
|---|---|---|---|---|
| Own a context | sg_create(1) | stavro::Context | GraphicsContext() | loadGraphics then sg_create(1) |
| Start a surface | sg_begin | stavro::Painter | Painter | new Painter |
| Solid color | SGBrush | Brush | Brush | Brush |
| Fill rectangle | sg_rect | rect | rect | rect |
| Path | sg_move_to, sg_line_to, sg_cubic_to | moveTo, lineTo, cubicTo | moveTo, lineTo, cubicTo | moveTo, lineTo, cubicTo |
| Paint path | sg_stroke | stroke | stroke | stroke |
| Shaped text | sg_draw_text + SGStyle | text + TextStyle | text + TextStyle | text + TextStyle |
| Render | sg_finish | finish | finish | finish |
| Abandon | sg_cancel | destructor | deinit | cancel in finally |

Create and use each context on one thread. Register a trusted font once with sg_register_font (C, C++, Swift) or registerFont (JS), passing caller-owned bytes. Check for zero in native code. Keep the context alive through the pass. Avoid mixing raw input/render calls or overlapping painters on a context. C++ borrows the context. Swift retains it. C and JS owners cancel pending work and destroy the context exactly once using sg_destroy. Stop timers and detach callbacks first. A host may draw on every tick or wake only on input, invalidation or animation deadlines. It owns hit testing, the clock, presentation and file writes. The SDK neither waits for input nor schedules a frame.

Use integer surface dimensions 1–4096. Coordinates start at the upper left with y down. Supply finite drawing units within ±8192, rounded to 1/64. One unit is one pixel in RGBA and PNG, one point on the required 612 × 792 Letter PDF. Double the coordinates, sizes and surface dimensions for a 144 dpi Letter PNG. Brush colors are 0xRRGGBBAA. Start a path with moveTo, add lines or cubic curves (two controls then endpoint), then stroke with positive width and solid brush, round caps and joins. End the path before rectangles, text or finish. Each text call shapes one UTF-8 run at a left origin and baseline, 1–256 unit em size. Supply separate styles per run. Use the paragraph interface below for cross-run shaping, wrapping and caret placement.

C takes a context first. sg_rect and sg_stroke take the brush rgba field last. sg_draw_text accepts x, baseline, style and a NUL-terminated UTF-8 string. It uploads the bytes and calls sg_label with x, baseline, font, em size and color. sg_upload copies external data to sg_input. No retained caller pointers. Use SG_RGBA, SG_PDF or SG_PNG at finish. Copy sg_output and sg_length before another render or destruction. Other bindings return owned bytes. C returns zero on success, −1 for invalid context or thread, −2 for invalid state, size, input or capacity, −3 for font errors and −4 for missing glyphs. Other painters throw. A rejected edit leaves the pass intact. Finish consumes it even on validation failure. Reuse the context for a new pass. The existing 8192-command limit applies after expansion. Detailed renderer limits follow.

## ABI 1 inventory

M0 uses sg_abi, sg_version, sg_commit, sg_create, sg_destroy, sg_input, sg_font, sg_advance, sg_render, sg_output and sg_length. M1 adds ink commands. M2 adds sg_animate and M3 sg_view. M4 and M5 add vector, layer and image commands. M5.5 keeps scheduling in hosts. M6 adds sg_node, M7 textured triangles, M8 sg_text and shaped glyphs, M9 RGB images and PNG. M9.5 adds the nine exported drawing functions described above. C helpers sg_register_font, sg_upload and sg_draw_text are inline. All earlier opcodes retain their original units and semantics.

# Candidate interface 1

Use one context per host and share the opaque integer ID with the Lab core on the creating thread. Match sg_abi, sg_version and sg_commit before drawing. The identity strings are immutable, NUL terminated and valid while loaded. sg_create(1) returns a nonzero ID. Destroy exactly once. No callbacks or retained user pointers. Stop scheduling on teardown. Drop a pending batch to cancel before rendering.

sg_input(id,n) reserves n writable bytes, maximum 32 MiB. Check for null, fill exactly those bytes and relinquish the pointer before any further SDK call. Call sg_font to copy the supplied TTF or OTF and get its context-local nonzero ID. Zero means invalid font, invalid context or exhausted capacity. sg_advance takes a Unicode scalar and em size and returns horizontal advance in 64ths of a point. Negative means invalid handle or font input. Simple scalar placement only. Use the paragraph interface for complex shaping.

Upload up to 8192 commands as little-endian groups of eight 32-bit words. Coordinates are signed. Sizes are unsigned. All dimensions except destination dimensions are expressed in 64ths of a point, with positive y down. RGBA uses red in the high byte. Each batch starts on opaque white.

| Operation | Words |
|---|---|
| Fill rectangle or axis-aligned rule | 1, x, y, width, height, RGBA, 0, 0 |
| Replace clip | 2, x, y, width, height, 0, 0, 0 |
| Glyph | 3, x, baseline, em size, font ID, RGBA, Unicode scalar, 0 |

Call sg_render(id,width,height,format) once per pass. Format 0 returns tightly packed RGBA8 in row order up to 4096 by 4096. Format 1 requires 612 by 792 and returns a one-page vector PDF. The host chooses the destination. The Painter borrow ends before finalization. Return 0 is success, −1 invalid or foreign-thread context, −2 invalid command or dimensions, −3 invalid font and −4 missing glyph. Output is read-only for sg_length bytes until another render or destruction. No SDK memory is freed by the caller. Copy browser views immediately and reacquire memory.buffer after calls that can allocate. Only use trusted bundled fonts and commands.

### Round segments · 0.1.0-dev.0.2 and later

Operation 4 accepts [4, x0, y0, x1, y1, RGBA, diameter, 0]. Signed endpoints are in 64ths of a point, each within ±8192 points. Limit each axis delta to 2048 points and diameter to 1–8192 units. Equal endpoints draw a dot. Each segment is a separate source-over fill with round caps in both destinations. Clip applies as usual. Check the pinned version before use. Older ABI 1 releases reject this additive command.

### Continuous coverage · 0.1.0-dev.0.3 and later

Operation 5 continues an immediately preceding 4 or 5. It uses the same fields and limits as 4. Its start must equal the preceding endpoint and its RGBA must be identical. A misplaced or disconnected continuation returns Invalid. A new 4 always begins a separate paint, even for an identical color and coordinate. This preserves existing batches.

A run of 4 followed by zero or more 5 commands is one paint. The raster path takes the maximum per-pixel coverage of its capsules before applying opacity. Letter uses one nonzero fill of the consistently wound contours. Clip, color and opacity apply to the whole run. Use a fresh 4 after lifting a pointer.

### Scalar animation · 0.1.0-dev.1.0

ABI 1 adds sg_animate(id, channel, op, ms, value, duration, curve) returning a double. Each context owns 16 independent scalar tracks numbered 0–15. Supply a monotonic millisecond clock modulo 2³² with less than 2³¹ ms between samples. Stale timestamps clamp to the last time. Each call advances that track, except reset. Hosts decide when to repaint. Sample before drawing, including the frame where the last move completes.

| op | Effect and return |
|---|---|
| 0 | Sample settled value plus every eased relative contribution |
| 1 | Reset value and clock, clear pending moves and notifications |
| 2 | Add a relative move, returning the current sample |
| 3 | Redirect from the current sample to an absolute target |
| 4 | Reverse from the current sample to the previous origin |
| 5 | Cancel outstanding moves and freeze at the current value |
| 6 | Count active contributions |
| 7 | Drain number of completed contributions exactly once |
| 8 | Inspect active storage capacity in elements |

Moves take 1–600000 ms. Curve 0 is linear, 1 smoothstep and 2 cubic ease-out. The origin is the start of the current uninterrupted additive group or latest redirect. Replacement and cancellation do not complete interrupted moves. Finished moves fold into settled state. Storage is released when empty. Notifications saturate at UINT32_MAX. Errors return NaN for an invalid context, channel, operation, move parameters, nonfinite value, absolute input above 10¹² or exceeding 4096 concurrent moves per track. Use zero for unused arguments.

### Optional viewport · 0.1.0-dev.1.1

sg_view(id, op, ms, x, y, k, duration, curve) maintains a uniform document-to-view transform per context. Defaults are zero except k=1. Use the same monotonic clock and curves as sg_animate. Duration zero is immediate. Nonzero durations up to 600000 ms ease the relative transform from identity. Sample the transform once per frame and apply view = scale × document + translation. Input coordinates and translations are logical points.

| Operation | Meaning |
|---|---|
| 0, 1, 2 | Read translation X, translation Y or scale |
| 3 | Absolute destination x, y, k from the current transform. Zero duration also resets the clock |
| 4 | Relative zoom by k at view point x, y |
| 5 | Add x, y pan in view coordinates. Scroll by negating the scroll delta |
| 6 | Count retained operations, zero at rest |
| 7 | Freeze and discard remaining motion |
| 8, 9 | Map x or y back to document space |
| 10 | Read the composed destination scale |

Mutations return sampled scale. Zoom factors multiply. Each relative operation acts on the result of its predecessors. Only completed prefixes settle. The portable Viewport also exposes pan_easy, scroll_easy and zoom_easy. Invalid inputs return NaN. Use finite coordinates up to ±10⁹, positive factors, destination scales 1/16 through 32 and at most 8192 retained operations.

### Vector scopes · 0.1.0-dev.1.2

Use sg_render with ABI 1. Each command has an opcode, six data words and a final zero. Unused data words must be zero. Coordinates and lengths are signed 64ths of a point. Colors are RGBA as before.

| Op | Data in order |
|---|---|
|10|Save, translate by x,y and concatenate similarity matrix [a −b / b a]. Send x,y,a,b with signed 16.16 coefficients. Identity uses 65536,0.|
|11|Restore clip and transform. Balance all scopes.|
|12|Intersect with x,y,width,height under positive axis-aligned scale. Rotate inside that clip.|
|13,14|Move or line to x,y|
|15|Cubic to x3,y3 via x1,y1 and x2,y2. Send all six in that order starting with x1.|
|16|Close contour|
|17|Fill and consume. Rule in word 1 (0 winding, 1 even-odd), color in word 5.|
|18|Stroke and consume. Width, cap (butt/round/square 0–2), join (miter/round/bevel 0–2), dash on, color, dash off. Zero pair is solid. Miter limit 4.|
|19|New ellipse arc at cx,cy,rx,ry,start,sweep. Angles in 64ths of a degree clockwise, full turn closes.|
|20|New closed rectangle x,y,width,height,radius|
|21|Linear gradient x1,y1,x2,y2,end color. Next fill supplies start color with equal opacity.|

Start each vector block with 10. Complete the paint before changing scope. Nest to 32 levels, combined scale 0.01–128. Use positive dimensions up to 8192 points, strokes up to 128 points and moderate dash counts. Complex geometry is bounded. Curves flatten in device space for both destinations. The contour stage precedes coverage and can accommodate later deformation. See Textured triangles below for the M7 raster mesh interface.

### Images and offscreen surfaces · 0.1.0-dev.1.3

ABI 1 extends sg_render format 0. The following commands use integer pixels in the destination or source Surface. Signed destination origins allow partial visibility. Use slot IDs 1–16 in the creating context. Slots persist across frames. A bad batch leaves all previous resources intact. Release with 34 or destroy the context.

| Operation | Words |
|---|---|
| Upload | 30, slot, width, height, 0, 0, 0, 0 followed by row-major straight RGBA words, red high, zero pad to groups of eight |
| Render a View | 31, slot, width, height, number of following commands, clear (0 white or 1 transparent), 0, 0 |
| Crop next composite | 32, left, top, width, height, 0, 0, 0 |
| Composite | 33, slot, x, y, width, height, opacity 0–255, rounded mask radius |
| Release | 34, slot, 0, 0, 0, 0, 0, 0 |
| Soft black shadow | 35, edge spread 0–128, x, y, width, height, opacity 0–255, corner radius |

The offscreen pass has a fresh clip and can sample previous immutable slots. It cannot mutate slots. Its count includes all words grouped as eight-word commands. The normal 8192-command batch limit applies. Source extents are 1–4096 each, subject to a combined 64 MiB pixel limit. Destination dimensions are 1–8192. Radius cannot exceed half the smaller dimension. Crop must be inside the image. Sampling uses bilinear interpolation of premultiplied colors with edge clamping and source-over blending. No host readback is needed to move a cached Surface. PDF image commands are deferred to M9.

### Fractional positioning · 0.1.0-dev.1.4

ABI 1 adds command 36 for image composition and 37 for shadows. They match 33 and 35 respectively except that x and y are signed 64ths of a destination pixel. Width, height, corner radius and shadow spread remain in pixels. Command 32 may precede 36. Round only after converting to the destination density. Bilinear sampling and edge coverage preserve fractional movement. Use zero fractional bits to compare against legacy integer placements.

### Nested views · 0.1.0-dev.1.5

ABI 1 adds sg_node(ctx, op, id, arg, x, y, width, height, scale). Supply zeros for unused fields. IDs 1–16 belong to the context. Higher IDs are painted last by the consumer and hit first. ID 0 denotes the unbounded root or no target. Use finite inputs up to ±1 million. Invalid requests return NaN.

| Op | Result |
|---|---|
| 0 | Reset tree and input state |
| 1 | Define or update id. Parent arg must already exist and have a smaller ID, or be 0. Supply translation in parent coordinates, positive local dimensions and uniform scale 0.01–100. Combined scales must stay in 0.001–1024. Returns id. |
| 2 | Topmost hit at world x,y inside all half-open ancestor clips |
| 3 | Press at world x,y. Set focus and capture the hit for pointer arg. A second press during capture returns 0. |
| 4 | Captured target for pointer arg, including outside all clips |
| 5,6 | Release or cancel pointer arg and return former target. A different pointer returns 0 and leaves capture intact. |
| 7,8,9 | Set focus to id when uncaptured, read focus, or read captured target |
| 10,11 | Convert world x or y to id-local coordinates, including points outside the clip |
| 12–14 | World origin x, y and effective scale |
| 15–18 | Intersected world clip left, top, right, bottom. Empty if either maximum is at or below its minimum. |
| 19–21 | Invalidate id, read dirty flag, acknowledge completed redraw. Return resulting flag. |

New or resized nodes are dirty. Repositioning or scaling leaves cached content intact. The caller owns content resolution, draws in ID order, applies the returned clip and acknowledges only successful passes. One pointer is captured per tree. The host forwards cancellation or loss of capture and schedules redraws. No callbacks, threads or event loop are installed.

### Textured triangles · 0.1.0-dev.1.6

ABI 1 extends raster batches with `[38, slot, triangle_count, 0, 0, 0, 0, 0]`. Follow with three vertex records per triangle in paint order. Each record is `[x, y, u, v, light, opacity, 0, 0]`. Destination positions are signed 1/64 pixel values within ±8192 pixels. Source coordinates in 1/64 pixel range from zero to the full slot extents inclusive. Texture edges clamp. Light modulates RGB and opacity scales premultiplied RGBA, both from 0 to 255 with 255 neutral.

Either winding works. Zero-area triangles do nothing. Shared edges use a half-open pixel-center rule. Attributes interpolate affinely, with bilinear texture filtering and source-over compositing inside the active clip. Up to 2730 triangles per command, subject to the existing batch size and 32 million covered mesh samples per render including child passes. Invalid batches roll back slot changes. The caller supplies geometry, shading, orientation and order.

### Paragraphs · 0.1.0-dev.1.7

ABI 1 adds sg_text(context, op, a, b, c, d). One transient paragraph per owner-thread context. The application owns source, edits, selection and undo. Pass zero in unused fields. Positions use signed 1/64 point units, text offsets count Unicode scalars, indices are zero based. Invalid context returns -1. Invalid requests return -2. Read color as unsigned bits.

| Op | Input | Result |
|---|---|---|
| 0 | — | Reset, returns 0 |
| 1 | scalar, preferred font, size, RGBA | Append, returns 0 and invalidates layout |
| 2 | width | Shape and wrap, returns cell count |
| 3 | — | Glyph count |
| 4 | visual cell, field | Fields 0–7 are start, exclusive end, left, advance, line, RTL flag, resolved font and cluster ID |
| 5 | glyph, field | Fields 0–7 are font, glyph ID, x, baseline offset down, size, RGBA, line and cluster start |
| 6 | line, signed x, preferred visual side | Nearest stop. At a tie prefer 0 for a left edge or 1 for a right edge |
| 7 | scalar boundary, logical affinity | Stop for the following grapheme (0) or preceding grapheme (1). An unavailable affinity returns -2 |

Stop = 2 × visual cell + visual side. XOR side with the RTL flag for logical affinity. At line wraps and direction changes preserve affinity along with the logical offset. Adjacent cells may share a screen position. For selection intersect logical ranges with cells and paint each visible interval. The caller supplies line baselines. Draw the returned glyphs using command [6, x, y, size, font, RGBA, glyph ID, 0] with the same font and a common display transform.

One paragraph, 1–4096 non-control scalars, size 1–256 points, width 1–8192 points. Use the first scalar style of each extended grapheme. Missing coverage tries registered faces in order for the entire grapheme. Unsupported input fails. OpenType shaping uses Rustybuzz on same-style directional runs within words. Whitespace provides preferred breaks, otherwise wrap between clusters. A ligature shares its advance evenly among graphemes. Combining marks have no separate caret. This initial contract covers positive-advance outline text and space-delimited wrapping. It does not implement general Unicode line breaking, vertical text, emoji sequences or a rich-text editor.

From 0.1.0-dev.1.8 the paragraph shaper and glyph-ID command 6 both select weight 400 on variable faces with a wght axis. Scalar command 3 and sg_advance keep the original face defaults for compatibility.

### Print surfaces · 0.1.0-dev.1.9

ABI 1 adds sg_render format 2 for PNG. It encodes the same opaque RGBA pixel buffer as format 0 at 144 pixels per inch (5669 pixels per metre). Supply pixel dimensions and scaled commands. A US Letter page uses 1224 × 1584 pixels. Format 1 remains a vector Letter PDF in 612 × 792 points. Read the resulting bytes with sg_output and sg_length before another SDK call.

Use [39, x, y, width, height, columns, rows, 0] for an inline opaque bitmap in all three formats. Positions are signed integer destination units within ±8192. Extents are positive integer points in PDF and pixels in raster output. Dimensions are each at most 8192. Follow with columns × rows RGBA words (red high, alpha 255, row-major from top left, at most 65528 pixels) padded with zeros to groups of eight. Existing batch limits apply. Sampling uses nearest pixel centers. PDF stores just this image as inline RGB data. Other primitives, glyph outlines and translucent vector paths retain their geometry.

## M10.5 optional compositor · ABI 1

A new context defaults to portable CPU rendering. On its owner thread outside a pass, call `sg_renderer(id,mode)` with 0 to release acceleration and force CPU, 1 to request automatic hardware selection, 2 to permit unverified or software GL for diagnostics, or 3 for desktop Skia raster diagnostics. Selection resets frame telemetry. The return value describes the selected backend. Zero means CPU fallback, 1 means a recognized GPU driver, 2 means software or unverified GL and 3 means Skia raster on CPU. Invalid context returns -1 and invalid mode or open pass returns -2. A renderer string is a heuristic, never hardware certification.

`sg_acceleration(id)` reports the backend used for eligible batches after successful RGBA rendering, using the same codes. CPU-only frames, PDF and PNG report zero. Query `sg_adapter(id)` for the borrowed NUL-terminated driver label. Copy immediately, before reselection or destruction. Invalid handles return -1 and null respectively. Selection does not affect slot contents. Retry selection after loss. Hosts own timers, input and presentation.

Desktop uses private offscreen OpenGL contexts and Skia. Linux requires GLX for acceleration. Browser clients may opt into `loadAccelerated()` with compositor.wasm alongside stavro.js. Plain loadGraphics and standalone stavro.wasm remain import-free at the Wasm boundary. WebGL2 handles the equivalent batches. Modes 1 and 2 can fall back to CPU when GL cannot initialize. A successful batch composites full-source opaque scaling or textured mesh triangles. The remaining operations run on CPU. There is one synchronous RGBA readback per batch group for the existing host surface contract. Allow small filtering and triangle edge differences. Use mode 0 for deterministic comparisons.

## M10.6 experimental retained frame · ABI 1

On the context owner thread, outside a Painter pass, call sg_surface_target(id,mode,w,h). Use a dedicated current desktop GL context with RGBA8 framebuffer zero, 8 stencil bits and no MSAA for mode 2. On web supply a dedicated canvas of that pixel size to loadAccelerated(canvas), one attached context per instance. GL may be software. Mode 3 is native offscreen Skia raster for diagnostics. Dimensions must be 1–8192 with at most 16,777,216 pixels. Valid reattachment drops the previous frame and resets counters. Detach with mode 0 before resizing, switching contexts or destroying the destination.

Render an opaque format 0 frame via sg_finish or sg_render. Use CPU mode for preparation to avoid hybrid readbacks. sg_surface_store(id) copies that output into a single retained slot, replacing its previous contents. Call sg_surface_draw(id,x,y,w,h) repeatedly to clear white and draw with linear filtering at top-left pixel coordinates (±32768, dimensions 1–32768). The host owns scheduling and swap. No SDK readback occurs in draw. Only use sg_surface_capture(id) before swap for diagnostics. It writes RGBA to sg_output and invalidates the store source. Existing renderer statistics describe preparation only.

sg_surface_stat(id,key) returns mode, stores, submitted draws, explicit captures, replacements and logical source bytes stored for keys 0–5 respectively (saturating, zero if unavailable). These do not measure driver traffic. Return codes for operations are 0 success, -1 invalid owner or context, -2 invalid input or state and -5 unavailable or lost target. On -5 resume ordinary CPU rendering and reattach and store a fresh frame after recovery. Keep the same GL context current through detach. Never share its state with other renderers.

## M10.6.02 · Opaque retained layers

Each target retains up to eight keyed format 0 images. The legacy store and draw use key zero. Any uint32 key is valid. sg_surface_put(id,key) stores the current opaque output, replacing only that key. sg_surface_forget(id,key) releases one layer. Both invalidate the composed result. Rebuild it by calling sg_surface_blit(id,key,x,y,width,height,1) for a white clear and base, then blit additional layers with clear 0 before presenting. The last drawn layer covers its rectangle. Coordinates, linear sampling and destination clipping follow sg_surface_draw. Start every new frame with a clear, including after swap. Missing keys, invalid clear flags, open passes, oversized stores and overlays without a base return -2 without eviction.

sg_surface_budget(id,bytes) sets the logical RGBA source budget from 4 to 67,108,864 bytes (default maximum). Lowering it immediately drops least recently used layers until the set fits. Both successful put and blit mark a key most recent. Replacing a key releases its previous bytes before checking space for the new image. sg_surface_stat keys 6 through 10 report current logical bytes, layer count, capacity evictions, explicit removals and budget. These limits exclude the destination, temporary allocations, driver caches and in-flight work. Detach or device loss releases the entire set. Reattach starts with defaults. No layer handles or device pointers cross this API.

## M10.6.03 · Native raster presentation

After drawing to a native raster target (mode 3), sg_surface_pixels(id) borrows the tightly packed top-down opaque RGBA8 image at the attached target dimensions. Read synchronously on the owner thread before any further operation on that context. Never free or mutate the pointer. Copy if the host presentation API retains its input. Returns null for GL, invalid handles, a different thread, an open pass or no valid draw. This call neither copies nor captures pixels. For GL, swap the host buffers directly. On loss, detach and rebuild the retained sources on a new destination. The host owns the window, context binding, swap and scheduling.

## M10.7 · Native GPU destinations

Only trusted platform UI adapters include stavro_native.h. The portable header, drawing core and browser ABI require no native handles. Call sg_native_target(id,mode,width,height,display,window) on the UI thread with a dedicated live destination and physical pixel dimensions. Pass mode 4 and (0, HWND) on Windows, mode 5 and (0, NSView pointer) on macOS or mode 6 and (Xlib Display pointer, Window ID) on Linux. Never pass user-supplied integers. A foreign lifetime cannot be validated by the SDK. Detach before changing or destroying the underlying objects. On macOS use the main thread.

Selection requests only the specified graphics API. A software adapter can be returned. sg_native_kind reports 0 unavailable, 1 discrete, 2 integrated, 3 virtual, 4 CPU or 5 other as classified by the driver. Copy the borrowed NUL-terminated sg_native_adapter name before further context calls. sg_surface_stat key 0 reports the API. Runtime hardware verification requires independent device evidence.

Prepare sources using the existing format 0 interface, store them and blit with a clear on the first draw, then call sg_native_present once from the host. Repeated presentation without drawing returns -2. No automatic frame loop, input handling or readback. The optional diagnostic sg_surface_capture requires a copyable swap chain and must precede presentation. sg_surface_pixels always returns null for native GPU destinations. Reattach after resize and repopulate the cache. Invalid mode, null window or invalid dimensions return -2. Unavailable devices, loss or acquisition failure return -5. Detach via sg_surface_target(id,0,0,0) and rebuild on CPU mode 3 or another supported target. Never rely on retained resources surviving a device change.

## M10.8 · Browser presentation

Call await loadPresentation({webgpu,webgl2,cpu}) with three distinct, dedicated HTML canvases. Its sdk is the same ABI 1 compositor used for the host and demo core. Optional second argument auto or webgpu tries WebGPU first, webgl2 starts at WebGL2, and cpu selects the Canvas 2D fallback. The SDK allocates device resources, applies the existing Wasm layer and byte limits and selects the next available path. Backend names describe API use only. Browser drivers may emulate devices.

Use sg_surface_target(id,2,width,height) to attach one target per instance. Read presentation.backend and presentation.adapter after attachment. Mode 2 here denotes a browser destination. Mount presentation.canvas from the host. Store opaque sources and issue a clear draw followed by any overlays in one animation callback. For WebGPU, start each frame with a clear because the browser rotates presentation textures. Diagnostic sg_surface_capture must run in the same task as the draw. It incurs a synchronous copy. Normal presentation never requests one.

On resize detach with mode 0, reattach and restore sources. After device loss, onloss signals the host to do the same. Also handle a synchronous -5 by rebuilding. Failed devices are skipped for the rest of this session. The host owns callbacks, scheduling, source replay and DOM placement. Destroy SDK contexts before calling presentation.dispose(). Keep loadGraphics and loadAccelerated for existing import-free and WebGL2 consumers.

## M10.96.01 · Regional rendering, ABI 1

Use the packaged header with SDK 0.1.0-dev.1.113 or later. No callbacks or host pointers are required. Existing full render paths keep their formats. The optional C++ ViewDamage helper accepts a Context and a defined node ID. In C, Swift and JS use sg_node with the operations below. Call invalidate() for all content, or invalidate(x,y,width,height) for a local rectangle.

| Operation | Meaning |
|---|---|
| 1 | Define or update. Queue both old and new clipped bounds. Moving changes composition while preserving the content dirty flag. Resize also marks content dirty. |
| 19, 20, 21 | Invalidate whole content, query dirty, acknowledge a successful content rebuild. Acknowledgement does not erase pending screen damage. |
| 22 | Invalidate local x, y, w, h. Positive extents. Transforms to world space, intersects ancestor clips and marks the content dirty. |
| 23, 24 | Set hidden from arg 1 or 0, or remove the subtree with arg 0. Hiding or removing cancels focus and capture in that subtree. |
| 25, 26 | Force full repaint or set an effect outset with arg 0–4096 local units. Allow for shadows and strokes. Effect-bearing nodes use their expanded bounds on local edits. |
| 27, 28 | Read pixel area and count from the last successful regional pass. |
| 29–32 | Read pixel left, top, right or bottom of rectangle arg. Right and bottom are exclusive. Invalid index returns NaN. |
| 33, 34 | Invalidate a world rectangle independent of any node, or check for pending damage. |

Use format 96 at 1× or 97 at 2× in sg_render or sg_finish. Submit a complete scene in backing pixels, including background and intersecting content in stacking order. Use node geometry and clips, omit hidden or removed content, and invalidate any independent changes such as a status strip. Damage describes where to recompose, not which commands to issue. Invalidate before rendering. Retain the same context and surface dimensions. First frame, density or size changes, intervening nonregional output and failed raster passes require full restoration. An idle pass reuses the previous image. The host should skip the pass altogether when nothing changes.

The SDK clears each damaged region and replays the scene within an immutable outer clip. Child textures use their own local coordinates. Unchanged cached layers can be translated or uniformly scaled without rebuilding content. Use the previous layer resolution until a sharper result is required. A dirty child may still require rebuilding its own layer. Preserve the layer budget and provide effect padding within the ancestor clip. Overlaps merge, nearby rectangles merge when added area is at most 25%, and more than 16 final regions, 60% coverage or pending-list overflow trigger full repaint.

### Retained texture updates

Use sg_surface_update(id,key,highlight) in place of sg_surface_put for the changing opaque image, then blit and present normally. Use highlight 0 normally or 1 for a pink outline on the presentation copy. Outlines are restored on the next update. A destination keeps one extra comparison image outside the texture budget, bounded to 64 MiB. Switching keys, losing the target, eviction or size changes require an initial full store. Otherwise the SDK compares rows and 32-pixel runs, merges damage, and skips identical uploads. Desktop native and browser paths can patch a texture. Older desktop raster and GL targets store a whole changed layer. Return codes match put. On device failure reattach or present the completed CPU image. This API never owns a display loop.

Read sg_surface_stat after an update. Key 11 gives bytes written, 12 rectangle count, 13 cumulative identical skips and 14 cumulative bytes avoided against full stores. Counters saturate at uint32 maximum. Key 5 counts logical source bytes submitted. These do not measure physical driver traffic. Swapping still requires a complete destination composite. The host controls timing, attach, detach and presentation.

## M10.97.01 · Painter contours, ABI 1, package 0.1.0-dev.1.114

Start or append a contour with moveTo, roundedRect(x,y,width,height,radius), ellipse(cx,cy,rx,ry) or arc(cx,cy,rx,ry,start,sweep). These accumulate geometry. Use closePath() to return to the current contour origin. Either stroke or fill consumes the whole path. Finish or draw unrelated content only after consuming it. Existing rect paints immediately.

Use positive dimensions and radii for ellipses. A rounded rectangle accepts a radius from zero through half the shorter side. Angles are clockwise degrees at 1/64 precision, starting at the right. A signed nonzero sweep up to one turn is supported. A full turn closes automatically. Invalid edits return an error without discarding earlier geometry.

C++ example for a cutout, with an active Painter p and Brush accent

```cpp
p.roundedRect(10,10,100,60,8);
p.ellipse(40,40,12,12);
p.fill(accent,stavro::FillRule::EvenOdd);
```

The default fill uses nonzero winding. Swift accepts .evenOdd and TypeScript accepts "evenOdd" as the second argument. C uses sg_rounded_rect, sg_arc (0,360 for ellipse), sg_close_path and sg_fill(context,rgba,rule), where 0 selects winding and 1 selects even-odd. Use matching headers and binaries. Earlier ABI 1 binaries lack these new symbols.

## M10.97.02–07 · High-level consumer guide, package 0.1.0-dev.1.115

Use matching compiled binaries and bindings. ABI 1 remains additive. The native C entry points are declared in stavro.h. For typed calls use C++17 stavro.hpp, Swift Stavro.swift with StavroC, or the web module with stavro.d.ts. Create a C++ Scene from a live Context, use GraphicsContext directly in Swift, or create a JavaScript Scene(sdk,id). Multiple facades for a context share its state. Keep it alive on its owning thread. Use one Painter per pass. The host supplies frame times, input, the destination and scheduling.

### .02 Vector state

```cpp
p.pushTransform(12,10,1,0); // translation, uniform scale, clockwise degrees
p.clipRect(0,0,64,32);
p.roundedRect(0,0,80,30,4);
p.savePath(1);
p.linearFill(0,0,64,0,0x007770ff,0x99bbffff);
p.usePath(1);
p.pen(2,0x224466ff,stavro::LineCap::Round,stavro::LineJoin::Bevel,5,2);
p.popTransform();
```

Each push saves the current vector state. Balance up to 31 pushes and clip before rotating. Use setClip outside a transform to replace the pass clip for all drawing, intersected with the immutable regional limit. Vector scopes accept paths and rect. Pop before drawing text, ink, textures or opening a layer. Keys 1–16 save current local path geometry until finish or cancel. Reuse under any transform in that pass. Gradient endpoints must differ and colors must have equal alpha. Dash and gap are both positive or both zero. Every path requires a consuming paint. Failures during final validation consume the pass. Correct the input and start a fresh pass.

### .03 Images, surfaces and retention

Use imageRgba(slot,w,h,bytes) for tightly packed straight RGBA or beginLayer(slot,w,h,transparent), ordinary drawing, endLayer(). Offscreen passes cannot nest or change resources. Slots 1–16 persist on successful renders. drawLayer(slot,x,y,w,h,alpha,radius) supports fractional origins. cropLayer adds left, top, source width and height after slot. shadow(spread,x,y,w,h,alpha,radius) paints a soft black shadow. releaseLayer(slot) drops a slot. For print use bitmap(x,y,w,h,columns,rows,bytes) with opaque RGBA. Layer commands and meshes require raster output. Inline uploads allow 65528 pixels subject to the total 8192-command limit, including one record per eight pixels. C uploads bytes with sg_upload before sg_image_rgba, sg_bitmap or sg_append_run.

After a host destination is attached and a full RGBA pass has finished, Scene budgetLayer, putLayer, updateLayer, blitLayer and forgetLayer manage the separate retained destination cache. Use clear on the first blit and present from the host. Keep native destination creation and device recovery outside Painter.

### .04 Application-authored meshes

```cpp
p.triangle(1,{10,10,0,0},{90,10+lift,80,0},{10,40,0,30});
```

Each Vertex carries destination x,y, source u,v in pixels, light and opacity (0–255, neutral 255). Submit triangles in order. Use identical coordinates on shared edges. Each triangle uses four command records. Use a 3-vertex call repeatedly for an arbitrary mesh. The application computes lift, handles gestures and chooses a surface. The SDK validates and samples it. No application callback, executable shader, backend object or internal pointer enters the engine.

### .05 Ink and text

ink(x,y,x2,y2,diameter,rgba) starts a stroke. Follow immediately with inkTo(x,y,diameter) per additional segment to share coverage. For paragraphs call resetLayout(), appendRun(font,size,rgba,text) per style and wrap(width) to get the visual cell count. Query cellStart/End, cellLine, cellLeft64 and cellAdvance64 (divide lengths by 64), cellRTL, cellCluster and cellFont. hitText(line,x,preferRight) and caret(boundary,preceding) use the stop semantics above. Draw with drawLayout(x,baseline,lineSpacing), or use glyphCount, glyphX/Y (point offsets), glyphLine, glyphCluster and drawGlyph(index,x,baseline) for custom positioning. advance64 accepts font, scalar and size in 64ths. One paragraph per context. Copy application edits and selection separately.

### .06 Host-driven updates

Use resetTrack(track,ms,value), moveBy or redirect(track,ms,value,duration,curve), sample(track,ms), reverse, stop, activeMoves and takeCompletions. Curves are Linear, Smooth and EaseOut. Use setViewport, panBy, zoomAt, viewX/Y, viewScale and documentX/Y for camera motion. Methods use the units and limits in the corresponding ABI sections.

Use defineView(node,parent,x,y,width,height,scale), hitView, press, captured, releasePointer, cancelPointer, focus, localX/Y, worldX/Y, worldScale and clipLeft/Top/Right/Bottom for a nested tree. Moving a view queues old and new bounds. Use invalidateRect for local content, effectOutset for spill, hideView/removeView for visibility and damageRect for external changes. For partial rendering finish a complete scene with SG_REGIONAL or SG_REGIONAL_2X (Swift .regional or .regional2x, web "regional" or "regional2x"). Read damageArea, damageCount and damageLeft/Top/Right/Bottom after success. Acknowledge rebuilt content separately. Full output is still copied by finish. Do not assume partial presentation or GPU acceleration.

### .07 Coverage and limits

The Lab package examples exercise the public surface independently. Existing Lab internals remain regression references. This is a capability audit, not a full application rewrite. See the Lab coverage ledger for the tested subset and M11 reproduction work.

## M11.4 and M11.45 · Apple mobile and Android destinations

Use ABI 1 from the pinned package. The portable Painter still accepts logical drawing commands without native handles. Only a trusted host adapter includes stavro_native.h. Keep one context on the UI thread and keep the native object alive for the entire attachment.

- Mode 7 takes display zero and a borrowed UIView pointer for Metal. The iOS XCFramework contains arm64 device and arm64 simulator frameworks. Embed and sign the matching framework with the application.
- Mode 8 takes display zero and a borrowed ANativeWindow pointer for Vulkan. Obtain an NDK reference from the Surface and release it after detaching. The AAR carries arm64-v8a and x86_64 shared libraries.
- Pass backing pixel dimensions. Call sg_surface_target with mode zero before releasing the surface or replacing the context. On failure, use the CPU output from the public regional pass. The desktop-only Skia GL adapter is excluded on both mobile targets.
- Render, submit and schedule on the host. A successful native presentation does not establish hardware acceleration of rasterization. Keep physical GPU and performance checks open.

### M11.5 native retained pass

A host dedicating the destination cache to the presenter can finish with SG_RETAINED (98). A return of 1 means present once. No CPU output is available. Zero means consume regional RGBA as usual. Negative results are errors. On present failure detach and request a fresh full pass. Format 96 remains the portable reference. A final origin-aligned sg_set_clip followed only by opaque-source sg_triangle commands permits native mesh drawing on linear UNORM attachments. Unsupported inputs use the portable path. Destination cache keys are exclusive to this mode. Source layers and the opaque base count against the destination budget. The host must not interleave its own stored layers.

Surface stats 15 and 16 report texture hits and submitted vertices. Stats 17 through 20 report CPU microseconds for base paint, texture enqueue, composition submission including vertex streaming, and mesh validation respectively. Stat 21 is the latest completed asynchronous mesh pass in nanoseconds when timestamp queries are supported. Zero means unavailable. This excludes base blit, queue wait and display. Stats 11 and 12 count texture payload only. A mesh frame has no regional CPU output. Never infer device acceleration from adapter presence alone.
