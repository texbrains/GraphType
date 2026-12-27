<div align="center">

<img src="../../ui/texbrains.svg" height="54" alt="">&ensp;<img src="../../ui/wordmark.svg" height="60" alt="GraphType">

**과학·공학용 벡터 드로잉** &ensp;·&ensp; <sub><a href="https://texbrains.com/">TeXBrains</a> 개발</sub>

<h3>점 하나를 움직이면 연결된 도형이 함께 바뀝니다.</h3>

<a href="#build">빌드</a>&emsp;·&emsp;<a href="../../examples/">예제</a>&emsp;·&emsp;<a href="../development.md#mcp">MCP</a>&emsp;·&emsp;<a href="../README.md">설계 문서(중국어)</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<a href="README.ja.md">日本語</a>&emsp;<b>한국어</b>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<a href="README.fr.md">Français</a>&emsp;<a href="README.es.md">Español</a>&emsp;<a href="README.pt.md">Português</a>&emsp;<a href="README.it.md">Italiano</a>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
  <a href="../assets/studio.png"><img src="../assets/studio.png" width="920" alt="GraphType · 과학·공학용 벡터 드로잉"></a>
</p>

## 하나의 그림을 편집하는 두 가지 방법

<table>
<tr>
<td width="50%" valign="top">
<img src="../assets/diameter.svg" width="100%" alt="캔버스에 그리기"><br>
<b>캔버스에 그리기</b><br>
점 두 개를 찍고 Midpoint를 선택합니다. 이 중점을 중심으로 두 끝점 중 하나를 지나는 원을 그립니다.
</td>
<td width="50%" valign="top">
<img src="../assets/circles.svg" width="100%" alt="소스 편집하기"><br>
<b>소스 편집하기</b><br>
안쪽 원을 추가한 후 B를 드래그하거나 좌표를 바꾸면 두 원이 함께 갱신됩니다. 한 번의 실행 취소로 변경 사항 전체를 되돌릴 수 있습니다.
</td>
</tr>
</table>

오른쪽 패널에서 **Source** 탭을 열고 아래 선언을 붙여 넣은 뒤 **Apply changes**를 선택하세요. 안쪽 원의 테두리를 클릭하면 색을 바꿀 수 있습니다. **Locate source**를 선택하면 해당 선언으로 이동합니다.

```text
A = (0, 0)
B = (4, 2)
M = midpoint(A, B)
diameter = segment(A, B)
outer = circle(M, A)

N = midpoint(M, B)
inner = circle(N, B)
```

**File → Save**를 선택하면 나중에 다시 편집할 수 있도록 그림을 JSON으로 저장합니다. SVG로 내보낼 수도 있습니다. MCP 서버는 별도의 세션에서 실행됩니다.

<a id="build"></a>

## 소스에서 빌드하기

GraphType은 개발 초기 단계입니다. 데스크톱 버전은 영어와 중국어 간체를 지원합니다. 지구본 아이콘을 클릭해 언어를 선택한 뒤 편집기를 다시 시작하세요.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, LinguistTools, Test)

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

실행 · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

[빌드 안내](../development.md) · [MCP](../development.md#mcp) · [AGPL-3.0](../../LICENSE)
