# Building GraphType

The editor uses C++23 and Qt Widgets. Rust owns the document, construction dependencies, edit history and page layout. The canvas and SVG writer share the same positioned primitives. Qt paints geometry directly and caches vector labels at the current display resolution. The editor launches its own engine process and does not need the TexType application.

## Desktop

Install stable Rust with Cargo, Git, CMake 3.24 or later, a C++23 compiler and a [Qt 6.12 LTS](https://www.qt.io/blog/qt-6.12-released) desktop kit with Widgets, Svg and LinguistTools. Use a compiler matching the Qt binaries. On Windows, use an x64 MSVC developer shell with the MSVC kit. On macOS, install Xcode and its command line tools. On Linux, install the development libraries required by the Qt desktop kit.

Local builds accept 6.12.x. [CI](../.github/workflows/check.yml) installs Qt 6.12.1 and checks the detected version on Windows, macOS and Linux. A normal build compiles the Simplified Chinese translation using Qt Linguist. Run from the repository root.

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

If CMake cannot locate Qt, add `-DCMAKE_PREFIX_PATH=<kit-directory>` to the configure command. Use the kit directory containing `bin` and `lib`. The first build downloads the dependencies in [Cargo.lock](../Cargo.lock), including the [TexType typesetting library](https://github.com/texbrains/TexType/tree/4624cc4e3e95adb49c8b64b0ef3977501dcd86f7/core/typeset).

Run `GraphTypeStudio` from `build/rust/release/`. On Windows the filename ends in `.exe` and Qt's `bin` directory must be on PATH. Keep the sibling `graphtype` executable in place. It serves this window over `--session`.

### Try the editor

Paste [circles.txt](../examples/circles.txt) or [triangle.txt](../examples/triangle.txt) into **Drawing source** and choose **Apply changes**. Drag a free point to update its dependents. One undo reverts the drag. Choose **Fit to canvas** to recalculate the view after moving or adding points. Save as JSON to retain object IDs, colors, source and framing. SVG preserves the appearance for publication.

Each line defines a point, midpoint, segment, circle, triangle, incircle or circumcircle. You can reference a point before its declaration. Use **Rename** to preserve identity and update references. A new name typed into the source creates a new object. If the source is invalid, the last valid picture stays visible and the draft remains editable.

The [design book](README.md) describes future plotting, data analysis, simulation and publishing work. The current editor implements the geometry subset above.

### Measure dragging

Run `build/rust/release/GraphTypeSmoke benchmark --language en` from a Release build. The benchmark drives the editor through 100 mouse moves after five warm-up frames for each of two drawings. One has 512 labeled points laid out in a grid. The other has 255 segments sharing one endpoint. The benchmark includes the child process round trip, applying each delta and processing Qt paint events in a hidden window. It excludes initial layout, the compositor and monitor refresh. Compare the median, 95th percentile and maximum on the same machine at the same display scale.

Normal desktop tests check that dragging repaints both the old and new locations, preserves neighboring ink and matches a fresh view after committing or removing an object. There is no hardware-dependent timing threshold.

## Core checks

These commands require Rust and Git. They run separately from the two desktop tests.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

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

## Languages

English is the source language and the initial default. The toolbar saves a preference for the next launch. Use `--language en` or `--language zh_CN` for one desktop session. Set `GRAPHTYPE_LANGUAGE=zh_CN` for a standalone engine or MCP process. Language selection affects messages and tool descriptions. Source tokens, JSON fields, tool names and the drawing stay unchanged.

Use `tr()` for Qt text. To refresh the Simplified Chinese catalog, run the Qt kit's translation tool from the repository root, edit the resulting file with Qt Linguist and rebuild.

```sh
lupdate ui -extensions cpp,h -source-language en -target-language zh_CN -locations none -no-obsolete -ts ui/i18n/graphtype_zh_CN.ts
```

For another locale, register its catalog in [CMake](../CMakeLists.txt), add its language code to [the loader](../ui/translations.h) and the toolbar, and translate [engine messages](../src/messages.rs). Exercise the same drawing and file operations in each locale. The [README translations](readme/) have their own language list.

## License

GraphType is licensed under [GNU AGPL version 3](../LICENSE). Dependencies and font resources retain their own terms. See [TexType](https://github.com/texbrains/TexType/blob/4624cc4e3e95adb49c8b64b0ef3977501dcd86f7/LICENSE), its [glyph notices](https://github.com/texbrains/TexType/blob/4624cc4e3e95adb49c8b64b0ef3977501dcd86f7/core/typeset/data/glyphs/LICENSES.md) and [alternate profile](https://github.com/texbrains/TexType/blob/4624cc4e3e95adb49c8b64b0ef3977501dcd86f7/core/typeset/data/profiles/ntx/glyphs/LICENSES.md), and [Qt licensing](https://www.qt.io/licensing/).
