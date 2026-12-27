<div align="center">

<img src="../../ui/texbrains.svg" height="54" alt="">&ensp;<img src="../../ui/wordmark.svg" height="60" alt="GraphType">

**Wissenschaftliche Vektorgrafik** &ensp;·&ensp; <sub>von <a href="https://texbrains.com/">TeXBrains</a></sub>

<h3>Verschiebe einen Punkt. Die gesamte Konstruktion passt sich an.</h3>

<a href="#build">Kompilieren</a>&emsp;·&emsp;<a href="../../examples/">Beispiele</a>&emsp;·&emsp;<a href="../development.md#mcp">MCP</a>&emsp;·&emsp;<a href="../README.md">Entwurfsnotizen (Chinesisch)</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<a href="README.ja.md">日本語</a>&emsp;<a href="README.ko.md">한국어</a>&emsp;<b>Deutsch</b>&emsp;<a href="README.fr.md">Français</a>&emsp;<a href="README.es.md">Español</a>&emsp;<a href="README.pt.md">Português</a>&emsp;<a href="README.it.md">Italiano</a>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
  <a href="../assets/studio.png"><img src="../assets/studio.png" width="920" alt="GraphType · Wissenschaftliche Vektorgrafik"></a>
</p>

## Eine Zeichnung, zwei Bearbeitungswege

<table>
<tr>
<td width="50%" valign="top">
<img src="../assets/diameter.svg" width="100%" alt="Auf der Zeichenfläche zeichnen"><br>
<b>Auf der Zeichenfläche zeichnen</b><br>
Setze zwei Punkte und wähle „Midpoint“. Zeichne um diesen Mittelpunkt einen Kreis durch einen der beiden Endpunkte.
</td>
<td width="50%" valign="top">
<img src="../assets/circles.svg" width="100%" alt="Quelltext bearbeiten"><br>
<b>Quelltext bearbeiten</b><br>
Ergänze den inneren Kreis und ziehe B oder ändere seine Koordinaten. Beide Kreise passen sich an. Mit „Undo“ nimmst du die gesamte Änderung zurück.
</td>
</tr>
</table>

Öffne rechts den Tab **Source**, füge die folgenden Deklarationen ein und wähle **Apply changes**. Klicke auf die Linie des inneren Kreises, um seine Farbe zu ändern. Mit **Locate source** springst du zu seiner Deklaration.

```text
A = (0, 0)
B = (4, 2)
M = midpoint(A, B)
diameter = segment(A, B)
outer = circle(M, A)

N = midpoint(M, B)
inner = circle(N, B)
```

Mit **File → Save** speicherst du die Zeichnung als bearbeitbare JSON-Datei. Du kannst sie auch als SVG exportieren. Der MCP-Server läuft in einer eigenen Sitzung.

<a id="build"></a>

## Aus dem Quellcode kompilieren

GraphType befindet sich in einer frühen Entwicklungsphase. Die Desktop-Oberfläche ist auf Englisch und in vereinfachtem Chinesisch verfügbar. Klicke auf das Globussymbol, wähle die Sprache und starte den Editor neu.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, LinguistTools, Test)

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

Starten · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

[Build-Anleitung](../development.md) · [MCP](../development.md#mcp) · [AGPL-3.0](../../LICENSE)
