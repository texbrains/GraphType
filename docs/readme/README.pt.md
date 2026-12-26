<div align="center">

<img src="../../ui/wordmark.svg" width="300" alt="GraphType">

**Desenho vetorial científico**

<h3>Mova um ponto. Toda a construção se ajusta.</h3>

<a href="#build">Compilação</a>&emsp;·&emsp;<a href="../../examples/">Exemplos</a>&emsp;·&emsp;<a href="../development.md#mcp">MCP</a>&emsp;·&emsp;<a href="../README.md">Notas de projeto (em chinês)</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-14766d)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<a href="README.ja.md">日本語</a>&emsp;<a href="README.ko.md">한국어</a>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<a href="README.fr.md">Français</a>&emsp;<a href="README.es.md">Español</a>&emsp;<b>Português</b>&emsp;<a href="README.it.md">Italiano</a>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
  <a href="../assets/studio.png"><img src="../assets/studio.png" width="920" alt="GraphType · Desenho vetorial científico"></a>
</p>

## Um desenho, duas formas de editar

<table>
<tr>
<td width="50%" valign="top">
<img src="../assets/diameter.svg" width="100%" alt="Desenhar na tela"><br>
<b>Desenhar na tela</b><br>
Marque dois pontos e selecione «Midpoint». Use esse ponto médio como centro e trace uma circunferência que passe por uma das duas extremidades.
</td>
<td width="50%" valign="top">
<img src="../assets/circles.svg" width="100%" alt="Editar o código-fonte"><br>
<b>Editar o código-fonte</b><br>
Adicione a circunferência interna. Arraste B ou altere suas coordenadas. As duas circunferências se atualizam ao mesmo tempo. Com «Undo», você reverte toda a alteração de uma só vez.
</td>
</tr>
</table>

Cole as declarações abaixo no painel de código e selecione **Apply changes**. Para alterar a cor da circunferência interna, selecione-a em **Objects**.

```text
A = (0, 0)
B = (4, 2)
M = midpoint(A, B)
diameter = segment(A, B)
outer = circle(M, A)

N = midpoint(M, B)
inner = circle(N, B)
```

Salve os desenhos em JSON para continuar editando ou exporte-os em SVG. O servidor MCP é executado em uma sessão própria.

<a id="build"></a>

## Compilar a partir do código-fonte

O GraphType está em fase inicial de desenvolvimento. A interface do aplicativo está disponível em inglês e chinês simplificado. Escolha o idioma na barra de ferramentas e reinicie o editor.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, LinguistTools)

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

Executar · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

[Guia de compilação](../development.md) · [MCP](../development.md#mcp) · [AGPL-3.0](../../LICENSE)
