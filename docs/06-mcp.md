# 06 MCP 与协作

## 第零阶段的本地调用

将 MCP 客户端的启动程序设为构建生成的 `graphtype`，参数为 `--mcp`，通过标准输入输出交换消息。每次启动有一份独立的空白图稿。桌面窗口和 MCP 进程共用 Rust 编辑实现，尚未连接到同一个活动文档。关闭进程会结束这次会话。当前工具不读写文件，也不调用宿主。

1. 调用 `scene.inspect`，传入 `{}`，取得当前 `revision`、源码、对象和诊断。修订号只在当前会话内有效。
2. 调用 `scene.apply`，用读取到的修订号试算下例。返回候选源码、点坐标、对象和诊断。确认后将 `preview` 改为 `false`，用相同修订号整批提交。如果图稿已改变，重新读取后再决定如何修改。
3. 调用 `render.preview`，传入 `{}`，取得最近已提交图稿的固定轮廓 SVG。文字和公式都随图携带字形路径。

```json
{
  "revision": 0,
  "preview": true,
  "edits": [
    {"op": "apply", "source": "A=(0,0)\nB=(4,0)\nM=midpoint(A,B)\nc=circle(M,A)"},
    {"op": "style", "name": "c", "color": "#1689ab"}
  ]
}
```

`apply` 替换完整源码，`append` 追加声明。局部修改可以用 `move`、`rename`、`style`，取景可以用 `fit`。批内按顺序执行，每步都要能解析，互相引用的新对象应写进同一次源码操作。任一步失败，整批不生效。

