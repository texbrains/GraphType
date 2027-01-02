<div align="center">

<img src="ui/icons/texbrains.svg" width="64" height="64" alt="">&ensp;<img src="ui/icons/wordmark.svg" width="207" height="54" alt="GraphType">

<h3>Graphs, done right.</h3>

<a href="https://texbrains.com/"><b>TeXBrains</b></a>&emsp;<a href="#get-started">Get&nbsp;started</a>&emsp;<a href="#examples">Examples</a>&emsp;<a href="#mcp">MCP</a>&emsp;<a href="#how-it-works">How&nbsp;it&nbsp;works</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](docs/development.md)

<sub><b>English</b>&emsp;<a href="docs/readme/README.zh-CN.md">简体中文</a>&emsp;<a href="docs/readme/README.zh-Hant.md">繁體中文</a>&emsp;<a href="docs/readme/README.ja.md">日本語</a>&emsp;<a href="docs/readme/README.ko.md">한국어</a>&emsp;<a href="docs/readme/README.de.md">Deutsch</a>&emsp;<a href="docs/readme/README.fr.md">Français</a>&emsp;<a href="docs/readme/README.es.md">Español</a>&emsp;<a href="docs/readme/README.pt.md">Português</a>&emsp;<a href="docs/readme/README.it.md">Italiano</a>&emsp;<a href="docs/readme/README.sv.md">Svenska</a></sub>

</div>

<p align="center">
<a href="docs/assets/workspace.webp">
<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/assets/studio.png">
  <img src="docs/assets/workspace.webp" width="940" alt="GraphType · Triangle with incircle and circumcircle">
</picture>
</a>
</p>

## Features

<table>
<tr>
<td width="50%" valign="top">
<a href="docs/assets/diameter.svg"><img src="docs/assets/geometry.svg" width="100%" alt="Dynamic geometry"></a><br>
<b>Dynamic geometry</b><br>
Construct the midpoint M of segment AB. Add a length label to AB and drag an endpoint to update both M and the reading.
</td>
<td width="50%" valign="top">
<a href="examples/triangle.txt"><img src="docs/assets/source.svg" width="100%" alt="Source editor"></a><br>
<b>Source editor</b><br>
Select a circle and press <kbd>F4</kbd> to find its declaration. Click a declaration to select the corresponding shape.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<a href="docs/assets/circles.svg"><img src="docs/assets/formats.svg" width="100%" alt="Save and export"></a><br>
<b>Save and export</b><br>
Save the editable drawing as a native `.gtype` (UTF-8 JSON). Print from a single in-app device and page preview, save a native page PDF, or export PDF (searchable ordinary text and supported mathematical glyphs with embedded TrueType and CID CFF subsets), EMF or TikZ. A drawing can use Computer Modern or Times math typography. For <a href="docs/development.md#publication-from-a-desktop-session">SVG</a>, choose text outlines, editable text or embedded font subsets.
</td>
<td width="50%" valign="top">
<a href="docs/development.md#mcp"><img src="docs/assets/preview.svg" width="100%" alt="MCP server"></a><br>
<b>MCP server</b><br>
Inspect a drawing and preview edits before applying them. The MCP server runs in a separate session.
</td>
</tr>
</table>

## Get started

GraphType is a scientific drawing editor in early development. The desktop app supports English and Simplified Chinese. Click the globe icon to switch languages immediately without restarting or losing your drawing history.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, PrintSupport, LinguistTools, Test)

