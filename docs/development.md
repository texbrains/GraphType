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

- [src](../src/) contains the Rust editor, renderer, session and MCP tools. [tests](../tests/) contains Rust integration tests.
- [ui](../ui/) contains the desktop application. [canvas](../ui/canvas/) separates scene updates, painting and input handling. [editor](../ui/editor/) contains the source editor and [icons](../ui/icons/) holds the artwork and icon drawing code.
- [tests/ui](../tests/ui/) builds as `GraphTypeSmoke` when `BUILD_TESTING` is enabled. The [drag benchmark](../benchmarks/drag.cpp) builds on request as a separate executable.

### Try the editor

Use **File → Examples** (`Ctrl+Shift+O`) to open an untitled copy of a drawing. Use **File → Command palette** (`Ctrl+Shift+P`) to search actions by name, keywords or shortcut. Use the arrow keys to navigate and Enter to run the highlighted action. On macOS use Command for these shortcuts.

Try [Forces on an incline](../examples/incline.txt). Scroll to zoom around the pointer. Hold Space while dragging, or drag with the middle mouse button, to pan. Click the zoom percentage or press `Ctrl+0` to see the whole page. Navigation leaves the drawing, its undo history and the exported page unchanged.

Press **A** and pick two points to draw an arrow. Press **T** and click a point, segment or arrow to attach a formula. Type LaTeX such as `\vec{F}` in the dialog. In source, use a JSON string, for example `note = formula(weight, "m\\vec{g}")`. Select a formula and press **F4** to edit its declaration. The incline example starts in static equilibrium. Changing the endpoints changes the diagram without solving for new forces.

Press **N** to attach text to a point, segment or arrow. Use Enter for a line break and `$t$` for inline math. In the incline example, try `caption = text(weight, "Force $F$ / N", auto, center, -90, 24, 1.2)`. The final parameters set width, alignment, clockwise rotation, size and line spacing. A width in paper pixels enables wrapping.

Press **V** to drag a point name, formula or text block independently. Its position follows the anchor and survives saving, reopening and SVG export. Right-click it and choose **Restore automatic label position** to resume automatic layout.

Use the eye in **Objects** to hide P, Q and R. Select the weight arrow and drag its square tip handle to move P. Click empty space to dismiss the handle. To remove just a point's text, clear **Point name**. The drawing retains the manual label position.

Use **Check dependencies** from the context menu or command palette to inspect all direct and indirect dependents. Search by name, type or lock status and select a result to navigate to it. For example, P in the incline drawing leads to both the weight arrow and its formula.

**Locked** prevents direct edits and deletion. Locked objects can still follow their inputs and change visibility. With the canvas or object list focused, press **Delete** to remove a selection. If other objects depend on it, review the list and choose whether to hide the selection, delete the group or cancel. A locked dependent prevents group deletion. One undo restores the group.

Open the **Source** tab, paste [circles.txt](../examples/circles.txt) or [triangle.txt](../examples/triangle.txt) and choose **Apply changes**. Drag a free point to update its dependents. One undo reverts the drag. Choose **Fit to canvas** to recalculate the view after moving or adding points. Use **File → Save** to retain object IDs, colors, source and framing in JSON. Press **Ctrl+E** to export SVG, PDF, EMF or a standalone TikZ document for XeLaTeX. Press **Ctrl+P** to fit the drawing to a single printed page.

Select a point or outline, or pick a row in **Objects**. Follow the input buttons to the points that define the object. The panel shows the last committed measurement in drawing units. **Locate source** moves the cursor to the declaration. Clicking a declaration selects its object. Drafts pause this link until you apply or revert them.

Hover over a shape, object row or input to preview it and read its measurement. Right-click an object to rename it, change its color or jump to its declaration. Right-click empty canvas space for tools and view options. **File → Keyboard shortcuts** lists the platform bindings. With the canvas focused, press **V**, **P**, **L**, **M** or **C** for a tool, **Esc** to return to Select and **F** to fit the drawing. **F2** renames the selection and **F4** opens its source.

Open [Tangents from an external point](../examples/tangents.txt) or [Orthocenter of a triangle](../examples/orthocenter.txt). Use **Construct** for lines, intersections, perpendicular feet, parallels, perpendiculars, angle bisectors and tangents. Shift-click the last input to choose a second intersection or tangent. **Marks** adds angle arcs, right angles, length ticks and parallel marks. For tick or parallel marks hold Shift for two or Ctrl for three (Command on macOS).

