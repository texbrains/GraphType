<div align="center">

<img src="../../ui/texbrains.svg" height="54" alt="">&ensp;<img src="../../ui/wordmark.svg" height="60" alt="GraphType">

**Vetenskaplig vektorgrafik** &ensp;·&ensp; <sub>av <a href="https://texbrains.com/">TeXBrains</a></sub>

<h3>Flytta en punkt. Hela konstruktionen följer med.</h3>

<a href="#build">Bygg</a>&emsp;·&emsp;<a href="../../examples/">Exempel</a>&emsp;·&emsp;<a href="../development.md#mcp">MCP</a>&emsp;·&emsp;<a href="../README.md">Designanteckningar (på kinesiska)</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<a href="README.ja.md">日本語</a>&emsp;<a href="README.ko.md">한국어</a>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<a href="README.fr.md">Français</a>&emsp;<a href="README.es.md">Español</a>&emsp;<a href="README.pt.md">Português</a>&emsp;<a href="README.it.md">Italiano</a>&emsp;<b>Svenska</b></sub>

</div>

<p align="center">
  <a href="../assets/studio.png"><img src="../assets/studio.png" width="920" alt="GraphType · Vetenskaplig vektorgrafik"></a>
</p>

## En ritning, två sätt att redigera

<table>
<tr>
<td width="50%" valign="top">
<img src="../assets/diameter.svg" width="100%" alt="Rita på ritytan"><br>
<b>Rita på ritytan</b><br>
Placera ut två punkter och välj ”Midpoint”. Rita en cirkel med mittpunkten som centrum så att den går genom en av ändpunkterna.
</td>
<td width="50%" valign="top">
<img src="../assets/circles.svg" width="100%" alt="Redigera källkoden"><br>
<b>Redigera källkoden</b><br>
Lägg till den inre cirkeln. Dra i B eller ändra punktens koordinater. Båda cirklarna uppdateras samtidigt. Med ”Undo” återställer du hela ändringen i ett steg.
</td>
</tr>
</table>

Öppna fliken **Source** i panelen till höger, klistra in deklarationerna nedan och välj **Apply changes**. Klicka på den inre cirkelns kontur för att ändra färg. Med **Locate source** går du till cirkelns deklaration.

```text
A = (0, 0)
B = (4, 2)
M = midpoint(A, B)
diameter = segment(A, B)
outer = circle(M, A)

N = midpoint(M, B)
inner = circle(N, B)
```

Välj **File → Save** för att spara ritningen som en redigerbar JSON-fil. Du kan också exportera den som SVG. MCP-servern körs i en egen session.

<a id="build"></a>

## Bygg från källkoden

GraphType är i ett tidigt utvecklingsskede. Skrivbordsappen finns på engelska och förenklad kinesiska. Klicka på jordglobsikonen, välj språk och starta om redigeraren.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, LinguistTools, Test)

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

Kör · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

[Bygginstruktioner](../development.md) · [MCP](../development.md#mcp) · [AGPL-3.0](../../LICENSE)