可通过 `apply` 或 `append` 创建[混排文本块](08-language.md#混排注释)。对点名、公式、文本块、测量标注或图例提交 `{"op":"label","name":"M","offset":[20,-35]}`，标注中心将位于锚点右方 20、上方 35 个纸面单位。把 `offset` 设为 `null` 可恢复自动定位。手动偏移随 `scene.inspect` 的对象返回。

### 动态测量标注

在新的 MCP 会话用 `scene.apply` 试算以下批次。确认后把 `preview` 改为 `false`，用同一修订号提交。`measure` 接受一个[可测对象名](08-language.md#动态测量标注)。

```json
{
  "revision": 0,
  "preview": true,
  "edits": [
    {"op":"apply","source":"A=(0,0)\nB=(4,0)\nC=(0,3)\ns=segment(B,C)\na=angle(B,A,C)"},
    {"op":"append","source":"d=measure(s)\nalpha=measure(a)"},
    {"op":"style","name":"d","precision":1,"unit":"cm"},
    {"op":"style","name":"alpha","precision":3,"unit":"rad"},
    {"op":"label","name":"d","offset":[35,-35]}
  ]
}
```

`scene.inspect` 和 `scene.apply` 的对象列表中，被测对象和标注都有 `quantity`（`length`、`radius`、`angle`、`area`、`coordinates`）及未按显示精度舍入的 `measure`。坐标是 `[x,y]`，角度原始值用度。标注的 `kind` 为 `measure`，`inputs` 指向被测对象的标识，`display` 是图中读数。上例中 d 显示 `5.0 cm`，alpha 的原始值为 `90`，显示 `1.571 rad`。

若目标失效，标注的 `measure` 和 `display` 为 `null`，`quantity` 和引用保留。响应的 `publicationError` 会指出未隐藏的失效标注，正常时为 `null`。`render.preview` 只读取提交后的图稿，有此错误时返回 `isError: true`。修复目标或显式隐藏对应标注后再调用。

### 构造与样式

用 `apply` 或 `append` 添加[几何声明](08-language.md#直线交点与几何标记)。`style` 至少传一项属性，只改传入的字段。例如 `{"op":"style","name":"c","width":3,"dash":"dashed","fill":"#dce7ff","opacity":0.75}`。超出范围、属性不适用或对象锁定时，整批编辑失败。

| 属性 | 对象与取值 |
| --- | --- |
| `color`、`opacity` | 所有对象。颜色用 `#RRGGBB`，不透明度从 0 到 1 |
| `width`、`dash` | 几何线条与标记。宽度 0.25 到 24，线型选 `solid`、`dashed`、`dotted` 或 `dashdot` |
| `fill` | 圆和三角形。`#RRGGBB` 或 `none` |
| `strokeOpacity`、`fillOpacity` | 独立描边/填充不透明度，0 到 1；线条类几何支持描边，圆和三角形支持填充，点标记和文字使用整体 `opacity` |
| `arrow` | 箭头。`end`、`start`、`both`、`open` 或 `none` |
| `pointRadius` | 仅几何点，0.75 到 24 个纸面单位；默认 7.5，箭头端点避让随点半径更新 |
| `fontSize` | 点名、公式、文本块、测量标注、坐标轴和图例，1 到 512 个纸面单位 |
| `precision` | 仅测量标注，整数 0 到 9，默认保留 2 位小数 |
| `unit` | 仅测量标注。角度可选 `deg`（默认）或 `rad`，切换时换算数值。其余可选 `none`（默认）、`mm`、`cm`、`m`、`km`、`in`、`ft`。长度单位仅作标记，面积自动平方，坐标在整对数字后标单位 |

`{"op":"resetstyle","name":"c"}` 恢复默认样式。更改样式保留源码、几何依赖、显隐和手动偏移。`scene.inspect` 返回保存的样式属性。

### 对象显隐、锁定和删除

`scene.inspect` 的每个对象用 `inputs` 列出直接引用的对象标识。隐藏的点仍有坐标。状态字段 `hidden`、`labelHidden`、`locked` 在值为真时返回。下表每行是一个可放进 `scene.apply` 的 `edits` 数组的操作。

| 操作 | 结果 |
| --- | --- |
| `{"op":"visibility","name":"M","visible":false}` | 隐藏 M 及其点名。以 M 为圆心的圆仍可见 |
| `{"op":"pointlabel","name":"A","visible":false}` | 只隐藏点名 A，保留该点与标注偏移 |
| `{"op":"lock","name":"c","locked":true}` | 保护 c 的定义、名称和样式。移动上游点仍会更新圆 |
| `{"op":"delete","name":"M"}` | 如果仍有对象引用 M，则拒绝删除 |
| `{"op":"translate","names":["A","B"],"delta":[1,2]}` | 平移选中构造的去重自由输入，上游锁定时拒绝 |
| `{"op":"deleteMany","names":["A","B"],"cascade":true}` | 依赖并集级联删除，一个编辑事务 |

提交本章示例后，调用 `scene.dependencies` 并传入 `{"name":"A"}`，会得到 `"dependents":["M","c"]`。它按声明顺序列出所有直接和间接依赖者，每个只列一次。`locked` 列出其中已锁定的对象。查询不会改变修订号。

要一起移除 A、M 和 c，先检查依赖和锁定状态，再用查询返回的修订号预览 `{"op":"delete","name":"A","cascade":true}`。目标或任一受影响的对象锁定时，整批失败。若只希望隐藏辅助点，使用 `visibility` 即可。

### 对齐分布与文档比例尺

`arrange` 接受 `names` 数组与 `mode`（`left`、`hcenter`、`right`、`top`、`vcenter`、`bottom`、`distribute_horizontal`、`distribute_vertical`、`distribute_horizontal_gaps`、`distribute_vertical_gaps`）。对齐至少两个，分布至少三个对象，独立构造与标注分别排列。共享自由根或锁定输入拒绝操作；等边缘间隙不足时拒绝。全部仍使用 `scene.apply` 的预览、修订及原子提交机制。

`publicationScale` 编辑的 `publication` 字段为对象（可选 `mmPerWorldUnit` 与 `modelUnit`）或 `null`。例如 `{"op":"publicationScale","publication":{"mmPerWorldUnit":12.7,"modelUnit":"cm"}}` 声明每世界单位对应 12.7 毫米；模型单位标签不改变坐标或测量数值。显式出版区域未覆盖实际宽度时采用文档比例尺。MCP 现有 `render.preview` 仍使用原始固定纸面预览。数学字体为文档级事务，`{"op":"mathFont","font":"times"}` 选择 newtx 数学预设，`computerModern` 恢复默认；`scene.inspect` 返回 `mathFont`。不改变普通文字字体、数学输入或几何尺寸。

### 实数表达式与函数绘图

`scene.apply` 的 `apply` / `append` 接收同一套新声明，例如：

```text
O=(0,0)
cs=coords(O,-6,6,-4,4,1,1)
a=scalar(2)
f=plot(cs,a*sin(x),-6,6)
```

`scene.inspect` 的对象行包含标量 `value`（无定义为 null）、坐标系 `coord`（`originId`、`origin`、`xRange`、`yRange`、`scale`、`defined`）及函数图 `plot`（`coordinateId`、`domain`、`defined`）。`defined` 指计算的命名输入可用，不等价于函数在整个区间都有定义；采样结果和出版检查另行报告。数值或绘图警告在 `geometryDiagnostics` 中带稳定原因码、对象 ID 和行号，原本地化 `warnings` 仍存在。MCP 预览不改变已确认修订或保存内容，`render.preview` 仍只导出已确认图稿。


`slider` rows add `value` and `slider:{min,max,step}` (finite editable values). Plot, parametric and polar rows share `plot` with `coordinateId`, `domain`, `defined`, `expressions` (one string for explicit/polar, two for parametric) and generated `latex`. A `curvelabel` row identifies its `curveLabel:{anchorId,curveId}`. Use `{"op":"setSlider","name":"a","value":1.5}` or `{"op":"setCurve","name":"f","expressions":["a*sin(x)"],"domain":[-6,6]}` as edits within `scene.apply` with the current revision and preview flag. The engine checks range, count, references, source limits and locks; an invalid batch preserves the confirmed document. Formula preview for the desktop is a separate read-only session request, not another mutable document or MCP tool.

Conic and implicit rows use the same `plot` metadata with `form` and `expressions` but inherit the finite coordinate-system bounds instead of a separate parameter domain. Evaluated conics additionally return `class` (null for undefined inputs). Use `{"op":"setPlaneCurve","name":"q","expressions":["1","0","a","0","0","-1"]}` (1–6 expressions as required by the existing form) within `scene.apply`. This edits the analytic coefficients or implicit field, not the coordinate system or curve type. Contours are bounded numerical approximations, not geometric intersection primitives; consult `geometryDiagnostics` for unresolved cells and sampling limits.

## 后续目标 · 模型和人编辑同一个对象

用户希望模型一次画完整幅图，自己再精调线型与位置。Model Context Protocol（MCP）提供工具发现与调用方式，参见[工具规范](https://modelcontextprotocol.io/specification/latest/server/tools)。具体的对象操作、文档版本、预览与撤销由绘图产品定义。这里给出任务粒度，工具名称和传输方式以后再定。

| 用户意图 | 模型需要的能力 | 返回给模型的必要信息 |
| --- | --- | --- |
| 了解当前图稿 | 查询选区、图层、对象关系、单位与可用操作 | 文档版本、稳定引用、对象摘要和缺失条件 |
| 制作新图 | 批量创建几何、表达式、图表和布局 | 新对象引用、依赖、计算状态和预览 |
| 分析实验 | 按引用读取获准的数据集，在本地计算 | 方法、参数、诊断、结果摘要和可追溯引用 |
| 局部修订 | 指定目标和要修改的属性，保留其他属性 | 变更前后差异、受影响的派生对象和冲突 |
| 检查图稿 | 生成目标尺寸预览，列出遮挡、过期和丢失的内容 | 可定位的问题、图形预览和建议操作 |
| 交付 | 对指定目标导出、打印或写入宿主 | 实际目标、结果、格式损失和失败位置 |

数学能力扩展时，模型与人使用相同的表达式、类型和事务规则。未来能力发现应区分当前可用指令、类型、求值域/分支、数量和计算预算；数学任务可查询输入/结果/诊断/误差依据并取消耗时计算。不能把近似采样结果描述为严格证明，也不允许文档或表达式借 MCP 任意执行外部程序。新增协议必须经过实际工作流、版本兼容及失败传播验收，当前调用范围仍以上述已实现方法为准。参见[数学领域能力全景](math-capabilities.md)。

### 示例指令

> 读取已选中的振动数据，先检查采样。去均值后绘制频谱，在指定频带内标明三个主要峰值。保留上方的原始波形和我调好的图例。先给我看预览。

模型先读取时间单位、间隔和当前选择。频带或峰值判据不明确时，列出需要确认的选项。计算核心执行分析并返回峰值依据。模型按对象引用建立下方视图、绑定标签、检查碰撞。预览阶段不替用户写入外部文件。

数值/几何桥接增加 `setScalar(name,expression)`、`setExpressionPoint(name,expressions)`（恰好两坐标表达式）及 `setFunction(name,expression)`。命名函数固定局部 x；独立查询对象 `geometryvalue` 返回未舍入值、accessor、稳定 target ID 与 unit；非自由点 `expressionpoint` 返回原始坐标及两表达式；`function` 返回定义、参数、数学排版与闭包可用状态。普通绘制值与所有新增行仍由 Rust 派生，MCP 不使用 Qt 的显示字符串造成近似计算。错误类型、循环、预算或锁定修改原子拒绝。

### 调用成本与信息边界

默认传递数据引用、选区摘要和所需列的统计量。大网格、完整实验表与渲染计算保留在本地。需要把具体数据交给外部模型时，说明范围并遵循用户授权。模型收到的标签、文件名和单元格文本作为数据处理，不能自行扩张可操作范围。

### 扩展编辑语义与大图访问

未来图层、组、连接、组件实例、矩阵、函数、坐标系和数据资源使用统一编辑事务、稳定 ID、类型检查和预览。多文档需要明确目标文件/视图与修订，避免同名跨文档误编辑。大型图稿查询按层、组件、ID 或分页返回必要摘要、依赖范围与计算状态，明确截断；不得默认在 MCP/JSON 中返回完整科学采样、网格或全部动画帧。大计算使用受控资源、取消与过期结果隔离；当前 2048 条声明、16384 个引用参数和 8 MiB 源码等边界仍适用于 MCP，超限事务保持原稿。

## 一次构图与局部修改

建议用少量高层操作表达完整意图。下表列出未来的能力范围。已接入的工具以本章开头所述为准。可以按任务使用单项操作，或把一段[绘图声明](08-language.md)与已授权的数据引用作为一批变更提交。

| 候选操作 | 请求需要表达什么 | 结果如何复核 |
| --- | --- | --- |
| `scene.create` | 建立图稿、页面与尺寸 | 图稿引用与初始版本 |
| `scene.inspect` | 查看选区、对象关系和单位 | 对象引用、版本及当前状态 |
| `scene.apply` | 按指定版本整批新增或修改 | 预览差异、冲突、撤销范围 |
| `math.evaluate` | 表达式、变量与单位 | 数值、单位、定义域和诊断 |
| `data.fit` | 数据引用、模型与求解条件 | 参数、残差、不确定度及收敛状态 |
| `plot.create` | 数据映射、坐标轴与图形 | 视图引用、绘图区间和图例 |
| `geometry.construct` | 自由点、约束与构造关系 | 派生对象、自由度与失效原因 |
| `render.preview` | 目标尺寸、图层与视角 | 预览、碰撞和过期结果 |
| `office.insert` | 指定宿主、文档、位置与模式 | 插入的对象和实际保留的编辑能力 |
| `scene.export` | 指定格式、页面、输出目标 | 写出结果、所需资源和转换损失 |

### 两个不同粒度的请求

批量构图时，用一次预览请求描述三组 COMSOL 温度场、统一剖面、共享色标、三幅横排云图和中心线对比。返回对象关系和预览，数据留在本地。写入当前 Word 文档是另一个有明确目标的操作。

局部修改时，作者说“第三条曲线改成深蓝色虚线，把它的公式标注向右移 2 mm”。先按当前图例顺序定位曲线，核对标签绑定，再仅提交颜色、线型和偏移。曲线的采样、拟合与其余对象均保持原样。

## 一次修改如何安全地落到图稿上

画布、源码和 MCP 共用一套对象操作。手工拖动可产生连续预览，结束后形成一次可撤销的修改。模型一次创建多幅关联图，也应让用户能检查和撤销整批改动。

### 从读取到写入

1. **定位。** 明确目标文档、所选对象和读取时的版本。存在多条同名曲线时，先用预览或分组消除歧义。
2. **准备。** 描述新增、修改和删除的对象，以及依赖这些对象的结果。检查引用、单位、权限和构造是否合法。
3. **预览。** 在临时状态计算和绘制。区分直接修改与自动更新。出错时指出具体对象、失败原因和可继续的步骤，原稿保持完整。
4. **应用。** 再检查目标版本。若用户已修改图稿，重新读取受影响的对象并给出更新后的差异。无关的手工修改也要保留。
5. **撤销。** 按一次用户意图还原文档变化。撤销后才返回的长计算结果不得写回当前图。已经写出的文件、发送的打印任务和宿主中的变化分别报告。

### 并发改图的具体例子

模型读取图稿时，横轴单位为秒。用户随后把显示单位改成毫秒，并拖动图例。模型计划新增一个标注在 0.5 秒处的峰值。重新读取后应将锚点按物理量换算到当前坐标，保留图例位置。如果时间列已改成另一组采样，旧峰值失去依据，应重新分析。

### 最小授权范围

读取当前图、修改当前图、读取其他文件、覆盖导出目标和回写宿主是不同操作。模型只能在获准的范围内执行。操作记录关联文档版本、变更对象、计算方法和外部结果，尽量避免写入原始样本与私人路径。重复投递同一次写入请求时，应能查明上次结果，避免生成第二份图。

[返回总览](README.md) · [下一章 · 原型与评审](07-validation.md)


路径对象行的 `kind` 为 `path` 或 `closedpath`，`pathInfo` 包含规范化的 `definition`、`closed`、按序的 `segments`（line/quad/cubic）、`pointIds` 与 `defined`。点 ID 保持引用顺序（可以重复）。在 `scene.apply` 中使用 `{"op":"setPath","name":"p","definition":"path(A,quad(B,C),line(D),close)"}`，引擎验证类型、引用、锁定、样式及容量。路径几何为解析片段；曲线精确交点不是当前编辑 API 的既有能力。

### 区域

对象行 `kind: "region"` 的 `regionInfo` 含 definition、form、defined、components、holes、areaEstimate、resolution、unresolvedCells、unresolvedFraction、unresolvedArea、underresolvedComponents、incompleteOperands、publishable。空区域 defined 为 true、components 为0，不能把空集误判为失败。`{"op":"setRegion","name":"r","definition":"difference(A,B)"}` 在 scene.apply 中可事务修改现有区域公式，保留对象 ID、样式与引用；可用 region/union/intersection/difference/xor/clip/inequality，与桌面相同验证。数值面积与分辨率来自引擎而非 Qt，属于估计而非解析测量；unresolvedArea 为遗漏单元世界面积上界，underresolvedComponents 为采样宽度不足的分量数。检查 publicationError 和诊断；region 的 fill 缺省表示默认色，显式 none 表示不填充。

### 曲线运算

曲线运算对象行的 `curveOperationInfo` 包含 operation、definition、operands、parameters、defined、rootParameters、residual、domain、approximationResolution 和 sampledLocus。候选交点需通过局部区间存在性/横截性筛查；残差以世界坐标尺度衡量（隐式场使用梯度归一化），不保证全域根或符号精确值；rootParameters 对 levelintersect 只有单一参数。新增 `{"op":"setCurveOperation","name":"I","definition":"curveintersect(f,l,-0.8,0.3)"}` 编辑同一种运算，保留身份、样式、注释与依赖。若需更换运算类型，显式改源码并验证关联类型。uparam/vparam 是普通 geometry value，不依赖渲染，支持 rename、复制及后续 trim。MCP 和桌面共用同一事务。

### 直接绘制事务（DU-0～DU-1B）

scene.apply 的 edits 中可用 draw，mode 为 point / segment / line / arrow / circle / polyline / polygon / bezier / path / closedpath；points 中每项必须且仅有一种输入：{"id":2}（当前确认对象的稳定 ID，按 mode 验证角色）、{"position":[1,2]}（世界坐标的新自由点）、{"draftIndex":0}（引用本笔绘制中更早输入的零基索引，适用于闭合混合路径等）。path / closedpath 额外指定 arities，每段 1、2、3 表示线段/二次/三次 Bezier，必须与点数一致。简单图形不传 arities。三角形边可用 {"id":12,"side":0}（零基索引，按真实顶点引用解析）。例：

    {"revision":0,"preview":false,"edits":[{"op":"draw","mode":"segment","points":[{"position":[0,0]},{"position":[4,0]}]}]}

引擎从已确认图稿分配无冲突名称，复用 ID、只创建明确的自由点与原生声明，验证定义、坐标、点类型、路径段和退化状态。生成图形的自由输入自动隐藏并以可选 autoHelper 标记；单独创建的点不是辅助点。无效请求整体拒绝，preview 不消耗 ID 或改变修订，原生 JSON 保存/重开、复制/追加与撤销沿用同一事务。autoHelper 是创建来源，不代表所有权或允许删除；安全回收在 DU-2 落实。桌面与 MCP 共用 draw，不会生成另一个显示模型。详细交互约定见 [二维专项](2d-drawing-usability.md)。

DU-1B 增加 mode：triangle / midpoint / perpendicularbisector / foot / parallel / perpendicular / intersect / tangent / bisector / linebisector / angle / rightangle / ticks / parallelmark / incircle / circumcircle / measure / distance / formula / text。可选 branch 为显式分支 1 或 2，ticks/parallelmark 允许 1～3；formula/text 必须提供非空 content 字符串，其他模式不传。示例（真实 ID 按 scene 查询）：

    {"revision":4,"preview":false,"edits":[{"op":"draw","mode":"foot","points":[{"id":12,"side":0},{"id":4}]}]}
    {"revision":5,"preview":false,"edits":[{"op":"draw","mode":"formula","points":[{"position":[3,2]}],"content":"\\frac{a}{b}"}]}

中点/垂直平分线可由边或两点创建；点+线及点+圆允许不分先后；角类两边必须共享真实顶点。隐藏支撑对象属于原生依赖，不因隐藏而允许自动删除。桌面内部 `drawPreview` 请求只读，明确修订号和 draw 命令，返回紧凑世界坐标 ghost；MCP 客户端继续通过 `scene.apply` 的 `preview:true` 验证事务。


### DU-2 选后构造与辅助点生命周期

几何快捷入口继续使用 `draw` 的稳定 ID。曲线/区域的额外选后构造使用 `construct`：`mode` 为 `pointon`、`tangentat`、`trim`、`center`、`union`、`intersection`、`difference`、`xor`；`ids` 为明确顺序的稳定对象 ID 数组（单个曲线或圆，或两个闭合边界），前三项传 `parameters` 有限数字数组（分别 1、1、2 项）。`center` 原生求圆心；差集第一 ID 为被减区域。示例 `{ "op":"construct", "mode":"pointon", "ids":[12], "parameters":[0.5] }`。用 `scene.apply` 的 `preview:true` 预览，不改动正式历史。

`scene.dependencies` 新增 `inputs`（传递上游）和 `helpers`（删除该对象与下游后可安全回收的自动点候选），原有 `dependents` / `locked` 不变。`scene.helperPreview` 无参数，返回当前修订和 `helpers`（无引用、明确自动、隐藏、未锁定的自由点名）。`scene.apply` 可执行 `{"op":"keepHelper","name":"N"}` 将仍隐藏的自动点保留为普通点；`{"op":"cleanupHelpers","names":["N1"]}` 重新检查指定点是否仍可安全回收，否则拒绝整笔。`delete`/`deleteMany` 默认仅回收受当前删除闭包影响且没有存活引用的 autoHelper，不删除其他孤点；有依赖仍须显式 cascade，锁定保护不变。桌面与 MCP 协议一致。
