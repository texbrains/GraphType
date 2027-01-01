<div align="center">

<img src="../../ui/icons/texbrains.svg" width="64" height="64" alt="">&ensp;<img src="../../ui/icons/wordmark.svg" width="207" height="54" alt="GraphType">

<h3>Graphs, done right.</h3>

<a href="https://texbrains.com/"><b>TeXBrains</b></a>&emsp;<a href="#get-started">Primi&nbsp;passi</a>&emsp;<a href="#examples">Esempio</a>&emsp;<a href="#mcp">MCP</a>&emsp;<a href="#how-it-works">Come&nbsp;funziona</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<a href="README.ja.md">日本語</a>&emsp;<a href="README.ko.md">한국어</a>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<a href="README.fr.md">Français</a>&emsp;<a href="README.es.md">Español</a>&emsp;<a href="README.pt.md">Português</a>&emsp;<b>Italiano</b>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
<a href="../assets/workspace.webp">
<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="../assets/studio.png">
  <img src="../assets/workspace.webp" width="940" alt="GraphType · Triangolo con circonferenze inscritta e circoscritta">
</picture>
</a>
</p>

## Funzionalità

<table>
<tr>
<td width="50%" valign="top">
<a href="../assets/diameter.svg"><img src="../assets/geometry.svg" width="100%" alt="Geometria dinamica"></a><br>
<b>Geometria dinamica</b><br>
Costruisci il punto medio M del segmento AB. Trascina uno dei due estremi e M resterà a metà strada tra A e B.
</td>
<td width="50%" valign="top">
<a href="../../examples/triangle.txt"><img src="../assets/source.svg" width="100%" alt="Editor del sorgente"></a><br>
<b>Editor del sorgente</b><br>
Seleziona una circonferenza e premi <kbd>F4</kbd> per passare alla sua dichiarazione. Fai clic su una dichiarazione per selezionare la figura corrispondente.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<a href="../assets/circles.svg"><img src="../assets/formats.svg" width="100%" alt="Salvataggio ed esportazione"></a><br>
<b>Salvataggio ed esportazione</b><br>
Salva la costruzione e i suoi stili in un file <code>.gtype</code>. Stampala o esportala in PDF, EMF o TikZ. In SVG puoi convertire il testo in tracciati, mantenerlo modificabile o incorporare solo i glifi usati.
</td>
<td width="50%" valign="top">
<a href="../development.md#mcp"><img src="../assets/preview.svg" width="100%" alt="Server MCP"></a><br>
<b>Server MCP</b><br>
Usa MCP per esaminare il disegno e vedere in anteprima le modifiche prima di applicarle. Il server usa una sessione dedicata.
</td>
</tr>
</table>

<a id="get-started"></a>

## Primi passi

GraphType è ancora nelle prime fasi di sviluppo. L’interfaccia desktop è disponibile in inglese e cinese semplificato. Fai clic sull’icona del globo e scegli la lingua. Il cambio è immediato, senza riavvio.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, PrintSupport, LinguistTools, Test)

```sh
git clone https://github.com/texbrains/GraphType.git
cd GraphType
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

Avvia · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

Per consultare le scorciatoie da tastiera, apri **File → Keyboard shortcuts**. [Guida allo sviluppo](../development.md#desktop)

<a id="examples"></a>

## Quadrilatero completo

Apri il disegno nativo e trascina un estremo di una delle quattro rette. I 16 incentri ed excentri, 24 cerchi di diametro, 16 intersezioni triple aggiuntive e otto cerchi a otto punti mantengono le loro relazioni geometriche.

<p align="center">
<a href="../assets/complete_quadrilateral.svg"><img src="../assets/complete_quadrilateral.svg" width="760" alt="Quadrilatero completo"></a>
</p>

[complete_quadrilateral.gtype](../../examples/complete_quadrilateral.gtype) · [Costruzione e verifica (in cinese)](../complete-quadrilateral.md) · [Altri esempi](../../examples)

<a id="mcp"></a>

## Server MCP

Configura il client MCP con il percorso dell’eseguibile `graphtype` ottenuto dalla compilazione e l’argomento `--mcp`. Puoi anche avviare il server con Cargo dalla radice del repository.

```sh
cargo run --locked -- --mcp
```

Leggi la revisione con `scene.inspect`, visualizza in anteprima e conferma le modifiche con [`scene.apply`](../development.md#mcp), quindi richiedi il file SVG con `render.preview`.

<a id="how-it-works"></a>

## Come funziona

L’area di disegno Qt e l’editor del codice condividono un unico modello di disegno scritto in Rust. Per le etichette GraphType usa la libreria di composizione tipografica di [TexType](https://github.com/texbrains/TexType/tree/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset). L’applicazione TexType è facoltativa.

I file `.gtype` contengono JSON con codifica UTF-8. GraphType salva automaticamente sul computer l’ultima versione confermata del disegno e la bozza del codice sorgente con le modifiche ancora da applicare. Se l’applicazione si chiude inaspettatamente, al riavvio puoi recuperare il lavoro e salvarlo in un nuovo file.

[Guida allo sviluppo](../development.md) · <a href="../README.md">Note di progettazione (in cinese)</a> · [Licenza](../../LICENSE)
