<div align="center">

<img src="../../ui/texbrains.svg" height="54" alt="">&ensp;<img src="../../ui/wordmark.svg" height="60" alt="GraphType">

**科研向量繪圖** &ensp;·&ensp; <sub><a href="https://texbrains.com/">TeXBrains</a> 出品</sub>

<h3>移動一個點，整幅圖隨之更新。</h3>

<a href="#build">建置</a>&emsp;·&emsp;<a href="../../examples/">範例</a>&emsp;·&emsp;<a href="../development.md#mcp">MCP</a>&emsp;·&emsp;<a href="../README.md">設計文件（中文）</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<b>繁體中文</b>&emsp;<a href="README.ja.md">日本語</a>&emsp;<a href="README.ko.md">한국어</a>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<a href="README.fr.md">Français</a>&emsp;<a href="README.es.md">Español</a>&emsp;<a href="README.pt.md">Português</a>&emsp;<a href="README.it.md">Italiano</a>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
  <a href="../assets/studio.png"><img src="../assets/studio.png" width="920" alt="GraphType · 科研向量繪圖"></a>
</p>

## 同一幅圖，兩種編輯方式

<table>
<tr>
<td width="50%" valign="top">
<img src="../assets/diameter.svg" width="100%" alt="在畫布上繪圖"><br>
<b>在畫布上繪圖</b><br>
放置兩個點，選取「中點」工具。以中點為圓心，畫一個通過任一端點的圓。
</td>
<td width="50%" valign="top">
<img src="../assets/circles.svg" width="100%" alt="編輯原始碼"><br>
<b>編輯原始碼</b><br>
加入小圓後，拖曳 B 或修改它的座標，兩個圓會同步更新。只要復原一次，就能撤回整次修改。
</td>
</tr>
</table>

在右側面板開啟 **Source** 分頁，貼上下列宣告，再按 **Apply changes**。按一下小圓的圓周即可變更顏色，按 **Locate source** 可跳到對應的宣告。

```text
A = (0, 0)
B = (4, 2)
M = midpoint(A, B)
diameter = segment(A, B)
outer = circle(M, A)

N = midpoint(M, B)
inner = circle(N, B)
```

選取 **File → Save** 即可將圖稿儲存為可編輯的 JSON，也可以匯出 SVG。MCP 伺服器在獨立的工作階段中執行。

<a id="build"></a>

## 從原始碼建置

GraphType 仍在開發初期。桌面版介面支援英文與簡體中文。按一下地球圖示，選擇語言後重新啟動編輯器。

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, LinguistTools, Test)

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

執行 · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

[建置指南](../development.md) · [MCP](../development.md#mcp) · [AGPL-3.0](../../LICENSE)
