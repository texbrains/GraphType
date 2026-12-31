<div align="center">

<img src="../../ui/icons/texbrains.svg" width="64" height="64" alt="">&ensp;<img src="../../ui/icons/wordmark.svg" width="207" height="54" alt="GraphType">

<h3>Graphs, done right.</h3>

<a href="https://texbrains.com/"><b>TeXBrains</b></a>&emsp;<a href="#get-started">はじめに</a>&emsp;<a href="#examples">作図例</a>&emsp;<a href="#mcp">MCP</a>&emsp;<a href="#how-it-works">仕組み</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<b>日本語</b>&emsp;<a href="README.ko.md">한국어</a>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<a href="README.fr.md">Français</a>&emsp;<a href="README.es.md">Español</a>&emsp;<a href="README.pt.md">Português</a>&emsp;<a href="README.it.md">Italiano</a>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
<a href="../assets/workspace.webp">
<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="../assets/studio.png">
  <img src="../assets/workspace.webp" width="940" alt="GraphType · 三角形の内接円と外接円">
</picture>
</a>
</p>

## 機能

<table>
<tr>
<td width="50%" valign="top">
<a href="../assets/diameter.svg"><img src="../assets/geometry.svg" width="100%" alt="動的幾何"></a><br>
<b>動的幾何</b><br>
点 M を線分 AB の中点に指定します。どちらの端点をドラッグしても、M は常に A と B の真ん中にあります。
</td>
<td width="50%" valign="top">
<a href="../../examples/triangle.txt"><img src="../assets/source.svg" width="100%" alt="ソースエディター"></a><br>
<b>ソースエディター</b><br>
円を選んで <kbd>F4</kbd> を押すと、その円の宣言に移動します。逆に、宣言をクリックすると対応する図形を選択できます。
</td>
</tr>
<tr>
<td width="50%" valign="top">
<a href="../assets/circles.svg"><img src="../assets/formats.svg" width="100%" alt="保存とエクスポート"></a><br>
<b>保存とエクスポート</b><br>
作図内容は JSON で保存できます。印刷のほか、PDF、EMF、TikZ への書き出しにも対応しています。SVG では文字のアウトライン化、編集可能なテキスト、フォントのサブセット埋め込みから選べます。
</td>
<td width="50%" valign="top">
<a href="../development.md#mcp"><img src="../assets/preview.svg" width="100%" alt="MCP サーバー"></a><br>
<b>MCP サーバー</b><br>
MCP 経由で図の内容を調べ、変更を反映する前に仕上がりを確認できます。サーバーは独立したセッションで動作します。
</td>
</tr>
</table>

<a id="get-started"></a>

## はじめに

GraphType は開発初期の段階です。デスクトップ版の表示言語は英語と簡体字中国語です。地球儀のアイコンをクリックして言語を選び、エディターを再起動してください。

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, PrintSupport, LinguistTools, Test)

```sh
git clone https://github.com/texbrains/GraphType.git
cd GraphType
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

起動 · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

ショートカットの一覧は **File → Keyboard shortcuts** で確認できます。 [開発ガイド](../development.md#desktop)

<a id="examples"></a>

## 作図例

[三角形の内接円と外接円](../../examples/triangle.txt) · [直径上に中心を持つ 2 つの円](../../examples/circles.txt)

[三角形の垂心](../../examples/orthocenter.txt) · [円外の点から引いた接線](../../examples/tangents.txt)

[三角形の中点連結定理](../../examples/midline.txt) · [相似な三角形](../../examples/similar.txt) · [円周角](../../examples/inscribed.txt) · [斜面上の物体に働く力](../../examples/incline.txt)

**Source** タブを開き、作図例を貼り付けて **Apply changes** を選びます。点 C をドラッグしてみてください。1 回の取り消しで移動前の状態に戻せます。

```text
A = (0, 0)
B = (4, 0)
C = (1, 3)

frame = triangle(A, B, C)
inner = incircle(A, B, C)
outer = circumcircle(A, B, C)
```

<a id="mcp"></a>

## MCP サーバー

MCP クライアントにビルド済みの実行ファイル `graphtype` を指定し、引数に `--mcp` を追加します。リポジトリのルートから Cargo でサーバーを起動することもできます。

```sh
cargo run --locked -- --mcp
```

`scene.inspect` で現在のリビジョンを取得し、[`scene.apply`](../development.md#mcp) で変更をプレビューしてから確定します。最後に `render.preview` で SVG を取得します。

<a id="how-it-works"></a>

## 仕組み

Qt のキャンバスとソースエディターは、Rust で実装した共通の作図モデルを使います。ラベルの組版には [TexType](https://github.com/texbrains/TexType/tree/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset) のライブラリを利用するため、TexType アプリのインストールは不要です。

[開発ガイド](../development.md) · <a href="../README.md">設計ノート（中国語）</a> · [ライセンス](../../LICENSE)
