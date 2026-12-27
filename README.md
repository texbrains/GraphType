<div align="center">

<img src="ui/texbrains.svg" height="54" alt="">&ensp;<img src="ui/wordmark.svg" height="60" alt="GraphType">

**Scientific vector drawing** &ensp;·&ensp; <sub>by <a href="https://texbrains.com/">TeXBrains</a></sub>

<h3>Move a point. The whole construction follows.</h3>

<a href="#build">Build</a>&emsp;·&emsp;<a href="examples/">Examples</a>&emsp;·&emsp;<a href="docs/development.md#mcp">MCP</a>&emsp;·&emsp;<a href="docs/README.md">Design notes (Chinese)</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](docs/development.md)

<sub><b>English</b>&emsp;<a href="docs/readme/README.zh-CN.md">简体中文</a>&emsp;<a href="docs/readme/README.zh-Hant.md">繁體中文</a>&emsp;<a href="docs/readme/README.ja.md">日本語</a>&emsp;<a href="docs/readme/README.ko.md">한국어</a>&emsp;<a href="docs/readme/README.de.md">Deutsch</a>&emsp;<a href="docs/readme/README.fr.md">Français</a>&emsp;<a href="docs/readme/README.es.md">Español</a>&emsp;<a href="docs/readme/README.pt.md">Português</a>&emsp;<a href="docs/readme/README.it.md">Italiano</a>&emsp;<a href="docs/readme/README.sv.md">Svenska</a></sub>

</div>

<p align="center">
  <a href="docs/assets/studio.png"><img src="docs/assets/studio.png" width="920" alt="GraphType · Scientific vector drawing"></a>
</p>

## One drawing, two ways to edit

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/assets/diameter.svg" width="100%" alt="Draw on the canvas"><br>
<b>Draw on the canvas</b><br>
Place two points and select Midpoint. Use the midpoint as the center of a circle through either endpoint.
</td>
<td width="50%" valign="top">
<img src="docs/assets/circles.svg" width="100%" alt="Edit the source"><br>
<b>Edit the source</b><br>
Add the inner circle, then drag B or change its coordinates. Both circles follow. One undo reverses the edit.
</td>
</tr>
</table>

Open the **Source** tab in the right panel, paste the declarations below and choose **Apply changes**. Click the outline of the inner circle to change its color. **Locate source** takes you to its declaration.

```text
A = (0, 0)
B = (4, 2)
M = midpoint(A, B)
diameter = segment(A, B)
outer = circle(M, A)

N = midpoint(M, B)
inner = circle(N, B)
```

Choose **File → Save** to keep the drawing editable as JSON, or export SVG. The MCP server runs in a separate session.

<a id="build"></a>

## Build from source

GraphType is in early development. The desktop interface supports English and Simplified Chinese. To switch, click the globe icon, choose a language and restart the editor.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, LinguistTools, Test)

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

Run · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

[Build guide](docs/development.md) · [MCP](docs/development.md#mcp) · [AGPL-3.0](LICENSE)
