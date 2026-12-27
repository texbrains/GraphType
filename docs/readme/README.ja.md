<div align="center">

<img src="../../ui/texbrains.svg" height="54" alt="">&ensp;<img src="../../ui/wordmark.svg" height="60" alt="GraphType">

**科学技術向けベクター作図** &ensp;·&ensp; <sub><a href="https://texbrains.com/">TeXBrains</a> が開発</sub>

<h3>点を動かすと、図形全体が連動します。</h3>

<a href="#build">ビルド</a>&emsp;·&emsp;<a href="../../examples/">作図例</a>&emsp;·&emsp;<a href="../development.md#mcp">MCP</a>&emsp;·&emsp;<a href="../README.md">設計ノート（中国語）</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<b>日本語</b>&emsp;<a href="README.ko.md">한국어</a>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<a href="README.fr.md">Français</a>&emsp;<a href="README.es.md">Español</a>&emsp;<a href="README.pt.md">Português</a>&emsp;<a href="README.it.md">Italiano</a>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
  <a href="../assets/studio.png"><img src="../assets/studio.png" width="920" alt="GraphType · 科学技術向けベクター作図"></a>
</p>

## ひとつの図を、ふたつの方法で編集

<table>
<tr>
<td width="50%" valign="top">
<img src="../assets/diameter.svg" width="100%" alt="キャンバスに描く"><br>
<b>キャンバスに描く</b><br>
2 点を置き、Midpoint を選びます。その中点を中心に、どちらかの端点を通る円を描きます。
</td>
<td width="50%" valign="top">
<img src="../assets/circles.svg" width="100%" alt="ソースを編集する"><br>
<b>ソースを編集する</b><br>
内側の円を追加して B をドラッグするか、座標を書き換えると、2 つの円が同時に更新されます。1 回の取り消しで変更全体を元に戻せます。
</td>
</tr>
</table>

右側のパネルで **Source** タブを開き、以下の宣言を貼り付けて **Apply changes** を選びます。内側の円の輪郭をクリックすると色を変更できます。**Locate source** で該当する宣言に移動できます。

```text
A = (0, 0)
B = (4, 2)
M = midpoint(A, B)
diameter = segment(A, B)
outer = circle(M, A)

N = midpoint(M, B)
inner = circle(N, B)
```

**File → Save** で図を再編集できる JSON 形式で保存できます。SVG への書き出しにも対応しています。MCP サーバーは独立したセッションで動作します。

<a id="build"></a>

## ソースからビルド

GraphType は開発初期の段階です。デスクトップ版の表示言語は英語と簡体字中国語です。地球儀のアイコンをクリックして言語を選び、エディターを再起動してください。

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, LinguistTools, Test)

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

起動 · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

[ビルドガイド](../development.md) · [MCP](../development.md#mcp) · [AGPL-3.0](../../LICENSE)
