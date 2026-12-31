<div align="center">

<img src="../../ui/icons/texbrains.svg" width="64" height="64" alt="">&ensp;<img src="../../ui/icons/wordmark.svg" width="207" height="54" alt="GraphType">

<h3>Graphs, done right.</h3>

<a href="https://texbrains.com/"><b>TeXBrains</b></a>&emsp;<a href="#get-started">快速開始</a>&emsp;<a href="#examples">範例</a>&emsp;<a href="#mcp">MCP</a>&emsp;<a href="#how-it-works">運作原理</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<b>繁體中文</b>&emsp;<a href="README.ja.md">日本語</a>&emsp;<a href="README.ko.md">한국어</a>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<a href="README.fr.md">Français</a>&emsp;<a href="README.es.md">Español</a>&emsp;<a href="README.pt.md">Português</a>&emsp;<a href="README.it.md">Italiano</a>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
<a href="../assets/workspace.webp">
<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="../assets/studio.png">
  <img src="../assets/workspace.webp" width="940" alt="GraphType · 三角形的內切圓與外接圓">
</picture>
</a>
</p>

## 功能

<table>
<tr>
<td width="50%" valign="top">
<a href="../assets/diameter.svg"><img src="../assets/geometry.svg" width="100%" alt="動態幾何"></a><br>
<b>動態幾何</b><br>
將 M 設為線段 AB 的中點。無論拖曳哪個端點，M 都會保持在正中央。
</td>
<td width="50%" valign="top">
<a href="../../examples/triangle.txt"><img src="../assets/source.svg" width="100%" alt="原始碼編輯"></a><br>
<b>原始碼編輯</b><br>
選取圓後按 <kbd>F4</kbd>，即可跳到對應的宣告。按一下宣告，也能選取對應的圖形。
</td>
</tr>
<tr>
<td width="50%" valign="top">
<a href="../assets/circles.svg"><img src="../assets/formats.svg" width="100%" alt="儲存與匯出"></a><br>
<b>儲存與匯出</b><br>
將作圖步驟儲存為 JSON，方便日後修改。可直接列印，或匯出 PDF、EMF 和 TikZ 原始碼。匯出 SVG 時可選擇文字轉外框、保留可編輯文字或內嵌字型子集。
</td>
<td width="50%" valign="top">
<a href="../development.md#mcp"><img src="../assets/preview.svg" width="100%" alt="MCP 伺服器"></a><br>
<b>MCP 伺服器</b><br>
透過 MCP 檢視圖稿，先預覽修改結果，再決定是否套用。伺服器使用獨立的工作階段。
</td>
</tr>
</table>

<a id="get-started"></a>

## 快速開始

GraphType 仍在開發初期。桌面版介面支援英文與簡體中文。按一下地球圖示，選擇語言後重新啟動編輯器。

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, PrintSupport, LinguistTools, Test)

```sh
git clone https://github.com/texbrains/GraphType.git
cd GraphType
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

執行 · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

開啟 **File → Keyboard shortcuts** 即可查看快速鍵。 [開發指南](../development.md#desktop)

<a id="examples"></a>

## 範例

[三角形的內切圓與外接圓](../../examples/triangle.txt) · [沿直徑作兩個圓](../../examples/circles.txt)

[三角形的垂心](../../examples/orthocenter.txt) · [過圓外一點作切線](../../examples/tangents.txt)

[三角形中位線](../../examples/midline.txt) · [相似三角形](../../examples/similar.txt) · [圓周角](../../examples/inscribed.txt) · [斜面受力圖](../../examples/incline.txt)

開啟 **Source** 分頁，貼上範例，再按 **Apply changes**。試著拖曳 C，只要復原一次就能讓 C 回到原位。

```text
A = (0, 0)
B = (4, 0)
C = (1, 3)

frame = triangle(A, B, C)
inner = incircle(A, B, C)
outer = circumcircle(A, B, C)
```

<a id="mcp"></a>

## MCP 伺服器

在 MCP 用戶端指定建置完成的 `graphtype` 執行檔，並加上 `--mcp` 引數。也可以在專案根目錄用 Cargo 啟動伺服器。

```sh
cargo run --locked -- --mcp
```

先用 `scene.inspect` 讀取目前的修訂編號，再用 [`scene.apply`](../development.md#mcp) 預覽並提交修改，最後用 `render.preview` 取得 SVG。

<a id="how-it-works"></a>

## 運作原理

Qt 畫布與原始碼編輯器共用同一個 Rust 繪圖模型。GraphType 使用 [TexType](https://github.com/texbrains/TexType/tree/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset) 排版函式庫排印標籤，不必另外安裝 TexType 應用程式。

[開發指南](../development.md) · <a href="../README.md">設計文件（中文）</a> · [授權條款](../../LICENSE)
