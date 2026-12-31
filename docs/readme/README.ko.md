<div align="center">

<img src="../../ui/icons/texbrains.svg" width="64" height="64" alt="">&ensp;<img src="../../ui/icons/wordmark.svg" width="207" height="54" alt="GraphType">

<h3>Graphs, done right.</h3>

<a href="https://texbrains.com/"><b>TeXBrains</b></a>&emsp;<a href="#get-started">시작하기</a>&emsp;<a href="#examples">예제</a>&emsp;<a href="#mcp">MCP</a>&emsp;<a href="#how-it-works">작동&nbsp;원리</a>

[![CI](https://github.com/texbrains/GraphType/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/texbrains/GraphType/actions/workflows/check.yml)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-3265ed)](../../LICENSE)
[![Qt 6.12 LTS](https://img.shields.io/badge/Qt-6.12_LTS-218760)](../../CMakeLists.txt)
[![Windows, macOS, Linux](https://img.shields.io/badge/Windows_%C2%B7_macOS_%C2%B7_Linux-334d67)](../development.md)

<sub><a href="../../README.md">English</a>&emsp;<a href="README.zh-CN.md">简体中文</a>&emsp;<a href="README.zh-Hant.md">繁體中文</a>&emsp;<a href="README.ja.md">日本語</a>&emsp;<b>한국어</b>&emsp;<a href="README.de.md">Deutsch</a>&emsp;<a href="README.fr.md">Français</a>&emsp;<a href="README.es.md">Español</a>&emsp;<a href="README.pt.md">Português</a>&emsp;<a href="README.it.md">Italiano</a>&emsp;<a href="README.sv.md">Svenska</a></sub>

</div>

<p align="center">
<a href="../assets/workspace.webp">
<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="../assets/studio.png">
  <img src="../assets/workspace.webp" width="940" alt="GraphType · 삼각형의 내접원과 외접원">
</picture>
</a>
</p>

## 기능

<table>
<tr>
<td width="50%" valign="top">
<a href="../assets/diameter.svg"><img src="../assets/geometry.svg" width="100%" alt="동적 기하"></a><br>
<b>동적 기하</b><br>
M을 선분 AB의 중점으로 지정하세요. 어느 쪽 끝점을 드래그해도 M은 항상 A와 B의 한가운데에 있습니다.
</td>
<td width="50%" valign="top">
<a href="../../examples/triangle.txt"><img src="../assets/source.svg" width="100%" alt="소스 편집기"></a><br>
<b>소스 편집기</b><br>
원을 선택하고 <kbd>F4</kbd>를 누르면 해당 선언으로 이동합니다. 반대로 선언을 클릭하면 해당 도형이 선택됩니다.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<a href="../assets/circles.svg"><img src="../assets/formats.svg" width="100%" alt="저장 및 내보내기"></a><br>
<b>저장 및 내보내기</b><br>
작도 내용을 JSON으로 저장하세요. 바로 인쇄하거나 PDF, EMF, TikZ로 내보낼 수 있습니다. SVG에서는 글자를 윤곽선으로 변환하거나 편집 가능한 텍스트로 유지하거나 사용한 글리프만 포함할 수 있습니다.
</td>
<td width="50%" valign="top">
<a href="../development.md#mcp"><img src="../assets/preview.svg" width="100%" alt="MCP 서버"></a><br>
<b>MCP 서버</b><br>
MCP로 그림을 살펴보고 수정 내용을 적용하기 전에 결과를 미리 확인할 수 있습니다. 서버는 별도의 세션에서 실행됩니다.
</td>
</tr>
</table>

<a id="get-started"></a>

## 시작하기

GraphType은 개발 초기 단계입니다. 데스크톱 버전은 영어와 중국어 간체를 지원합니다. 지구본 아이콘을 클릭해 언어를 선택한 뒤 편집기를 다시 시작하세요.

**Rust** (stable) · **C++23** · **CMake ≥ 3.24** · **Qt 6.12.x** (Widgets, Svg, PrintSupport, LinguistTools, Test)

```sh
git clone https://github.com/texbrains/GraphType.git
cd GraphType
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --parallel
ctest --test-dir build -C Release --output-on-failure
```

실행 · Windows `build/rust/release/GraphTypeStudio.exe` · macOS / Linux `./build/rust/release/GraphTypeStudio`

**File → Keyboard shortcuts**에서 단축키 목록을 확인할 수 있습니다. [개발 가이드](../development.md#desktop)

<a id="examples"></a>

## 예제

[삼각형의 내접원과 외접원](../../examples/triangle.txt) · [지름 위에 중심이 있는 두 원](../../examples/circles.txt)

[삼각형의 수심](../../examples/orthocenter.txt) · [원 밖의 한 점에서 그은 접선](../../examples/tangents.txt)

[삼각형의 중점 연결 정리](../../examples/midline.txt) · [닮은 삼각형](../../examples/similar.txt) · [원주각](../../examples/inscribed.txt) · [빗면에서 작용하는 힘](../../examples/incline.txt)

**Source** 탭을 열고 예제를 붙여 넣은 뒤 **Apply changes**를 선택하세요. 점 C를 드래그한 다음 실행 취소를 한 번 눌러 원래 위치로 되돌려 보세요.

```text
A = (0, 0)
B = (4, 0)
C = (1, 3)

frame = triangle(A, B, C)
inner = incircle(A, B, C)
outer = circumcircle(A, B, C)
```

<a id="mcp"></a>

## MCP 서버

MCP 클라이언트에서 빌드한 `graphtype` 실행 파일을 지정하고 `--mcp` 인수를 추가하세요. 저장소 루트에서 Cargo로 서버를 시작할 수도 있습니다.

```sh
cargo run --locked -- --mcp
```

`scene.inspect`로 현재 리비전을 확인하고 [`scene.apply`](../development.md#mcp)로 수정 내용을 미리 본 뒤 확정하세요. 마지막으로 `render.preview`로 SVG를 가져옵니다.

<a id="how-it-works"></a>

## 작동 원리

Qt 캔버스와 소스 편집기는 Rust로 구현한 하나의 작도 모델을 공유합니다. GraphType은 [TexType](https://github.com/texbrains/TexType/tree/81be8e8ebe4f30b17b833236e24f79ec609b315f/core/typeset) 조판 라이브러리로 레이블을 표시하므로 TexType 앱을 따로 설치할 필요가 없습니다.

[개발 가이드](../development.md) · <a href="../README.md">설계 문서(중국어)</a> · [라이선스](../../LICENSE)
