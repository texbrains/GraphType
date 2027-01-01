<div align="center">

<img src="../../ui/icons/texbrains.svg" width="64" height="64" alt="">&ensp;<img src="../../ui/icons/wordmark.svg" width="207" height="54" alt="GraphType">

<h3>Graphs, done right.</h3>

<a href="https://texbrains.com/"><b>TeXBrains</b></a>&emsp;<a href="#get-started">Kom&nbsp;igång</a>&emsp;<a href="#examples">Exempel</a>&emsp;<a href="#mcp">MCP</a>&emsp;<a href="#how-it-works">Så&nbsp;fungerar&nbsp;det</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<a href="README.ja.md">日本語</a>&emsp;<a href="README.ko.md">한국어</a>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<a href="README.fr.md">Français</a>&emsp;<a href="README.es.md">Español</a>&emsp;<a href="README.pt.md">Português</a>&emsp;<a href="README.it.md">Italiano</a>&emsp;<b>Svenska</b></sub>

</div>

<p align="center">
<a href="../assets/workspace.webp">
<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="../assets/studio.png">
  <img src="../assets/workspace.webp" width="940" alt="GraphType · Triangel med inskriven och omskriven cirkel">
</picture>
</a>
</p>

## Funktioner

<table>
<tr>
<td width="50%" valign="top">
<a href="../assets/diameter.svg"><img src="../assets/geometry.svg" width="100%" alt="Dynamisk geometri"></a><br>
<b>Dynamisk geometri</b><br>
Konstruera mittpunkten M på sträckan AB. När du drar i en av ändpunkterna ligger M kvar mitt emellan A och B.
</td>
<td width="50%" valign="top">
<a href="../../examples/triangle.txt"><img src="../assets/source.svg" width="100%" alt="Källkodsredigerare"></a><br>
<b>Källkodsredigerare</b><br>
Markera en cirkel och tryck på <kbd>F4</kbd> för att gå till dess deklaration. Klicka på en deklaration för att markera motsvarande figur.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<a href="../assets/circles.svg"><img src="../assets/formats.svg" width="100%" alt="Spara och exportera"></a><br>
<b>Spara och exportera</b><br>
Spara konstruktionen och dess stilar i en <code>.gtype</code>-fil. Skriv ut den eller exportera den som PDF, EMF eller TikZ. I SVG kan du omvandla texten till banor, behålla den redigerbar eller bädda in bara de tecken som används.
</td>
<td width="50%" valign="top">
<a href="../development.md#mcp"><img src="../assets/preview.svg" width="100%" alt="MCP-server"></a><br>
<b>MCP-server</b><br>
Använd MCP för att granska ritningen och förhandsvisa ändringarna innan du tillämpar dem. Servern har en egen session.
</td>
</tr>
</table>

<a id="get-started"></a>

## Kom igång

GraphType är i ett tidigt utvecklingsskede. Skrivbordsappen finns på engelska och förenklad kinesiska. Klicka på jordglobsikonen och välj språk. Det ändras direkt utan omstart.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, PrintSupport, LinguistTools, Test)

```sh
git clone https://github.com/texbrains/GraphType.git
cd GraphType
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

Kör · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

Öppna **File → Keyboard shortcuts** för att se kortkommandona. [Utvecklingsguide](../development.md#desktop)

<a id="examples"></a>

## Fullständig fyrhörning

Öppna den redigerbara ritningen och dra en ändpunkt på någon av de fyra linjerna. De 16 in- och utcirkelcentrumen, 24 diametercirklarna, 16 ytterligare trippelskärningarna och åtta åttapunktscirklarna uppdateras enligt sina geometriska relationer.

<p align="center">
<a href="../assets/complete_quadrilateral.svg"><img src="../assets/complete_quadrilateral.svg" width="760" alt="Fullständig fyrhörning"></a>
</p>

[complete_quadrilateral.gtype](../../examples/complete_quadrilateral.gtype) · [Konstruktion och verifiering (kinesiska)](../complete-quadrilateral.md) · [Fler exempel](../../examples)

<a id="mcp"></a>

## MCP-server

Ange sökvägen till den kompilerade programfilen `graphtype` och argumentet `--mcp` i MCP-klienten. Du kan också starta servern med Cargo från projektarkivets rotkatalog.

```sh
cargo run --locked -- --mcp
```

Läs av revisionen med `scene.inspect`, förhandsvisa och bekräfta ändringarna med [`scene.apply`](../development.md#mcp) och hämta sedan SVG-filen med `render.preview`.

<a id="how-it-works"></a>

## Så fungerar det

Ritytan i Qt och källkodsredigeraren delar samma ritmodell i Rust. GraphType använder sättningsbiblioteket från [TexType](https://github.com/texbrains/TexType/tree/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset) för etiketterna. Appen TexType är valfri.

En `.gtype`-fil innehåller JSON i UTF-8. GraphType sparar automatiskt en lokal kopia av den senast bekräftade ritningen och de ändringar i källkoden som du ännu inte har tillämpat. Om programmet kraschar kan du återställa arbetet vid nästa start och spara det i en ny fil.

[Utvecklingsguide](../development.md) · <a href="../README.md">Designanteckningar (på kinesiska)</a> · [Licens](../../LICENSE)
