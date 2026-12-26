<div align="center">

<img src="../../ui/wordmark.svg" width="300" alt="GraphType">

**Disegno vettoriale scientifico**

<h3>Sposta un punto. L’intera costruzione si adatta.</h3>

<a href="#build">Compilazione</a>&emsp;·&emsp;<a href="../../examples/">Esempi</a>&emsp;·&emsp;<a href="../development.md#mcp">MCP</a>&emsp;·&emsp;<a href="../README.md">Note di progettazione (in cinese)</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-14766d)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<a href="README.ja.md">日本語</a>&emsp;<a href="README.ko.md">한국어</a>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<a href="README.fr.md">Français</a>&emsp;<a href="README.es.md">Español</a>&emsp;<a href="README.pt.md">Português</a>&emsp;<b>Italiano</b>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
  <a href="../assets/studio.png"><img src="../assets/studio.png" width="920" alt="GraphType · Disegno vettoriale scientifico"></a>
</p>

## Un disegno, due modi per modificarlo

<table>
<tr>
<td width="50%" valign="top">
<img src="../assets/diameter.svg" width="100%" alt="Disegnare sull’area di lavoro"><br>
<b>Disegnare sull’area di lavoro</b><br>
Posiziona due punti e scegli «Midpoint». Usa il punto medio come centro e traccia una circonferenza che passi per uno dei due estremi.
</td>
<td width="50%" valign="top">
<img src="../assets/circles.svg" width="100%" alt="Modificare il codice sorgente"><br>
<b>Modificare il codice sorgente</b><br>
Aggiungi la circonferenza interna. Trascina B o modificane le coordinate. Le due circonferenze si aggiornano insieme. Con «Undo» puoi annullare l’intera modifica in un solo passaggio.
</td>
</tr>
</table>

Incolla queste dichiarazioni nel pannello del codice e seleziona **Apply changes**. Per cambiare il colore della circonferenza interna, selezionala in **Objects**.

```text
A = (0, 0)
B = (4, 2)
M = midpoint(A, B)
diameter = segment(A, B)
outer = circle(M, A)

N = midpoint(M, B)
inner = circle(N, B)
```

Salva i disegni in JSON per poterli modificare in seguito oppure esportali in SVG. Il server MCP viene eseguito in una sessione dedicata.

<a id="build"></a>

## Compilare dai sorgenti

GraphType è ancora nelle prime fasi di sviluppo. L’interfaccia desktop è disponibile in inglese e cinese semplificato. Scegli la lingua nella barra degli strumenti e riavvia l’editor.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, LinguistTools)

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

Avvia · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

[Guida alla compilazione](../development.md) · [MCP](../development.md#mcp) · [AGPL-3.0](../../LICENSE)
