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
Construct the midpoint M of segment AB. Moving either endpoint keeps M halfway between A and B.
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
Save the editable drawing as JSON. Print it or export PDF, EMF or TikZ. For <a href="docs/development.md#publication-from-a-desktop-session">SVG</a>, choose text outlines, editable text or embedded font subsets.
</td>
<td width="50%" valign="top">
<a href="docs/development.md#mcp"><img src="docs/assets/preview.svg" width="100%" alt="MCP server"></a><br>
<b>MCP server</b><br>
Inspect a drawing and preview edits before applying them. The MCP server runs in a separate session.
</td>
</tr>
</table>

## Get started

GraphType is a scientific drawing editor in early development. The desktop app supports English and Simplified Chinese. To switch, click the globe icon, choose a language and restart the editor.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, PrintSupport, LinguistTools, Test)

```sh
git clone https://github.com/texbrains/GraphType.git
cd GraphType
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

Run · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

Open **File → Examples** to start from an editable drawing. Use **Ctrl+Shift+P** to search commands or **File → Keyboard shortcuts** to see the bindings. [Development guide](docs/development.md#desktop)

## Examples

[Triangle with incircle and circumcircle](examples/triangle.txt) · [Two circles on a diameter](examples/circles.txt)

[Orthocenter of a triangle](examples/orthocenter.txt) · [Tangents from an external point](examples/tangents.txt)

[Triangle midline](examples/midline.txt) · [Similar triangles](examples/similar.txt) · [Inscribed angle](examples/inscribed.txt) · [Forces on an incline](examples/incline.txt)

Open **Source**, paste the example and choose **Apply changes**. Drag C, then undo the move in one step.

```text
A = (0, 0)
B = (4, 0)
C = (1, 3)

frame = triangle(A, B, C)
inner = incircle(A, B, C)
outer = circumcircle(A, B, C)
```

<a id="mcp"></a>

## MCP server

Configure your Model Context Protocol (MCP) client to run the built `graphtype` executable with `--mcp`, or start the server from the repository root with Cargo.

```sh
cargo run --locked -- --mcp
```

Read the revision with `scene.inspect`. Use [`scene.apply`](docs/development.md#mcp) to preview an edit, then submit it with `preview` set to `false`. Call `render.preview` to get the SVG.

## How it works

The Qt canvas and source editor share one Rust drawing model. GraphType uses the [TexType](https://github.com/texbrains/TexType/tree/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset) typesetting library for point labels, formulas and text blocks. The TexType app is optional.

[Development guide](docs/development.md) · <a href="docs/README.md">Design notes (Chinese)</a> · [License](LICENSE)
