<div align="center">

<img src="../../ui/icons/texbrains.svg" width="64" height="64" alt="">&ensp;<img src="../../ui/icons/wordmark.svg" width="207" height="54" alt="GraphType">

<h3>Graphs, done right.</h3>

<a href="https://texbrains.com/"><b>TeXBrains</b></a>&emsp;<a href="#get-started">快速开始</a>&emsp;<a href="#examples">示例</a>&emsp;<a href="#mcp">MCP</a>&emsp;<a href="#how-it-works">工作原理</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<b>简体中文</b>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<a href="README.ja.md">日本語</a>&emsp;<a href="README.ko.md">한국어</a>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<a href="README.fr.md">Français</a>&emsp;<a href="README.es.md">Español</a>&emsp;<a href="README.pt.md">Português</a>&emsp;<a href="README.it.md">Italiano</a>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
<a href="../assets/workspace-zh.webp">
<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="../assets/studio-zh.png">
  <img src="../assets/workspace-zh.webp" width="940" alt="GraphType · 三角形的内切圆与外接圆">
</picture>
</a>
</p>

## 功能

<table>
<tr>
<td width="50%" valign="top">
<a href="../assets/diameter.svg"><img src="../assets/geometry.svg" width="100%" alt="动态几何"></a><br>
<b>动态几何</b><br>
作出线段 AB 的中点 M，给 AB 标上长度。拖动端点，中点和长度读数同步更新。
</td>
<td width="50%" valign="top">
<a href="../../examples/triangle.txt"><img src="../assets/source.svg" width="100%" alt="源码编辑"></a><br>
<b>源码编辑</b><br>
选中圆，按 <kbd>F4</kbd> 跳到对应声明。单击声明行，也能在画布上选中这个圆。
</td>
</tr>
<tr>
<td width="50%" valign="top">
<a href="../assets/circles.svg"><img src="../assets/formats.svg" width="100%" alt="保存与导出"></a><br>
<b>保存与导出</b><br>
将构造关系和样式保存为 <code>.gtype</code> 图稿。可直接打印、另存原生纸面 PDF，或导出支持普通文字及已映射数学字形选择和检索的 PDF（TrueType 与 CID CFF 字体子集）、EMF 和 TikZ 源码。支持图稿级 Computer Modern 与 Times 数学字体预设。<a href="../05-publishing.md#字体与文字交付">导出 SVG</a> 时可选择文字转轮廓、保留可编辑文字或嵌入字体子集。
</td>
<td width="50%" valign="top">
<a href="../development.md#mcp"><img src="../assets/preview.svg" width="100%" alt="MCP 服务"></a><br>
<b>MCP 服务</b><br>
通过 MCP 查看图稿、预览修改并确认应用。服务器与桌面编辑器各自使用独立会话。
</td>
</tr>
</table>

<a id="get-started"></a>

## 快速开始

GraphType 是 TeXBrains 旗下的科研绘图编辑器，目前处于开发初期。桌面端支持英文和简体中文。单击地球图标即可即时切换语言，无需重启，不丢失图稿历史。

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, PrintSupport, LinguistTools, Test)

本地可使用 Qt 6.12 LTS 的任一补丁版本。三平台 CI 固定使用 Qt 6.12.1。Windows 请在与 Qt 套件匹配的 MSVC 开发环境中构建，并把该套件的 `bin` 目录加入 PATH。如果 CMake 找不到 Qt，在以 `cmake -S` 开头的配置命令末尾加上 `-DCMAKE_PREFIX_PATH=<Qt 套件目录>`。