```sh
git clone https://github.com/texbrains/GraphType.git
cd GraphType
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

Run · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

The canvas extends beyond the reference paper: pan and zoom freely, fit the drawing view with **F**, or toggle **Paper preview**. Search and fold grouped objects, select with Ctrl/Shift or drag a marquee, move construction groups, copy/paste editable dependency closures, and batch-edit common styles. Fold source sections without changing declarations and collapse the properties panel. Use transient geometry/grid snapping, smart alignment guides, six alignments, and equal center or edge-gap distribution. Publication offers automatic, current-view, original-paper or custom regions, fixed world-to-paper scale or explicit physical size, and in-app printing preview. [Workspace guide](docs/workspace.md)

Create a scalar `a=scalar(2)`, an independent coordinate system `cs=coords(O,-6,6,-4,4,1,1)`, and a function plot `f=plot(cs,a*sin(x),-6,6)` from the **Math…** dialog or the source editor. Adaptive, interval-aware sampling splits undefined regions and suspected discontinuities; the native document retains the editable expressions, not sampled points. See [the example](examples/functions.gtype) and [numerical source language](docs/08-language.md#可执行的数值表达式与显函数). Create sliders, parametric and polar curves, and linked expression labels in the Math dialog; the inspector provides parameter dragging, direct expression/domain editing and formula preview. Polar curves are mapped into a Cartesian window; a dedicated polar grid is future work.

The [geometry and numerical links example](examples/geometry_numeric.txt) illustrates `L=length(s)`, `P=point(L/2,h)`, and `F=function(x,h*sin(x))`. Raw geometric values, expression points, reusable one-argument functions and all curve families share a single dependency graph; the inspector and source editor use the same atomic edits.

<a href="docs/assets/geometry-numeric.svg"><img src="docs/assets/geometry-numeric.svg" width="760" alt="A measured triangle linked to an expression point and a named function curve"></a>

On Windows, register the current built editor for `.gtype` files using **File → Register .gtype file type…**, or run `GraphTypeStudio.exe --register-file-association`. Registration is per-user, uses the same icon for the application and native drawings, adds GraphType to **Open with**, and assigns the fallback only if no default association exists; it leaves existing defaults untouched. Double-clicking an associated drawing launches the editor with that filename. Keep the registered executable (and its sibling engine and Qt runtime) at the same location, or register the new build again after moving it. On macOS and Linux, open a drawing by passing its path as a quoted command-line argument; automatic Finder/MIME registration is not supplied by the unpackaged build.
Drag a local `.gtype` file onto the editor. An empty untitled workspace opens it directly; otherwise choose a new window, replace after the unsaved-changes check, or append as a single undoable editable merge. **File → Append drawing…** provides the same merge without dragging.

Open **File → Examples** to start from an editable drawing. Use **Ctrl+Shift+P** to search commands or **File → Keyboard shortcuts** to see the bindings. [Development guide](docs/development.md#desktop)

## Examples

**Complete quadrilateral.** Open the native drawing and drag an endpoint of one of the four lines. The 16 in/excenters, 24 diameter circles, 16 additional triple intersections and eight eight-point circles retain their constructive relationships. The red and blue groups have radical axes through the Miquel point.

<p align="center">
<a href="docs/assets/complete_quadrilateral.svg"><img src="docs/assets/complete_quadrilateral.svg" width="760" alt="Complete quadrilateral circle configuration with two groups of circles"></a>
</p>

[complete_quadrilateral.gtype](examples/complete_quadrilateral.gtype) · [Construction and verification (Chinese)](docs/complete-quadrilateral.md) · [More examples](examples)

**Functions and independent coordinate systems.** Four independent Cartesian windows show sine, a shifted reciprocal, tangent and square root. Real expressions and adaptive sampling retain the function as one editable object and never intentionally join across detected discontinuities.

<p align="center">
<a href="docs/assets/functions.svg"><img src="docs/assets/functions.svg" width="760" alt="Four independent Cartesian function plots"></a>
</p>

[functions.gtype](examples/functions.gtype) · [Numerical source language](docs/08-language.md#可执行的数值表达式与显函数)


**Parametric and polar curves.** One editable slider drives an ellipse, rose and cardioid; a Lissajous curve illustrates non-monotone parametric plotting. Linked formula labels are generated from the same expression AST.

<p align="center">
<a href="docs/assets/curves.svg"><img src="docs/assets/curves.svg" width="760" alt="Parametric ellipse and Lissajous curves, polar rose and cardioid"></a>
</p>

[curves.gtype](examples/curves.gtype) · [Catenoid existence diagram](examples/catenoid.gtype) · [Catenoid SVG](docs/assets/catenoid.svg)

<a id="mcp"></a>

## MCP server

Configure your Model Context Protocol (MCP) client to run the built `graphtype` executable with `--mcp`, or start the server from the repository root with Cargo.

```sh
cargo run --locked -- --mcp
```

Read the revision with `scene.inspect`. Use [`scene.apply`](docs/development.md#mcp) to preview an edit, then submit it with `preview` set to `false`. Call `render.preview` to get the SVG.

## How it works

The Qt canvas and source editor share one Rust drawing model. GraphType uses the [TexType](https://github.com/texbrains/TexType/tree/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset) typesetting library for point labels, formulas and text blocks. The TexType app is optional.

If the drawing engine stops, the desktop editor tries to [restore the last confirmed drawing](docs/development.md#engine-recovery). Your source draft stays in the window. Drawing undo history starts over after a restart. The editor also autosaves the last confirmed drawing and any unapplied source draft locally; recovery opens a new editable drawing without overwriting the original.

[Development guide](docs/development.md) · <a href="docs/README.md">Design notes (Chinese)</a> · [License](LICENSE)
