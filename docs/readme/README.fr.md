<div align="center">

<img src="../../ui/texbrains.svg" height="54" alt="">&ensp;<img src="../../ui/wordmark.svg" height="60" alt="GraphType">

**Dessin vectoriel scientifique** &ensp;·&ensp; <sub>par <a href="https://texbrains.com/">TeXBrains</a></sub>

<h3>Déplacez un point. Toute la construction suit.</h3>

<a href="#build">Compilation</a>&emsp;·&emsp;<a href="../../examples/">Exemples</a>&emsp;·&emsp;<a href="../development.md#mcp">MCP</a>&emsp;·&emsp;<a href="../README.md">Notes de conception (en chinois)</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<a href="README.ja.md">日本語</a>&emsp;<a href="README.ko.md">한국어</a>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<b>Français</b>&emsp;<a href="README.es.md">Español</a>&emsp;<a href="README.pt.md">Português</a>&emsp;<a href="README.it.md">Italiano</a>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
  <a href="../assets/studio.png"><img src="../assets/studio.png" width="920" alt="GraphType · Dessin vectoriel scientifique"></a>
</p>

## Un dessin, deux façons de le modifier

<table>
<tr>
<td width="50%" valign="top">
<img src="../assets/diameter.svg" width="100%" alt="Dessiner sur le canevas"><br>
<b>Dessiner sur le canevas</b><br>
Placez deux points et choisissez « Midpoint ». Prenez ce milieu comme centre et tracez un cercle passant par l’une des deux extrémités.
</td>
<td width="50%" valign="top">
<img src="../assets/circles.svg" width="100%" alt="Modifier le code source"><br>
<b>Modifier le code source</b><br>
Ajoutez le cercle intérieur. Faites glisser B ou modifiez ses coordonnées. Les deux cercles se mettent à jour ensemble. Une seule annulation suffit pour rétablir le dessin précédent.
</td>
</tr>
</table>

Ouvrez l’onglet **Source** du volet de droite, collez les déclarations ci-dessous et cliquez sur **Apply changes**. Cliquez sur le contour du cercle intérieur pour changer sa couleur. **Locate source** vous amène à sa déclaration.

```text
A = (0, 0)
B = (4, 2)
M = midpoint(A, B)
diameter = segment(A, B)
outer = circle(M, A)

N = midpoint(M, B)
inner = circle(N, B)
```

Choisissez **File → Save** pour enregistrer le dessin au format JSON et pouvoir le modifier plus tard. Vous pouvez aussi l’exporter en SVG. Le serveur MCP fonctionne dans sa propre session.

<a id="build"></a>

## Compiler à partir des sources

GraphType en est au début de son développement. L’interface de bureau est disponible en anglais et en chinois simplifié. Cliquez sur l’icône du globe, choisissez la langue, puis redémarrez l’éditeur.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, LinguistTools, Test)

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

Lancer · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

[Guide de compilation](../development.md) · [MCP](../development.md#mcp) · [AGPL-3.0](../../LICENSE)
