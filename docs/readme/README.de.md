<div align="center">

<img src="../../ui/icons/texbrains.svg" width="64" height="64" alt="">&ensp;<img src="../../ui/icons/wordmark.svg" width="207" height="54" alt="GraphType">

<h3>Graphs, done right.</h3>

<a href="https://texbrains.com/"><b>TeXBrains</b></a>&emsp;<a href="#get-started">Erste&nbsp;Schritte</a>&emsp;<a href="#examples">Beispiele</a>&emsp;<a href="#mcp">MCP</a>&emsp;<a href="#how-it-works">So&nbsp;funktioniert’s</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<a href="README.ja.md">日本語</a>&emsp;<a href="README.ko.md">한국어</a>&emsp;<b>Deutsch</b>&emsp;<a href="README.fr.md">Français</a>&emsp;<a href="README.es.md">Español</a>&emsp;<a href="README.pt.md">Português</a>&emsp;<a href="README.it.md">Italiano</a>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
<a href="../assets/workspace.webp">
<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="../assets/studio.png">
  <img src="../assets/workspace.webp" width="940" alt="GraphType · Dreieck mit Inkreis und Umkreis">
</picture>
</a>
</p>

## Funktionen

<table>
<tr>
<td width="50%" valign="top">
<a href="../assets/diameter.svg"><img src="../assets/geometry.svg" width="100%" alt="Dynamische Geometrie"></a><br>
<b>Dynamische Geometrie</b><br>
Konstruiere M als Mittelpunkt der Strecke AB. Wenn du A oder B verschiebst, bleibt M genau in der Mitte.
</td>
<td width="50%" valign="top">
<a href="../../examples/triangle.txt"><img src="../assets/source.svg" width="100%" alt="Quelltexteditor"></a><br>
<b>Quelltexteditor</b><br>
Wähle einen Kreis aus und drücke <kbd>F4</kbd>, um zu seiner Deklaration zu springen. Klicke auf eine Deklaration, um die zugehörige Figur auszuwählen.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<a href="../assets/circles.svg"><img src="../assets/formats.svg" width="100%" alt="Speichern und Exportieren"></a><br>
<b>Speichern und Exportieren</b><br>
Speichere die Konstruktion als JSON. Drucke sie aus oder exportiere sie als PDF, EMF oder TikZ. Für SVG kannst du Text in Pfade umwandeln, bearbeitbar lassen oder nur die verwendeten Zeichen einbetten.
</td>
<td width="50%" valign="top">
<a href="../development.md#mcp"><img src="../assets/preview.svg" width="100%" alt="MCP-Server"></a><br>
<b>MCP-Server</b><br>
Über MCP kannst du eine Zeichnung untersuchen und Änderungen in der Vorschau prüfen, bevor du sie übernimmst. Der Server hat eine eigene Sitzung.
</td>
</tr>
</table>

<a id="get-started"></a>

## Erste Schritte

GraphType befindet sich in einer frühen Entwicklungsphase. Die Desktop-Oberfläche ist auf Englisch und in vereinfachtem Chinesisch verfügbar. Klicke auf das Globussymbol, wähle die Sprache und starte den Editor neu.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, PrintSupport, LinguistTools, Test)

```sh
git clone https://github.com/texbrains/GraphType.git
cd GraphType
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

Starten · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

Alle Tastenkürzel findest du unter **File → Keyboard shortcuts**. [Entwicklungsleitfaden](../development.md#desktop)

<a id="examples"></a>

## Beispiele

[Dreieck mit Inkreis und Umkreis](../../examples/triangle.txt) · [Zwei Kreise auf einem Durchmesser](../../examples/circles.txt)

[Höhenschnittpunkt im Dreieck](../../examples/orthocenter.txt) · [Tangenten von einem äußeren Punkt](../../examples/tangents.txt)

[Mittellinie im Dreieck](../../examples/midline.txt) · [Ähnliche Dreiecke](../../examples/similar.txt) · [Umfangswinkel](../../examples/inscribed.txt) · [Kräfte an der schiefen Ebene](../../examples/incline.txt)

Öffne **Source**, füge das Beispiel ein und wähle **Apply changes**. Ziehe C und mache die gesamte Bewegung in einem Schritt rückgängig.

```text
A = (0, 0)
B = (4, 0)
C = (1, 3)

frame = triangle(A, B, C)
inner = incircle(A, B, C)
outer = circumcircle(A, B, C)
```

<a id="mcp"></a>

## MCP-Server

Gib in deinem MCP-Client den Pfad zur kompilierten Programmdatei `graphtype` und das Argument `--mcp` an. Du kannst den Server auch mit Cargo im Stammverzeichnis des Repositorys starten.

```sh
cargo run --locked -- --mcp
```

Lies mit `scene.inspect` die aktuelle Revision aus. Prüfe und übernimm die Änderungen mit [`scene.apply`](../development.md#mcp). Rufe anschließend die SVG-Datei mit `render.preview` ab.

<a id="how-it-works"></a>

## So funktioniert’s

Die Qt-Zeichenfläche und der Quelltexteditor nutzen dasselbe Zeichenmodell in Rust. Für den Satz der Beschriftungen nutzt GraphType die Bibliothek von [TexType](https://github.com/texbrains/TexType/tree/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset). Die TexType-App ist optional.

[Entwicklungsleitfaden](../development.md) · <a href="../README.md">Entwurfsnotizen (Chinesisch)</a> · [Lizenz](../../LICENSE)
