<div align="center">

<img src="../../ui/icons/texbrains.svg" width="64" height="64" alt="">&ensp;<img src="../../ui/icons/wordmark.svg" width="207" height="54" alt="GraphType">

<h3>Graphs, done right.</h3>

<a href="https://texbrains.com/"><b>TeXBrains</b></a>&emsp;<a href="#get-started">Primeros&nbsp;pasos</a>&emsp;<a href="#examples">Ejemplo</a>&emsp;<a href="#mcp">MCP</a>&emsp;<a href="#how-it-works">Cómo&nbsp;funciona</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<a href="README.ja.md">日本語</a>&emsp;<a href="README.ko.md">한국어</a>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<a href="README.fr.md">Français</a>&emsp;<b>Español</b>&emsp;<a href="README.pt.md">Português</a>&emsp;<a href="README.it.md">Italiano</a>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
<a href="../assets/workspace.webp">
<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="../assets/studio.png">
  <img src="../assets/workspace.webp" width="940" alt="GraphType · Triángulo y circunferencias inscrita y circunscrita">
</picture>
</a>
</p>

## Funciones

<table>
<tr>
<td width="50%" valign="top">
<a href="../assets/diameter.svg"><img src="../assets/geometry.svg" width="100%" alt="Geometría dinámica"></a><br>
<b>Geometría dinámica</b><br>
Construye M como punto medio del segmento AB. Al arrastrar cualquiera de los extremos, M se mantiene a la misma distancia de ambos.
</td>
<td width="50%" valign="top">
<a href="../../examples/triangle.txt"><img src="../assets/source.svg" width="100%" alt="Editor de código"></a><br>
<b>Editor de código</b><br>
Selecciona una circunferencia y pulsa <kbd>F4</kbd> para ir a su declaración. Haz clic en una declaración para seleccionar la figura correspondiente.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<a href="../assets/circles.svg"><img src="../assets/formats.svg" width="100%" alt="Guardado y exportación"></a><br>
<b>Guardado y exportación</b><br>
Guarda la construcción y sus estilos en un archivo <code>.gtype</code>. Imprímela o expórtala en PDF, EMF o TikZ. En SVG puedes convertir el texto en trazados, mantenerlo editable o incrustar solo los glifos utilizados.
</td>
<td width="50%" valign="top">
<a href="../development.md#mcp"><img src="../assets/preview.svg" width="100%" alt="Servidor MCP"></a><br>
<b>Servidor MCP</b><br>
Usa MCP para examinar el dibujo y previsualizar los cambios antes de aplicarlos. El servidor tiene su propia sesión.
</td>
</tr>
</table>

<a id="get-started"></a>

## Primeros pasos

GraphType está en una fase temprana de desarrollo. La interfaz de escritorio está disponible en inglés y chino simplificado. Haz clic en el icono del globo terráqueo y elige el idioma. El cambio es inmediato, sin reiniciar.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, PrintSupport, LinguistTools, Test)

```sh
git clone https://github.com/texbrains/GraphType.git
cd GraphType
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

Ejecutar · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

Abre **File → Keyboard shortcuts** para consultar los atajos de teclado. [Guía de desarrollo](../development.md#desktop)

<a id="examples"></a>

## Cuadrilátero completo

Abre el dibujo nativo y arrastra un extremo de una de las cuatro rectas. Los 16 incentros y excentros, 24 circunferencias de diámetro, 16 intersecciones triples adicionales y ocho círculos de ocho puntos conservan sus relaciones geométricas.

<p align="center">
<a href="../assets/complete_quadrilateral.svg"><img src="../assets/complete_quadrilateral.svg" width="760" alt="Cuadrilátero completo"></a>
</p>

[complete_quadrilateral.gtype](../../examples/complete_quadrilateral.gtype) · [Construcción y verificación (en chino)](../complete-quadrilateral.md) · [Otros ejemplos](../../examples)

<a id="mcp"></a>

## Servidor MCP

Configura tu cliente MCP con la ruta al ejecutable `graphtype` que has compilado y el argumento `--mcp`. También puedes iniciar el servidor con Cargo desde la raíz del repositorio.

```sh
cargo run --locked -- --mcp
```

Consulta la revisión con `scene.inspect`, previsualiza y confirma los cambios con [`scene.apply`](../development.md#mcp) y solicita el SVG con `render.preview`.

<a id="how-it-works"></a>

## Cómo funciona

El lienzo de Qt y el editor de código comparten un modelo de dibujo escrito en Rust. GraphType usa la biblioteca de composición tipográfica de [TexType](https://github.com/texbrains/TexType/tree/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset) para las etiquetas. La aplicación TexType es opcional.

Los archivos `.gtype` contienen JSON codificado en UTF-8. GraphType guarda automáticamente en tu equipo la última versión confirmada del dibujo y el borrador del código fuente pendiente de aplicar. Si la aplicación se cierra de forma inesperada, al volver a abrirla puedes recuperar tu trabajo y guardarlo en otro archivo.

[Guía de desarrollo](../development.md) · <a href="../README.md">Notas de diseño (en chino)</a> · [Licencia](../../LICENSE)
