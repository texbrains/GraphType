<div align="center">

<img src="../../ui/icons/texbrains.svg" width="64" height="64" alt="">&ensp;<img src="../../ui/icons/wordmark.svg" width="207" height="54" alt="GraphType">

<h3>Graphs, done right.</h3>

<a href="https://texbrains.com/"><b>TeXBrains</b></a>&emsp;<a href="#get-started">Primeiros&nbsp;passos</a>&emsp;<a href="#examples">Exemplos</a>&emsp;<a href="#mcp">MCP</a>&emsp;<a href="#how-it-works">Como&nbsp;funciona</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<a href="README.ja.md">日本語</a>&emsp;<a href="README.ko.md">한국어</a>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<a href="README.fr.md">Français</a>&emsp;<a href="README.es.md">Español</a>&emsp;<b>Português</b>&emsp;<a href="README.it.md">Italiano</a>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
<a href="../assets/workspace.webp">
<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="../assets/studio.png">
  <img src="../assets/workspace.webp" width="940" alt="GraphType · Triângulo e circunferências inscrita e circunscrita">
</picture>
</a>
</p>

## Recursos

<table>
<tr>
<td width="50%" valign="top">
<a href="../assets/diameter.svg"><img src="../assets/geometry.svg" width="100%" alt="Geometria dinâmica"></a><br>
<b>Geometria dinâmica</b><br>
Construa M como ponto médio do segmento AB. Ao arrastar qualquer uma das extremidades, M permanece no meio do segmento.
</td>
<td width="50%" valign="top">
<a href="../../examples/triangle.txt"><img src="../assets/source.svg" width="100%" alt="Editor de código"></a><br>
<b>Editor de código</b><br>
Selecione uma circunferência e pressione <kbd>F4</kbd> para ir até a declaração. Clique em uma declaração para selecionar a figura correspondente.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<a href="../assets/circles.svg"><img src="../assets/formats.svg" width="100%" alt="Salvar e exportar"></a><br>
<b>Salvar e exportar</b><br>
Salve a construção em JSON. Imprima ou exporte em PDF, EMF ou TikZ. No SVG, você pode converter o texto em curvas, mantê-lo editável ou incorporar apenas os glifos usados.
</td>
<td width="50%" valign="top">
<a href="../development.md#mcp"><img src="../assets/preview.svg" width="100%" alt="Servidor MCP"></a><br>
<b>Servidor MCP</b><br>
Use o MCP para examinar o desenho e visualizar as alterações antes de aplicá-las. O servidor tem uma sessão própria.
</td>
</tr>
</table>

<a id="get-started"></a>

## Primeiros passos

O GraphType está em fase inicial de desenvolvimento. A interface do aplicativo está disponível em inglês e chinês simplificado. Clique no ícone do globo, escolha o idioma e reinicie o editor.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, PrintSupport, LinguistTools, Test)

```sh
git clone https://github.com/texbrains/GraphType.git
cd GraphType
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

Executar · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

Para consultar os atalhos de teclado, abra **File → Keyboard shortcuts**. [Guia de desenvolvimento](../development.md#desktop)

<a id="examples"></a>

## Exemplos

[Triângulo e circunferências inscrita e circunscrita](../../examples/triangle.txt) · [Duas circunferências sobre um diâmetro](../../examples/circles.txt)

[Ortocentro de um triângulo](../../examples/orthocenter.txt) · [Tangentes a partir de um ponto exterior](../../examples/tangents.txt)

[Base média do triângulo](../../examples/midline.txt) · [Triângulos semelhantes](../../examples/similar.txt) · [Ângulo inscrito](../../examples/inscribed.txt) · [Forças num plano inclinado](../../examples/incline.txt)

Abra **Source**, cole o exemplo e selecione **Apply changes**. Arraste C e desfaça todo o movimento de uma só vez.

```text
A = (0, 0)
B = (4, 0)
C = (1, 3)

frame = triangle(A, B, C)
inner = incircle(A, B, C)
outer = circumcircle(A, B, C)
```

<a id="mcp"></a>

## Servidor MCP

Configure o cliente MCP com o caminho do executável `graphtype` gerado na compilação e o argumento `--mcp`. Você também pode iniciar o servidor com o Cargo na raiz do repositório.

```sh
cargo run --locked -- --mcp
```

Consulte a revisão com `scene.inspect`, visualize e confirme as alterações com [`scene.apply`](../development.md#mcp) e solicite o SVG com `render.preview`.

<a id="how-it-works"></a>

## Como funciona

A área de desenho do Qt e o editor de código compartilham o mesmo modelo de desenho em Rust. O GraphType usa a biblioteca de composição tipográfica do [TexType](https://github.com/texbrains/TexType/tree/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset) para os rótulos. O aplicativo TexType é opcional.

[Guia de desenvolvimento](../development.md) · <a href="../README.md">Notas de projeto (em chinês)</a> · [Licença](../../LICENSE)
