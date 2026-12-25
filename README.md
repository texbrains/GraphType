# GraphType

GraphType 是面向 Windows、macOS 和 Linux 的独立科研矢量绘图编辑器。第零阶段先打通从空白页、几何构造、手工调整到保存重开的编辑过程。[产品设计书](docs/README.md)记录数学绘图、仿真、工程数据与出版的后续方向。

## 画一幅能继续修改的图

选择「点」，在画布上放置两个点 A、B。选择「中点」依次点击 A、B，再选择「圆」，先点中点 M，再点 A。按 Esc 返回选择工具。拖动 B，M 与圆会一起移动，撤销一次即可恢复。

也可以在源码区输入下面的内容，按「应用修改」。更多构造见[绘图语言](docs/08-language.md)和[三角形示例](examples/triangle.txt)。

```text
A = (0, 0)
B = (4, 0)
M = midpoint(A, B)
s = segment(A, B)
c = circle(M, A)
```

- 源码未应用时保留上次有效画面。使用「重命名」可同步更新引用并保留颜色。直接在源码中更换名称会产生新对象。
- 放点或拖动后取景固定，使用「适配画布」重新取景。保存为 UTF-8 JSON 可继续编辑。导出 SVG 使用画布当前构图，点名通过 TexType 的排版库绘成矢量路径。
- 目前支持点、中点、线段、圆、三角形、内切圆和外接圆。通用表达式、科学计算、三维、TikZ、打印和办公软件集成仍在设计中。

## 从源码构建

桌面端需要支持 C++23 的编译器、CMake 3.24 或更高版本、Qt 6.4 或更高版本的 Widgets 与 Svg 开发组件，以及稳定版 Rust 工具链。Windows 使用与 Qt 套件匹配的 MSVC 开发环境。首次构建会按 [Cargo.lock](Cargo.lock) 下载依赖，包含 [TexType 排版库](https://github.com/texbrains/TexType/tree/4624cc4e3e95adb49c8b64b0ef3977501dcd86f7/core/typeset)。运行时无需启动 TexType。

三平台 CI 使用 Qt 6.10.2。使用 macOS 26 SDK 时建议选用同一版本。Qt 6.8.3 的 [OpenGL 构建配置](https://github.com/qt/qtbase/blob/v6.8.3/cmake/FindWrapOpenGL.cmake)会在链接时寻找 AGL，[Qt 6.10.2](https://github.com/qt/qtbase/blob/v6.10.2/cmake/FindWrapOpenGL.cmake) 已移除这项依赖。

在仓库根目录执行以下命令。如果 CMake 找不到 Qt，在配置命令末尾添加 `-DCMAKE_PREFIX_PATH=<Qt 套件目录>`。

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

从 `build/rust/release/` 运行 `GraphTypeStudio`。Windows 运行 `GraphTypeStudio.exe`，并让 Qt 的 `bin` 目录位于 PATH。桌面程序会启动同一目录中的 `graphtype` 引擎。[三平台构建检查](.github/workflows/check.yml)使用同一份 CMake 工程。

## 单独运行核心与自动化

Rust 库负责图稿、依赖求值、撤销和 SVG。以下检查无需安装 Qt。

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

`cargo run --locked -- --mcp` 在标准输入输出上启动独立的 [MCP 会话](docs/06-mcp.md)。`--session` 是桌面程序的内部通信入口。两个入口共用[编辑核心](src/model.rs)，各自持有图稿和撤销历史，暂不跨进程同步。
