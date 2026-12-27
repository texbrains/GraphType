<div align="center">

<img src="../../ui/texbrains.svg" height="54" alt="">&ensp;<img src="../../ui/wordmark.svg" height="60" alt="GraphType">

**科研矢量绘图** &ensp;·&ensp; <sub><a href="https://texbrains.com/">TeXBrains</a> 出品</sub>

<h3>移动一个点，整幅图随之更新。</h3>

<a href="#build">构建</a>&emsp;·&emsp;<a href="../../examples/">示例</a>&emsp;·&emsp;<a href="../development.md#mcp">MCP</a>&emsp;·&emsp;<a href="../README.md">设计文档</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<b>简体中文</b>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<a href="README.ja.md">日本語</a>&emsp;<a href="README.ko.md">한국어</a>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<a href="README.fr.md">Français</a>&emsp;<a href="README.es.md">Español</a>&emsp;<a href="README.pt.md">Português</a>&emsp;<a href="README.it.md">Italiano</a>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
  <a href="../assets/studio-zh.png"><img src="../assets/studio-zh.png" width="920" alt="GraphType · 科研矢量绘图"></a>
</p>

## 同一幅图，两种编辑方式

<table>
<tr>
<td width="50%" valign="top">
<img src="../assets/diameter.svg" width="100%" alt="在画布上绘图"><br>
<b>在画布上绘图</b><br>
放置两个点，选择「中点」工具。以中点为圆心，画一个经过任一端点的圆。
</td>
<td width="50%" valign="top">
<img src="../assets/circles.svg" width="100%" alt="编辑源码"><br>
<b>编辑源码</b><br>
添加小圆后，拖动 B 或修改它的坐标，两个圆会同步更新。撤销一次即可还原整次修改。
</td>
</tr>
</table>

打开右栏的「源码」标签页，粘贴下方声明并单击「应用修改」。点选小圆的圆周后，可以在右栏改色，也可以用「定位源码」跳到对应的声明。

```text
A = (0, 0)
B = (4, 2)
M = midpoint(A, B)
diameter = segment(A, B)
outer = circle(M, A)

N = midpoint(M, B)
inner = circle(N, B)
```

选择「文件 → 保存」可将图稿存为可编辑的 JSON，也可以导出 SVG。MCP 服务器在独立会话中运行。

<a id="build"></a>

## 从源码构建

GraphType 处于开发初期。桌面界面支持英文和简体中文。单击地球图标，选择语言后重启编辑器即可生效。

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, LinguistTools, Test)

本地可使用 Qt 6.12 LTS 的任一补丁版本。三平台 CI 固定使用 Qt 6.12.1。Windows 请在与 Qt 套件匹配的 MSVC 开发环境中构建，并把该套件的 `bin` 目录加入 PATH。如果 CMake 找不到 Qt，在第一条命令末尾加上 `-DCMAKE_PREFIX_PATH=<Qt 套件目录>`。

首次构建会下载 [TexType 排版库](https://github.com/texbrains/TexType/tree/4624cc4e3e95adb49c8b64b0ef3977501dcd86f7/core/typeset)等依赖。运行时无需启动 TexType。

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

运行 · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

首次启动默认使用英文。也可以通过 `--language zh_CN` 或 `--language en` 只指定本次界面语言。引擎测试和独立 MCP 服务无需安装 Qt。

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo run --locked -- --mcp
```

[构建指南](../development.md) · [MCP 调用示例](../06-mcp.md) · [AGPL-3.0](../../LICENSE)