Select an object and choose **Style…** to change its stroke, fill, opacity, arrowheads or font size. The dialog shows properties that apply to the selection. **Reset style** keeps label offsets and visibility intact. These [style edits](06-mcp.md#构造与样式) work in MCP batches as well.

Each declaration defines one object. Try [axes.txt](../examples/axes.txt) for linear ticks, rotated axis titles and a legend that follows the series styles. Changing axis values relabels the axis without rescaling the geometry. You can reference a point before its declaration. Use **Rename object** to preserve identity and update references. A new name typed into the source creates a new object. If the source is invalid, the last valid picture stays visible and the draft remains editable.

The [design book](README.md) describes future plotting, data analysis, simulation and publishing work. The current editor implements the geometry subset above.

### Measure dragging

Build and run the dedicated target from the repository root.

```sh
cmake --build build --config Release --target GraphTypeBenchmark
build/rust/release/GraphTypeBenchmark --language en
```

The benchmark uses 512 labeled points in a grid and 255 segments sharing one endpoint. Each mode repeats the same path with five warm-up positions and 100 measured mouse moves. Run comparisons on the same machine at the same display scale.

| Mode | What to compare |
| --- | --- |
| Serialized | Each move waits for its own preview and paint. Compare the median, p95 and maximum end-to-end latency. The separate handler time ends when the mouse event returns. |
| Pipeline | Send the next move when the previous delta is applied, allowing computation and painting to overlap. Compare the elapsed time and distinct previews painted per second. Qt can combine paint requests. |
| Burst | Deliver all moves before processing callbacks. Compare the number of previews applied and time to paint the final position. The editor keeps the first request and the most recent queued position. |

All modes include IPC and painting in a hidden Qt window. The benchmark excludes initial layout, the final commit, the compositor and monitor refresh. Each mode checks the committed source and one-step undo. Normal desktop tests also cover saving immediately after release, rejected coordinates and recovery from a missing delta. There is no hardware-dependent timing threshold.

## Core checks

These commands require Rust and Git. They run separately from the two desktop tests.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## Publication from a desktop session

With `graphtype --session`, send one UTF-8 JSON object per line. After applying a drawing, send `{"op":"export","format":"svg"}` for self-contained paths. The `svg-text` format keeps native text editable. Both return `svg` and draw built-in math with paths. Use `tikz` to receive a `tikz` string that keeps the formulas editable. Export uses the committed drawing.

Use `svg-embedded` to receive an `svg` with one font subset per face used on the page. The subset includes the glyphs and shaping data needed to reproduce the text. The writer rejects collections, missing embedding information and nonzero OS/2 `fsType` flags, including the no-subsetting bit. MCP's `render.preview` returns fixed outlines.

For binary files send `{"op":"export","format":"pdf"}` or `{"op":"export","format":"emf"}`. Decode the successful response's `base64` field into bytes. Both formats outline text. PDF supports partial opacity. Classic EMF rejects partially transparent objects. The desktop print command paints the paths through Qt PrintSupport.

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

Set the center of a label relative to its anchor with `{"op":"label","name":"M","offset":[20,-35]}` in an edit batch. Offsets are in 900 × 640 page coordinates, positive right and down. Use `"offset":null` for automatic placement.

## Languages

English is the source language and the initial default. The globe menu saves a preference for the next launch. Use `--language en` or `--language zh_CN` for one desktop session. Set `GRAPHTYPE_LANGUAGE=zh_CN` for a standalone engine or MCP process. Language selection affects messages and tool descriptions. Source tokens, JSON fields, tool names and the drawing stay unchanged.

Use `tr()` for Qt text. To refresh the Simplified Chinese catalog, run the Qt kit's translation tool from the repository root, edit the resulting file with Qt Linguist and rebuild.

```sh
lupdate ui -extensions cpp,h -source-language en -target-language zh_CN -locations none -no-obsolete -ts ui/i18n/graphtype_zh_CN.ts
```

For another locale, register its catalog in [CMake](../CMakeLists.txt), add its language code to [the loader](../ui/translations.h) and the toolbar, and translate [engine messages](../src/messages.rs). Exercise the same drawing and file operations in each locale. The [README translations](readme/) have their own language list.

## License

GraphType is licensed under [GNU AGPL version 3](../LICENSE). Dependencies and font resources retain their own terms. See [TexType](https://github.com/texbrains/TexType/blob/81be8e8ebe4f30b17b833236e24f79ec609b315f/LICENSE), its [glyph notices](https://github.com/texbrains/TexType/blob/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset/data/glyphs/LICENSES.md) and [alternate profile](https://github.com/texbrains/TexType/blob/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset/data/profiles/ntx/glyphs/LICENSES.md), and [Qt licensing](https://www.qt.io/licensing/).