```sh
git clone https://github.com/texbrains/GraphType.git
cd GraphType
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

运行 · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

首次启动默认使用英文。可用 `--language zh_CN` 或 `--language en` 指定本次界面语言。

自由画布不受参考图纸边界限制。可搜索并折叠对象分组、折叠源码章节与属性，按 `F` 适配图形视图，或切换图纸预览。支持临时网格与几何吸附、智能辅助线、六种对齐和等中心／等边缘间隙分布。导出可选自动、当前视图、原始图纸或自定义范围，指定实际尺寸或固定文档比例尺，并在软件内一站式选择打印机、实时预览与打印。[工作区指南](../workspace.md)

通过「数学…」面板或源码可创建标量表达式 `a=scalar(2)`、独立坐标系 `cs=coords(O,-6,6,-4,4,1,1)` 与显函数图 `f=plot(cs,a*sin(x),-6,6)`。自适应采样结合区间检查处理无定义区间与间断；原生图稿保留可编辑表达式而不是采样点。参见[函数示例](../../examples/functions.gtype)及[数值语言](../08-language.md#可执行的数值表达式与显函数)。也可通过数学面板创建 `slider`、`parametric`、`polar` 与 `curvelabel`，在属性区直接拖动参数、编辑表达式和定义域并预览实际数学排版。极坐标曲线绘于直角坐标系，独立极坐标网格仍待实现。

[几何与数值联动示例](../../examples/geometry_numeric.txt) 展示 `L=length(s)`、`P=point(L/2,h)`、`F=function(x,h*sin(x))`。原始几何数值、表达式点、可复用一元函数与各类曲线共享同一依赖图，数学面板、属性与源码共用原子编辑事务。

<a href="../assets/geometry-numeric.svg"><img src="../assets/geometry-numeric.svg" width="760" alt="三角形原始测量、表达式点与命名函数曲线联动"></a>

Windows 下可在「文件 → 注册 .gtype 文件关联…」注册当前程序及其同款软件图标（也可运行 `GraphTypeStudio.exe --register-file-association`）。双击关联的图稿直接打开；如果已有默认应用，由系统「打开方式」选择。拖入 `.gtype` 文件可打开到空白画布，或选择新窗口、替换当前图稿、追加到当前图稿；文件菜单也提供「追加图稿…」。追加保留双方的可编辑构造与样式，自动重命名冲突对象，并支持一次撤销。

从「文件 → 示例库」打开可编辑的图稿，按 `Ctrl+Shift+P` 搜索命令。在「文件 → 快捷键」中查看[常用键位](../assets/shortcuts-zh.png)。

<a id="examples"></a>

## 完全四边形圆系

打开原生图稿，拖动四条直线的任一端点。16 个内旁心、24 个直径圆、16 个额外三重交点和 8 个八点圆保持真实构造关系；蓝、红两组圆的等幂轴通过米克尔点。

<p align="center">
<a href="../assets/complete_quadrilateral.svg"><img src="../assets/complete_quadrilateral.svg" width="760" alt="完全四边形圆系"></a>
</p>

[complete_quadrilateral.gtype](../../examples/complete_quadrilateral.gtype) · [几何构造与验收](../complete-quadrilateral.md) · [其他示例](../../examples)

### 函数与独立坐标系

四个坐标系分别绘制正弦、偏移极点的有理函数、正切与平方根。曲线由实数表达式生成，通过区间分析和自适应采样避免越过间断点连接。每个函数图只占用一个可编辑对象。

<p align="center">
<a href="../assets/functions.svg"><img src="../assets/functions.svg" width="760" alt="四个独立坐标系的函数图"></a>
</p>

[functions.gtype](../../examples/functions.gtype) · [数值语言](../08-language.md#可执行的数值表达式与显函数)


### 参数曲线、极坐标与联动参数

一个滑块驱动椭圆、玫瑰线与心形线，另外展示 Lissajous 曲线；数学公式标注引用曲线 AST，修改表达式自动重排。

<p align="center">
<a href="../assets/curves.svg"><img src="../assets/curves.svg" width="760" alt="参数曲线与极坐标曲线"></a>
</p>

[curves.gtype](../../examples/curves.gtype) · [悬链面存在性示例](../../examples/catenoid.gtype) · [悬链面 SVG](../assets/catenoid.svg)

<a id="mcp"></a>

## MCP 服务

在 MCP 客户端中指定编译好的 `graphtype` 可执行文件，并添加 `--mcp` 参数。也可以在仓库根目录用 Cargo 启动服务。

```sh
cargo run --locked -- --mcp
```

用 `scene.inspect` 读取修订号，通过 [`scene.apply`](../development.md#mcp) 预览修改。确认后将 `preview` 改为 `false` 再次提交，最后调用 `render.preview` 获取 SVG。

<a id="how-it-works"></a>

## 工作原理

Qt 画布与源码编辑器共用一份 Rust 图稿模型。点名、公式和文本块由 [TexType](https://github.com/texbrains/TexType/tree/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset) 排版库绘制，无需安装 TexType 应用。

绘图引擎意外退出时，桌面端会尝试[重启并恢复最近确认的图稿](../workspace.md#引擎重启与离线另存)。尚未应用的源码保留在窗口中，图稿的撤销历史从恢复后重新开始。

`.gtype` 图稿采用 UTF-8 编码的 JSON。GraphType 在本机自动保存最近确认的图稿和未应用的源码草稿。应用意外退出后，下次启动时可以恢复并另存为新文件。

[开发指南](../development.md) · [MCP 调用示例](../06-mcp.md) · <a href="../README.md">设计文档</a> · [许可证](../../LICENSE)
