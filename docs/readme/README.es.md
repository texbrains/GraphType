<div align="center">

<img src="../../ui/texbrains.svg" height="54" alt="">&ensp;<img src="../../ui/wordmark.svg" height="60" alt="GraphType">

**Dibujo vectorial científico** &ensp;·&ensp; <sub>de <a href="https://texbrains.com/">TeXBrains</a></sub>

<h3>Mueve un punto. Toda la construcción se ajusta.</h3>

<a href="#build">Compilación</a>&emsp;·&emsp;<a href="../../examples/">Ejemplos</a>&emsp;·&emsp;<a href="../development.md#mcp">MCP</a>&emsp;·&emsp;<a href="../README.md">Notas de diseño (en chino)</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<a href="README.ja.md">日本語</a>&emsp;<a href="README.ko.md">한국어</a>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<a href="README.fr.md">Français</a>&emsp;<b>Español</b>&emsp;<a href="README.pt.md">Português</a>&emsp;<a href="README.it.md">Italiano</a>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
  <a href="../assets/studio.png"><img src="../assets/studio.png" width="920" alt="GraphType · Dibujo vectorial científico"></a>
</p>

## Un dibujo, dos formas de editarlo

<table>
<tr>
<td width="50%" valign="top">
<img src="../assets/diameter.svg" width="100%" alt="Dibujar en el lienzo"><br>
<b>Dibujar en el lienzo</b><br>
Coloca dos puntos y selecciona «Midpoint». Usa ese punto medio como centro y traza una circunferencia que pase por cualquiera de los dos extremos.
</td>
<td width="50%" valign="top">
<img src="../assets/circles.svg" width="100%" alt="Editar el código fuente"><br>
<b>Editar el código fuente</b><br>
Añade la circunferencia interior y arrastra B o cambia sus coordenadas. Ambas circunferencias se actualizan a la vez. Con «Undo» reviertes todo el cambio en un solo paso.
</td>
</tr>
</table>

Abre la pestaña **Source** del panel derecho, pega estas declaraciones y pulsa **Apply changes**. Haz clic en la circunferencia interior para cambiar su color. Con **Locate source** puedes ir a su declaración.

```text
A = (0, 0)
B = (4, 2)
M = midpoint(A, B)
diameter = segment(A, B)
outer = circle(M, A)

N = midpoint(M, B)
inner = circle(N, B)
```

Usa **File → Save** para guardar el dibujo en JSON y seguir editándolo. También puedes exportarlo en SVG. El servidor MCP se ejecuta en su propia sesión.

<a id="build"></a>

## Compilar desde el código fuente

GraphType está en una fase temprana de desarrollo. La interfaz de escritorio está disponible en inglés y chino simplificado. Haz clic en el icono del globo terráqueo, elige el idioma y reinicia el editor.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, LinguistTools, Test)

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

Ejecutar · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

[Guía de compilación](../development.md) · [MCP](../development.md#mcp) · [AGPL-3.0](../../LICENSE)
