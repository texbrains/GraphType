# Building GraphType

The editor uses C++23 and Qt Widgets. Rust owns the document, construction dependencies, edit history and page layout. The canvas, printer and vector writers share the same positioned primitives. Qt paints geometry directly and caches vector labels at the current display resolution. The editor launches its own engine process and does not need the TexType application.

## Desktop

Install stable Rust with Cargo, Git, CMake 3.24 or later, a C++23 compiler and a [Qt 6.12 LTS](https://www.qt.io/blog/qt-6.12-released) desktop kit with Widgets, Svg, PrintSupport and LinguistTools. The default test build also uses Qt Test for keyboard input. Use a compiler matching the Qt binaries. On Windows, use an x64 MSVC developer shell with the MSVC kit. On macOS, install Xcode and its command line tools. On Linux, install the development libraries required by the Qt desktop kit.

Local builds accept 6.12.x. [CI](../.github/workflows/check.yml) installs Qt 6.12.1 and checks the detected version on Windows, macOS and Linux. A normal build compiles the Simplified Chinese translation using Qt Linguist. Run from the repository root.

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

If CMake cannot locate Qt, add `-DCMAKE_PREFIX_PATH=<kit-directory>` to the configure command. Use the kit directory containing `bin` and `lib`. The first build downloads the dependencies in [Cargo.lock](../Cargo.lock), including the [TexType typesetting library](https://github.com/texbrains/TexType/tree/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset).

Run `GraphTypeStudio` from `build/rust/release/`. On Windows the filename ends in `.exe` and Qt's `bin` directory must be on PATH. Keep the sibling `graphtype` executable in place. It serves this window over `--session`.

### Source layout

The Rust library stays in one crate. Facades in `src/lib.rs` preserve the existing public paths; implementation modules are organized by responsibility:

| Module | Responsibility |
| --- | --- |
| [model](../src/model.rs) | Native document, validated scene, edit operations, editor transactions/history, clipboard and arrangement |
| [syntax](../src/syntax.rs) | Declaration types, parser, source budget/reference compilation, span-preserving edits |
| [geometry](../src/geometry.rs), [construction](../src/construction.rs), [numeric](../src/numeric.rs) | Geometric primitives and analytic line/Bezier path elements, dependency plan/evaluation, real expression AST/parser/evaluation/functions/interval checks |
| [plot](../src/plot.rs) | Coordinate mapping, analytic conic classification, interval-pruned implicit contours, adaptive sampling, clipping and shared sampling budgets |
| [render](../src/render.rs), [publication](../src/publication.rs) | Graphics and ink cache, display-list build, label layout, chart/plot output, publication sheet and SVG; vector/TikZ writers remain separate |
| [session](../src/session.rs), [MCP](../src/mcp.rs) | Session operations, object rows, committed document deltas, frame deltas, export requests and MCP schema |

The desktop keeps two build targets:

- `GraphTypeSession` links only Qt Core: [session](../ui/session/) manages the restartable process, request queue and confirmed snapshot; [document](../ui/document/) provides native I/O, recovery and input policy; [support](../ui/support/) handles profiling and diagnostics.
- `GraphTypeUi` links the session and Qt Widgets: [workspace](../ui/workspace/) coordinates the window, [canvas](../ui/canvas/) handles scene painting and pointer interactions, [editor](../ui/editor/) handles source editing, [inspector](../ui/inspector/) separates object tree/selection and property display/editing, [commands](../ui/commands/) groups actions, [dialogs](../ui/dialogs/) contains specialized input dialogs, [document](../ui/document/) owns file workflows, [publication](../ui/publication/) owns export/print UI and destination validation, and [platform](../ui/platform/) holds OS-specific file association. Icons and translations remain separate.

The CMake sources are explicit; update source lists and direct includes when relocating files. The engine, session, native I/O and recovery code must not depend on Widgets. Rendering and mathematical evaluation must not depend on the desktop or transport. The desktop and MCP share one edit implementation. Avoid creating empty subsystems or a new crate until a concrete dependency or deployment need justifies it.

Rust integration tests remain Cargo test targets in [tests](../tests/); the process [session tests](../tests/session/) share a single test client and are grouped into desktop, editing, numerical, publication and MCP coverage. [tests/ui](../tests/ui/) builds the process, queue and desktop tests when `BUILD_TESTING` is enabled. [benchmarks](../benchmarks/) contains the Qt drag benchmark, headless IPC benchmark and differential engine comparison.

For behavior-preserving refactors, retain the old release engine and run:

```sh
python benchmarks/compare_sessions.py path/to/baseline/graphtype path/to/candidate/graphtype
```

Run both engines on the same machine with the same fonts and locale environment. The comparison examines JSON replies, native reopen, export content, edits, rejected inputs, and two-language MCP/desktop protocol responses. Also run the normal Rust and CTest suites and compare the Qt mixed-scene benchmark under matched conditions; byte-identical engine output is not a substitute for testing desktop I/O or mathematics.

### Engine recovery

Use **File → Restart drawing engine…** to restart an idle session. GraphType asks for confirmation if drawing undo or redo history would be lost. It keeps the last confirmed drawing, unsaved state, view, selection, source draft and local text undo history in the desktop process. If the engine exits or stops responding, the editor attempts recovery automatically. An immediate repeat failure leaves the engine offline. Use **Retry engine** or **Save confirmed copy…**. The copy excludes unapplied source changes. Closing the entire application still requires saving your work.

The [process backend](../ui/session/engine.cpp) gives each child its own buffers and timers. Startup has a three-second deadline. Five seconds without progress on a response ends the connection. The session matches callbacks by process generation and request number. A job can contain several dependent steps, such as applying a draft before writing the file. A disconnect fails the active job and cancels pending work. Check the drawing before repeating an interrupted operation. A regular edit diagnostic leaves the process running.

Recovery sends `open` with the last confirmed editable inputs. Initial startup without a drawing uses `inspect`. Editing resumes after the returned document matches and the canvas accepts the full frame. Preview frames never replace the saved inputs. CTest runs `engine` against real child processes, `session` with controlled replies and `desktop` and `desktop_zh` with the Rust backend and simulated interruptions.

### Durable documents and operational diagnostics

Every successful write must be readable by the corresponding reader. The native reader and writer share a 32 MiB serialized byte limit (compact JSON); the separate recovery envelope has a 72 MiB limit for the confirmed drawing plus the unapplied draft. Check the serialized length including escaping before opening the replacement file. Reject an oversized or unsafe recovery envelope without replacing the last valid copy; a new, smaller draft may autosave again. The 8 MiB source limit is enforced on every edit (including incremental point moves and batches), not just full parsing. The source accepts LF and CRLF, preserving loaded CRLF until an edited source is applied; it rejects raw unsupported control/paragraph/frame characters before the editor can silently transform them. Use JSON string escapes inside quoted content. Tabs, Unicode letters and nonbreaking spaces remain intact.

Native saves use an exact SHA-256 digest of the bytes originally read, a canonical target and a per-target interprocess write lock. A stale or deleted original cannot be silently replaced: the window keeps its drawing and asks the user to save elsewhere or reopen the latest file. Save As explicitly confirms replacement of an existing other file; the target is rechecked before the atomic replacement. The lock coordinates GraphType writers, but cannot eliminate the final race with an unrelated program that ignores it. Print-to-PDF and export validate the format suffix and protect native drawings (including aliases and renamed valid native JSON) before writing and committing; failure leaves the original intact.

**File → Open diagnostic logs** opens the local per-user application log directory. **File → Export diagnostic bundle** writes a JSONL snapshot of the persisted records for review and optional sharing. No automatic upload. Operational records contain UTC time, PID, stable event code/severity and, where available, numeric session, generation, request and revision. Native open/save/conflicts, recovery, export, print and engine interruption/restart are recorded. Committed root geometry warnings also carry a stable reason code, numeric object ID and source line. Persistent warnings do not repeat on every preview or inspection; localized text, user names and source are excluded. The engine's stderr is drained with a bounded tail for on-screen failure messages, never copied into the logs. A bounded worker queue and five rotating 5 MiB files limit memory and disk use; a busy or unwritable log store drops events rather than interrupt editing. This is distinct from the opt-in per-frame performance profiler.

### Try the editor

Use **File → Examples** (`Ctrl+Shift+O`) to open an untitled copy of a drawing. Use **File → Command palette** (`Ctrl+Shift+P`) to search actions by name, keywords or shortcut. Use the arrow keys to navigate and Enter to run the highlighted action. On macOS use Command for these shortcuts.

Try [Forces on an incline](../examples/incline.txt). Scroll to zoom around the pointer. Hold Space while dragging, or drag with the middle mouse button, to pan. Click the zoom percentage or press `Ctrl+0` to see the whole page. Navigation leaves the drawing, its undo history and the exported page unchanged.

Press **A** and pick two points to draw an arrow. Press **T** and click a point, segment or arrow to attach a formula. Type LaTeX such as `\vec{F}` in the dialog. In source, use a JSON string, for example `note = formula(weight, "m\\vec{g}")`. Select a formula and press **F4** to edit its declaration. The incline example starts in static equilibrium. Changing the endpoints changes the diagram without solving for new forces.

Press **N** to attach text to a point, segment or arrow. Use Enter for a line break and `$t$` for inline math. In the incline example, try `caption = text(weight, "Force $F$ / N", auto, center, -90, 24, 1.2)`. The final parameters set width, alignment, clockwise rotation, size and line spacing. A width in paper pixels enables wrapping.

Press **V** to drag a point name, formula, measurement or text block independently. Its position follows the anchor and survives saving, reopening and SVG export. Right-click it and choose **Restore automatic label position** to resume automatic layout.

Use the eye in **Objects** to hide P, Q and R. Select the weight arrow and drag its square tip handle to move P. Click empty space to dismiss the handle. To remove just a point's text, clear **Point name**. The drawing retains the manual label position.

Use **Check dependencies** from the context menu or command palette to inspect all direct and indirect dependents. Search by name, type or lock status and select a result to navigate to it. For example, P in the incline drawing leads to both the weight arrow and its formula.

**Locked** prevents direct edits and deletion. Locked objects can still follow their inputs and change visibility. With the canvas or object list focused, press **Delete** to remove a selection. If other objects depend on it, review the list and choose whether to hide the selection, delete the group or cancel. A locked dependent prevents group deletion. One undo restores the group.

Open the **Source** tab, paste [circles.txt](../examples/circles.txt) or [triangle.txt](../examples/triangle.txt) and choose **Apply changes**. Drag a free point to update its dependents. One undo reverts the drag. Choose **Fit to canvas** to recalculate the view after moving or adding points. Use **File → Save** to retain object IDs, colors, source and framing in JSON. Press **Ctrl+E** to export SVG, PDF, EMF or a standalone TikZ document for XeLaTeX. Press **Ctrl+P** to fit the drawing to a single printed page.

Select a point or outline, or pick a row in **Objects**. Follow the input buttons to the points that define the object. The panel shows the last committed measurement in drawing units. **Locate source** moves the cursor to the declaration. Clicking a declaration selects its object. Drafts pause this link until you apply or revert them.

Hover over a shape, object row or input to preview it and read its measurement. Right-click an object to rename it, change its color or jump to its declaration. Right-click empty canvas space for tools and view options. **File → Keyboard shortcuts** lists the platform bindings. With the canvas focused, press **V**, **P**, **L**, **M** or **C** for a tool, **Esc** to return to Select and **F** to fit the drawing. **F2** renames the selection and **F4** opens its source.

Open [Tangents from an external point](../examples/tangents.txt) or [Orthocenter of a triangle](../examples/orthocenter.txt). Use **Construct** for lines, intersections, perpendicular feet, parallels, perpendiculars, angle bisectors and tangents. Shift-click the last input to choose a second intersection or tangent. **Marks** adds angle arcs, right angles, length ticks and parallel marks. For tick or parallel marks hold Shift for two or Ctrl for three (Command on macOS).

Select one or more objects and choose **Style…** to change common applicable properties. The dialog applies only changed fields; geometric strokes and closed fills support independent opacity as well as overall object opacity. The dialog shows properties that apply to the selection. **Reset style** keeps label offsets and visibility intact. These [style edits](06-mcp.md#构造与样式) work in MCP batches as well.

Each declaration defines one object. Try [axes.txt](../examples/axes.txt) for linear ticks, rotated axis titles and a legend that follows the series styles. Changing axis values relabels the axis without rescaling the geometry. You can reference a point before its declaration. Use **Rename object** to preserve identity and update references. A new name typed into the source creates a new object. If the source is invalid, the last valid picture stays visible and the draft remains editable.

The [design book](README.md) describes future plotting, data analysis, simulation and publishing work. The current editor implements the geometry subset above.

### Dynamic measurements

Open [Dynamic measurements](../examples/measurements.txt) and move C. To add a reading, select geometry and click **Add label** in the inspector or choose **Add measurement label** from the context menu or command palette. The new object is selected. Its source declaration takes one reference, for example `dist = measure(edge)`. Segments and arrows give length, circles give radius, angle marks give the smaller interior angle, triangles give unsigned area, and points give coordinates. Constructed points and circles also work.

In **Style…**, select 0–9 decimal places (default 2). Angular units convert the reading between degrees and radians. Length units label the existing coordinates without conversion. Choosing cm means one drawing unit represents one centimetre for this label. Area uses cm² automatically. Paper scale and zoom are independent. Save the drawing to keep the style and manual offset. Copying just the source keeps the reference.

When a target becomes undefined, its measurement disappears until the construction recovers. The drawing can still be saved. A visible unresolved label blocks export, printing and MCP `render.preview`. Fix its input or hide the label. Three collinear points give a valid zero area even though their circumcircle is undefined.

### Measure dragging

Build and run the dedicated target from the repository root.

```sh
cmake --build build --config Release --target GraphTypeBenchmark
build/rust/release/GraphTypeBenchmark --language en
```

The benchmark uses 512 labeled points in a grid, 255 segments sharing one endpoint, and the native 191-object complete quadrilateral with mixed circle intersections and labels. The native case uses a bounded two-dimensional drag path and actual object styles. It also reports open/apply-to-idle time. Each mode repeats the same path with five warm-up positions and 100 measured mouse moves. Run comparisons on the same machine at the same display scale.

| Mode | What to compare |
| --- | --- |
| Serialized | Each move waits for its own preview and paint. Compare the median, p95 and maximum end-to-end latency. The separate handler time ends when the mouse event returns. |
| Pipeline | Send the next move when the previous delta is applied, allowing computation and painting to overlap. Compare the elapsed time and distinct previews painted per second. Qt can combine paint requests. |
| Burst | Deliver all moves before processing callbacks. Compare the number of previews applied and time to paint the final position. The editor keeps the first request and the most recent queued position. |

All modes include IPC and painting in a hidden Qt window. The benchmark excludes initial layout, the final commit, the compositor and monitor refresh. Each mode checks the committed source and one-step undo. Normal desktop tests also cover saving immediately after release, rejected coordinates and recovery from a missing delta. There is no hardware-dependent timing threshold.

### Headless mixed dependency benchmark

Run `python benchmarks/scene.py build/rust/release/graphtype.exe` separately from the desktop benchmark. It reports cold open/apply, 100 request/response previews per round, commit, undo, SVG publication, JSON bytes, upsert counts, frame and SVG digests, and peak Windows working set. The native drawing is extended to 351 and 511 declarations with deep midpoint chains, circles, edges, unique formulas and dynamic measurements; it verifies committed source and SVG after one undo. `--manual-labels` is a diagnostic mode to separate automatic label placement cost from the remaining pipeline. Do not compare the headless numbers directly to Qt painting times.

### Segmented performance diagnostics and object budgets

Enable opt-in, per-process traces with the environment variable `GRAPHTYPE_PROFILE_DIR`. The Qt process records bounded timing events, the Rust session writes aggregate per-request phase durations; no timing output is mixed into the normal JSON replies. Avoid leaving profiling enabled in day-to-day sessions. Use a fresh trace directory to avoid mixing unrelated runs. The benchmark captures actual world coordinates, including warmups and final release, for headless replay on the same trajectory:

```powershell
$env:GRAPHTYPE_PROFILE_DIR = (Join-Path (Resolve-Path build) "profile-511")
build/rust/release/GraphTypeBenchmark.exe --blocks 64 --language en --trajectory-out build/trajectory.json
Remove-Item Env:GRAPHTYPE_PROFILE_DIR
python benchmarks/profile_report.py build/profile-511
python benchmarks/scene.py build/rust/release/graphtype.exe --trajectory build/trajectory.json --rounds 3 --baseline path/to/baseline/graphtype.exe
```

On macOS/Linux use the same command arguments with the native executable names, and set/unset the environment variable in the shell. Report counts as well as median/P95/P99/max; Qt timestamps share its process clock, engine spans are durations. Nested timings are non-additive; never infer Qt cost by subtracting different paths. The report distinguishes input, issued, applied, and painted previews. `--all-modes` includes pipeline and burst. `--blocks 0/32/64/166/371` (choose one integer on the Qt command) creates 191/351/511/1021/2046 declarations; Qt `--samples 20` selects a shorter exploratory pass, default 100. Python `--blocks 166 371 --frames 30 --rounds 1` tests the larger scenes, skips over-capacity old binaries when requested through `--baseline`, and still checks undo and SVG. The benchmark excludes real display presentation; snapping-off results do not characterize snapping-on performance.

Current input protection: 2048 declarations, 16384 reference slots, 8 MiB UTF-8 source, 256 entries per legend, and 32 MiB native file reading and writing, 72 MiB recovery envelope. These are separate budgets; instances and computed samples must eventually have independent limits, not use thousands of declarations. Capacity allows editing and saving larger drawings, not a guarantee of smooth real-time layout at full density. See the [validation results and next experiments](07-validation.md#交互性能与对象容量专项设计).


### Numerical expressions and Cartesian plots

The independent Rust `numeric` module compiles a bounded real expression AST once, with shared immutable storage and exact lexical reference spans. The existing construction dependency DAG evaluates named scalars in topological order. A coordinate system has an editable world origin, finite increasing x/y ranges and two positive world-per-coordinate-unit scales. Plots bind explicitly to one coordinate system and a finite x domain. The source editor, desktop Math dialog and MCP apply identical transactions, including preview, undo, rename, paste, append and native reopen. Only expressions, parameters and coordinate definitions are saved; values and samples are derived.

The independent `plot` module uses interval enclosures and adaptive five-point probes. It never joins a detected/uncertain discontinuity or draws an invalid value as finite; it clips in mathematical coordinates before mapping to page primitives. A finite numerical enclosure is not a general mathematical proof of continuity, and uncertain regions are omitted with diagnostics. Tolerance is 0.22 canonical page units (with a base cell width target of 4 page units). Budgets: 16 KiB, 1024 nodes and nesting depth 64 per expression; 64 coordinate systems and 131072 expression nodes per drawing; 32768 point-expression evaluations and 1 million estimated AST operations per curve, 200000 point-expression evaluations and 4 million estimated AST operations per frame. Cache keys include expression semantics, scalar values, coordinate mapping and frame; warm builds reserve identical work limits for consistent results. Native source/object/JSON limits still apply independently.

For enlarged region exports the output-to-canonical width ratio refines plot strokes, capped at 32× quality and the same bounded work; canonical label and axis placement is unchanged. The existing print view and local Qt zoom consume retained canonical vectors, not a live zoom-triggered resampler. Undefined visible plots, substantial omitted regions or exhausted budgets are explicit publication diagnostics; ordinary mathematical domain gaps are not failures. Use [the numerical example](../examples/functions.gtype) for four independent plotting windows.

### Parameterized curves and expression editing

`slider(value,min,max,step)` stores an editable scalar and its finite inclusive range/step. The step quantizes the desktop slider position; typed values in range remain exact. `parametric(cs,xExpr,yExpr,tmin,tmax)` uses local t, and `polar(cs,rExpr,thetaMin,thetaMax)` uses local theta in radians and signed radius. Both use the independent Cartesian coordinate mapping, clip both axes, and adapt on parameter intervals with two-axis enclosures. They share frame/curve budgets and publication refinement, do not allocate scene objects for samples, and never synthesize a closing segment. Polar-coordinate grids remain future work.

Geometry/numeric interoperation shares the declaration DAG: `length(s)`, `radius(c)`, `area(T)`, `anglevalue(a)` (radians), `xcoord(P)`, `ycoord(P)` are independent nonpainting scalars. `point(xExpr,yExpr)` is a non-free point, and `F=function(x,body)` binds one real parameter with captures of resolved scalars; its body uses built-ins only, while caller expressions may use named and nested calls. All lexical call occurrences contribute their expanded body cost (including unused branches for a safe compile/sampling bound); runtime evaluation and interval analysis share one remaining step counter across the argument and bound body. Named function semantic identity is its exact captured environment and expression, not a marker or a plotted sample. No samples or bound function cache are stored in .gtype.

New desktop row kinds: `geometryvalue` has `value` and `geometryValue:{accessor,target,unit}`; `expressionpoint` has `pointExpression:{expressions,defined}` and world coordinates in `measure`; `function` has `function:{parameter,expression,latex,defined}` (closure availability, not universal domain validity). `numericQueries` is a static declaration capability list of valid getter tokens. Edits `setScalar`, `setExpressionPoint` (two expressions), `setFunction` preserve unrelated tokens and are atomic; `pasteInPlace:true` and `appliedOffset:[0,0]` explicitly identify a non-rigid copied fragment pasted without offset. `curvePreview` accepts `kind:"function"` to render the selected formula as syntax, not to evaluate it.

The inspector sends `setSlider` through the session's coalesced preview/release/cancel path and `setCurve` for a committed expression/domain edit. The source edit preserves unrelated tokens, comments and stable object identity. The read-only `curvePreview` request uses the validated AST-to-LaTeX formatter and a disposable editor to return the same native label path body and local bounds as canvas ink, along with `latex`; it does not produce SVG or touch revision, history or frame. Qt debounces text changes, renders the shared paths directly, ignores stale replies, and confines user syntax errors to the preview widget. `curvelabel(P,f)` anchors the same generated expression to a point and references the curve; no independent LaTeX copy is persisted. The ordinary formula size/nesting limits still apply. The MCP edit schema exposes setSlider and setCurve through the same atomic scene.apply transaction.

See [parametric and polar curves](../examples/curves.gtype) and the [catenoid existence diagram](../examples/catenoid.gtype); the latter is an analytic stationary-profile benchmark, not a PDE simulation.

## Core checks

These commands require Rust and Git. They run separately from CTest.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

### Accepted-frame feedback metadata

The desktop session preserves the existing language-independent geometryDiagnostics array with objectId, line and code. On accepted frames and the language response, diagnosticDetails carries localized message and state (undefined/unavailable/warning) paired with that identity; undefinedObjects lists the IDs of currently unavailable model objects, including dependents which need not duplicate a root diagnostic. These fields are not serialized into the native document, are not returned with ordinary drag previews, and the display list/export semantics are unchanged. Session failures originating from the existing catalog's line wrapper include an optional numeric errorLine for draft location. No UI parses localized diagnostic text to infer a geometry object identity.

The feedback center uses the current accepted diagnostics and a bounded in-memory recent history, not a readback of JSONL. The level, stable reason/event code, session/request/revision/object/line can correlate to the existing sanitized log. User text and paths are never written as log messages. Preview errors stay in status/inline; canceled/overwritten requests do not report success. View overlays do not resize or alter the canvas model.

## Publication from a desktop session

With `graphtype --session`, send one UTF-8 JSON object per line. After applying a drawing, send `{"op":"export","format":"svg"}` for self-contained paths. The `svg-text` format keeps native text editable. Both return `svg` and draw built-in math with paths. Use `tikz` to receive a `tikz` string that keeps the formulas editable. Export uses the committed drawing.

Use `svg-embedded` to receive an `svg` with one font subset per face used on the page. The subset includes the glyphs and shaping data needed to reproduce the text. The writer rejects collections, missing embedding information and nonzero OS/2 `fsType` flags, including the no-subsetting bit. MCP's `render.preview` returns fixed outlines.

Desktop publication accepts `region: "auto"`, `region: "paper"`, or a rectangle `[left, top, right, bottom]` in canonical projected coordinates. Pass an optional positive `width` in CSS pixels (96 px = 25.4 mm) to scale the output uniformly; otherwise explicit region publication follows the fixed document `publication.mmPerWorldUnit` if declared, or the natural projection. The original drawing and history remain unchanged. `publicationScale` sets optional `modelUnit` and `mmPerWorldUnit` independently in the document. Its undo/reopen state does not convert model coordinates or measurement values. `contentBounds` in each frame is the automatic finite-ink crop, excluding infinite mathematical lines. `infinite: true` marks a retained line in the desktop frame; the client clips it to its viewport. Requests without `region` retain the original 900 × 640 paper export for existing programmatic clients; desktop interactive export always supplies a region.

For binary files send `{"op":"export","format":"pdf"}` or `{"op":"export","format":"emf"}`. Decode the successful response's `base64` field into bytes. PDF embeds searchable native text as static CID TrueType subsets and supported mathematical glyphs as embedded CID-keyed CFF1 subsets with ToUnicode. Unmapped, compositional or license-uncertain glyphs and rule lines remain actual vector outlines; full formula structure is not promised. EMF outlines both ordinary text and math. PDF supports partial opacity. EMF+ Dual carries antialiased floating-point GDI+ paths and a complete classic GDI vector fallback, with a 384 dpi intrinsic preview and unchanged physical page size. Partial opacity is rejected to avoid losing transparency in the classic fallback. The desktop native Save as PDF destination sends an ordinary PDF export with explicit finite region and an optional page object: {size:[w,h],margins:[left,top,right,bottom]} in 96 dpi CSS pixels; omit width for fit to printable area, or specify a physical drawing width in CSS pixels. The native writer centers and clips the region in that physical page, without editing the session. Actual printer drivers still paint the paths through Qt PrintSupport and need not preserve searchable text.

### Desktop batch editing and clipboard

Send `{"op":"batch","edits":[...],"preview":false}` for one atomic edit or preview from committed state. `{"op":"translate","names":["s","c"],"delta":[1,2],"preview":true}` translates deduplicated free construction inputs. Shared downstream objects recalculate; locked selected objects or inputs reject the transaction. `{"op":"dependencies","names":["A","B"]}` returns the additional dependent union and locked objects; `deleteMany` uses the same names and `cascade` flag. Undo reverses the entire transaction.

Desktop `copy` with a `names` array returns a `payload` containing source, object styles and selected roots; `paste` with that payload and `offset: [dx,dy]` allocates new names and IDs and returns `pastedIds`. The native clipboard MIME is `application/x-graphtype-objects+json` plus readable source text. Clipboard requests are desktop-session operations; MCP advertises the atomic `translate` and `deleteMany` edit variants within `scene.apply`.

### Snapping and arrangement

The Grid and snap menu enables a view-only world grid, transient geometry/grid snapping and smart guides (G toggles grid, S toggles snapping, Alt bypasses). Drag candidates exclude the moved roots and their dependent geometry. `arrange` is an ordinary atomic edit with `names` and `mode`: `left`, `hcenter`, `right`, `top`, `vcenter`, `bottom`, `distribute_horizontal`, `distribute_vertical`, `distribute_horizontal_gaps`, `distribute_vertical_gaps`. Geometric objects must have disjoint movable root sets; standalone labels are arranged by offsets instead of anchor movement. Equal edge gaps reject insufficient outer span instead of overlapping shapes. MCP exposes the same edit.

Native file drops are routed at the canvas, source-editor viewport and Studio boundary; URI drops never become source text. The append path reads validated UTF-8 JSON (32 MiB maximum) and submits `appendDocument` with the donor `document` object in the existing session queue. The Rust engine validates the entire donor, shares the paste name/ID remapping, retains donor declarations and item metadata, and commits a single history entry with `pasted`/`pastedIds`. The target document's publication settings and existing geometry remain intact. New windows launch the application executable as a separate process using a quoted argument list rather than a shell; replacements use the existing unsaved-changes and open workflow. The Windows per-user association is explicit (File menu or `--register-file-association`), with the shared embedded application icon and a quoted open command; no UserChoice registry writes or forced default changes. Other platforms currently open paths through the CLI; package-level OS integration is not included.

For a Windows development build intended to open from Explorer, the application must also launch outside the build shell. From the matching Qt MSVC command environment, deploy the runtime into the executable directory before registering it:

```powershell
windeployqt --release --translations zh_CN --include-plugins qoffscreen build/rust/release/GraphTypeStudio.exe
# Translations loads qtbase_zh_CN.qm directly; copy that matching Qt catalog
# into build/rust/release/translations if windeployqt only creates qt_zh_CN.qm.
Start-Process -FilePath (Resolve-Path build/rust/release/GraphTypeStudio.exe) -ArgumentList "--register-file-association" -Wait
```

This is local runtime deployment, not an installer. Do not set the system PATH or change an existing default application just to register a development build. Re-register when the executable location changes.

Printing opens a single in-app QPrintPreviewWidget dialog with the installed printer/PDF destination, supported paper, orientation, margins, device-supported copies, crop and fit/physical width/height/document scale. Device changes refresh the page layout and preview. The explicit Print action submits directly through QPrinter, without a second QPrintDialog; drivers may still prompt for their own output file. The built-in Save as PDF destination uses a file chooser and atomic replacement after rendering. Both paths use `Canvas::printPage`; cancellation never changes the document.

## Bundled font

The Rust engine embeds [Noto Sans SC](../resources/fonts/NotoSansSC-VF.ttf) for plain text and native runs inside formulas. It uses the same font when opening a drawing on a headless machine. Unsupported characters produce an error with their code point. The built-in TeX math fonts remain separate.

The font is the unmodified `NotoSansSC[wght].ttf` from [Google Fonts](https://github.com/google/fonts/tree/a85815a42757630ce188fdad368c2dfc444d4773/ofl/notosanssc), distributed with its [SIL Open Font License 1.1](../resources/fonts/OFL.txt) and Adobe copyright notice. SHA-256 is `a3041811a78c361b1de50f953c805e0244951c21c5bd412f7232ef0d899af0da`. When updating the asset, verify the source, license and checksum, then rerun the layout and subset tests.

## MCP

Set the client's command to the absolute path of the built `graphtype` executable, with `--mcp` as its argument. For development, `cargo run --locked -- --mcp` starts the server on standard input and output. Each server starts with an empty drawing, independent of the desktop editor. The server has no file access tools. Closing the process ends the session.

1. Call `scene.inspect` with `{}` to read the current revision and objects.
2. Call `scene.apply` with the arguments below in a new session. Inspect the proposed changes, then set `preview` to `false` and submit again using the same revision. If the drawing changed, inspect it again before editing.
3. Call `render.preview` with `{}` to obtain the committed drawing as SVG text.

```json
{
  "revision": 0,
  "preview": true,
  "edits": [
    {"op": "apply", "source": "A=(0,0)\nB=(4,2)\nM=midpoint(A,B)\nc=circle(M,A)"},
    {"op": "style", "name": "c", "color": "#1689ab"}
  ]
}
```

After committing the example, call `scene.dependencies` with `{"name":"A"}` to see M and c in declaration order. The response includes the current revision and the locked dependents. Use that revision for an edit preview. See [object operations](06-mcp.md#对象显隐锁定和删除) for visibility, locking and explicit cascade deletion.

Set the center of a label relative to its anchor with `{"op":"label","name":"M","offset":[20,-35]}` in an edit batch. Offsets are in canonical drawing units, positive right and down; 900 × 640 is the reference paper, not a workspace boundary. Use `"offset":null` for automatic placement.

Create a measurement with `append` or `apply`. Its `style` accepts `precision` and `unit`. Check `quantity`, unrounded `measure`, formatted `display` and the scene's `publicationError` in the response. The [measurement batch](06-mcp.md#动态测量标注) is runnable in a new session.

## Languages

English is the source language and the initial default. The globe menu switches the live Qt translation and Rust session diagnostic language, and saves the preference for the next launch. The `language` request is not an edit: it changes no drawing revision, frame serial, draft or history. Use `--language en` or `--language zh_CN` for one desktop session. Set `GRAPHTYPE_LANGUAGE=zh_CN` for a standalone engine or MCP process. Language selection affects messages and tool descriptions. Source tokens, JSON fields, tool names and the drawing stay unchanged.

Use `tr()` for Qt text. Qt's `qt_add_translations` uses the same kit as the editor. A normal build compiles and embeds the translations. When translatable text changes, run Qt's standard `update_translations` target, edit the catalog in Qt Linguist and rebuild. On Windows, include Qt Declarative in the MSVC kit so `lupdate` can load the matching `Qt6Qml.dll`.

```sh
cmake --build build --config Release --target update_translations
```

For another locale, register its catalog in [CMake](../CMakeLists.txt), add its language code to [the loader](../ui/workspace/translations.h) and the toolbar, and translate [engine messages](../src/messages.rs). Exercise the same drawing and file operations in each locale. The [README translations](readme/) have their own language list.

## License

GraphType is licensed under [GNU AGPL version 3](../LICENSE). Dependencies and font resources retain their own terms. See [TexType](https://github.com/texbrains/TexType/blob/81be8e8ebe4f30b17b833236e24f79ec609b315f/LICENSE), its [glyph notices](https://github.com/texbrains/TexType/blob/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset/data/glyphs/LICENSES.md) and [alternate profile](https://github.com/texbrains/TexType/blob/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset/data/profiles/ntx/glyphs/LICENSES.md), and [Qt licensing](https://www.qt.io/licensing/).

### 工作区主题（UX-1B.2）

主题只存在于 GraphTypeUi 的 workspace/theme 层。Controller 从 QSettings 读取 light/dark/system，监听 Qt 色彩方案通知，协调原生 Palette、集中 QSS 及 WorkspaceStyle，并广播界面变化；Session、Rust、原生 JSON 和各出版程序均不读取该偏好。图标缓存键包含语义颜色、尺寸和状态；对象色图标保留真实颜色，源码只原位重新高亮，不重建文档。纸面辅助色单独定义于 canvas/paper_chrome.h，打印预览只设置外部工作区背景。拖动性能基准固定浅色界面，不修改用户偏好。

### 区域计算依赖与预算

P1-G3 固定 `i_overlay = 9.5.0`（MIT/Apache-2.0，见 Cargo.lock 和依赖许可证），Rust 核心使用其 64 位整数多边形叠加接口。归一化尺度、输入扫描/交叉候选限制、最多48个区域/12个不等式、8个操作数及8192条输出边、区间/求值预算由引擎验证，超限不更改已接受的文档。新模块 geometry/region.rs 与 geometry/inequality.rs 独立于数值表达式求值及 Qt；出版仍用统一绘制模型。
