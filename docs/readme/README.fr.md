<div align="center">

<img src="../../ui/icons/texbrains.svg" width="64" height="64" alt="">&ensp;<img src="../../ui/icons/wordmark.svg" width="207" height="54" alt="GraphType">

<h3>Graphs, done right.</h3>

<a href="https://texbrains.com/"><b>TeXBrains</b></a>&emsp;<a href="#get-started">Premiers&nbsp;pas</a>&emsp;<a href="#examples">Exemple</a>&emsp;<a href="#mcp">MCP</a>&emsp;<a href="#how-it-works">Fonctionnement</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<a href="README.ja.md">日本語</a>&emsp;<a href="README.ko.md">한국어</a>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<b>Français</b>&emsp;<a href="README.es.md">Español</a>&emsp;<a href="README.pt.md">Português</a>&emsp;<a href="README.it.md">Italiano</a>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
<a href="../assets/workspace.webp">
<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="../assets/studio.png">
  <img src="../assets/workspace.webp" width="940" alt="GraphType · Triangle et cercles inscrit et circonscrit">
</picture>
</a>
</p>

## Fonctionnalités

<table>
<tr>
<td width="50%" valign="top">
<a href="../assets/diameter.svg"><img src="../assets/geometry.svg" width="100%" alt="Géométrie dynamique"></a><br>
<b>Géométrie dynamique</b><br>
Construisez le milieu M du segment AB. Quand vous déplacez une extrémité, M reste à mi-chemin entre A et B.
</td>
<td width="50%" valign="top">
<a href="../../examples/triangle.txt"><img src="../assets/source.svg" width="100%" alt="Éditeur de code source"></a><br>
<b>Éditeur de code source</b><br>
Sélectionnez un cercle et appuyez sur <kbd>F4</kbd> pour accéder à sa déclaration. Cliquez sur une déclaration pour sélectionner la figure correspondante.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<a href="../assets/circles.svg"><img src="../assets/formats.svg" width="100%" alt="Enregistrement et export"></a><br>
<b>Enregistrement et export</b><br>
Enregistrez la construction et ses styles dans un fichier <code>.gtype</code>. Imprimez-la ou exportez-la en PDF, EMF ou TikZ. En SVG, vous pouvez convertir le texte en tracés, le garder modifiable ou incorporer uniquement les glyphes utilisés.
</td>
<td width="50%" valign="top">
<a href="../development.md#mcp"><img src="../assets/preview.svg" width="100%" alt="Serveur MCP"></a><br>
<b>Serveur MCP</b><br>
Avec MCP, examinez le dessin et prévisualisez les modifications avant de les appliquer. Le serveur dispose de sa propre session.
</td>
</tr>
</table>

<a id="get-started"></a>

## Premiers pas

GraphType en est au début de son développement. L’interface de bureau est disponible en anglais et en chinois simplifié. Cliquez sur l’icône du globe et choisissez la langue. Le changement est immédiat, sans redémarrage.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, PrintSupport, LinguistTools, Test)

```sh
git clone https://github.com/texbrains/GraphType.git
cd GraphType
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

Lancer · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

Pour consulter les raccourcis clavier, ouvrez **File → Keyboard shortcuts**. [Guide de développement](../development.md#desktop)

<a id="examples"></a>

## Quadrilatère complet

Ouvre le dessin natif et déplace une extrémité de l’une des quatre droites. Les 16 centres des cercles inscrits et exinscrits, 24 cercles de diamètre, 16 intersections triples supplémentaires et huit cercles à huit points restent liés par les mêmes constructions.

<p align="center">
<a href="../assets/complete_quadrilateral.svg"><img src="../assets/complete_quadrilateral.svg" width="760" alt="Quadrilatère complet"></a>
</p>

[complete_quadrilateral.gtype](../../examples/complete_quadrilateral.gtype) · [Construction et vérification (en chinois)](../complete-quadrilateral.md) · [Autres exemples](../../examples)

<a id="mcp"></a>

## Serveur MCP

Indiquez à votre client MCP le chemin de l’exécutable `graphtype` obtenu après compilation et l’argument `--mcp`. Vous pouvez aussi lancer le serveur avec Cargo depuis la racine du dépôt.

```sh
cargo run --locked -- --mcp
```

Relevez la révision avec `scene.inspect`, prévisualisez puis validez les modifications avec [`scene.apply`](../development.md#mcp) et récupérez le SVG avec `render.preview`.

<a id="how-it-works"></a>

## Fonctionnement

La zone de dessin Qt et l’éditeur de code source partagent un même modèle de dessin écrit en Rust. Pour les légendes, GraphType utilise la bibliothèque de composition typographique de [TexType](https://github.com/texbrains/TexType/tree/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset). L’application TexType est facultative.

Les fichiers `.gtype` contiennent du JSON encodé en UTF-8. GraphType sauvegarde automatiquement sur votre ordinateur le dernier dessin validé et le brouillon du code source en cours. Après un arrêt inattendu, vous pouvez récupérer votre travail au prochain démarrage et l’enregistrer dans un nouveau fichier.

[Guide de développement](../development.md) · <a href="../README.md">Notes de conception (en chinois)</a> · [Licence](../../LICENSE)
