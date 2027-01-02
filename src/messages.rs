//! Runtime diagnostics language. Documents, source tokens and protocol keys stay unchanged.
use std::cell::Cell;
use std::fmt::Display;

#[derive(Clone, Copy)]
enum Language {
    English,
    SimplifiedChinese,
}

thread_local! {
    static LANGUAGE: Cell<Language> = const { Cell::new(Language::English) };
}

/// Called by the CLI before opening its session. Library users default to English.
pub fn init_from_env() {
    let _ = set_language(&std::env::var("GRAPHTYPE_LANGUAGE").unwrap_or_default());
}

pub fn current_language() -> &'static str {
    match LANGUAGE.get() {
        Language::English => "en",
        Language::SimplifiedChinese => "zh_CN",
    }
}

/// Change the language on this session's owning thread, without editing any document.
pub fn set_language(code: &str) -> Result<(), &'static str> {
    let language = match code {
        "en" => Language::English,
        "zh_CN" => Language::SimplifiedChinese,
        _ => return Err(unsupported_language()),
    };
    LANGUAGE.set(language);
    Ok(())
}

// Format strings are checked at compile time in both languages.
macro_rules! message {
    ($name:ident, $en:literal, $zh:literal) => {
        pub fn $name() -> &'static str {
            match LANGUAGE.get() {
                Language::English => $en,
                Language::SimplifiedChinese => $zh,
            }
        }
    };
    ($name:ident($($arg:ident),+), $en:literal, $zh:literal) => {
        pub fn $name($($arg: impl Display),+) -> String {
            match LANGUAGE.get() {
                Language::English => format!($en),
                Language::SimplifiedChinese => format!($zh),
            }
        }
    };
}

message!(
    unsupported_language,
    "Unsupported language. Use en or zh_CN.",
    "不支持的语言。请选择 en 或 zh_CN。"
);
message!(
    line(number, reason),
    "Line {number}: {reason}",
    "第 {number} 行：{reason}"
);
/// The current diagnostic catalog wraps line-specific failures with this prefix.
pub fn error_line(error: &str) -> Option<usize> {
    let pattern = line(0, "");
    let (prefix, suffix) = pattern.split_once('0')?;
    let (number, _) = error.strip_prefix(prefix)?.split_once(suffix)?;
    number.parse::<usize>().ok().filter(|n| *n > 0)
}

message!(
    name_length,
    "Use 1 to 64 ASCII characters for a name.",
    "名称长度必须为 1 到 64 个 ASCII 字符"
);
message!(
    invalid_name(name),
    "Invalid name “{name}”.",
    "无效的名称“{name}”"
);
message!(
    coordinate_range,
    "Coordinates must be finite numbers between -10000 and 10000.",
    "坐标必须为 -10000 到 10000 之间的有限数"
);
message!(
    invalid_coordinate(text),
    "Invalid coordinate “{text}”.",
    "无效的坐标“{text}”"
);
message!(
    missing(delimiter),
    "Missing “{delimiter}”.",
    "缺少“{delimiter}”"
);
message!(
    trailing_text,
    "Unexpected text after the closing parenthesis.",
    "右括号后有多余内容"
);
message!(
    unknown_construction(name),
    "Unknown construction “{name}”.",
    "未知构造“{name}”"
);
message!(
    undefined(name),
    "Undefined name “{name}”.",
    "未定义“{name}”"
);
message!(
    cycle(path),
    "Circular dependency: {path}",
    "循环依赖 {path}"
);
message!(
    not_point(name),
    "“{name}” is not a point.",
    "“{name}”不是点"
);
message!(
    not_segment(name),
    "Cannot mark “{name}”. Choose a segment or arrow.",
    "无法在“{name}”上标记，请选择线段或箭头"
);
message!(
    not_linear(name),
    "“{name}” must be a line, segment or arrow.",
    "“{name}”应为直线、线段或箭头"
);
message!(
    not_circle(name),
    "“{name}” must be a circle.",
    "“{name}”应为圆"
);
message!(
    not_curve(name),
    "Cannot intersect “{name}”. Choose a line, segment, arrow or circle.",
    "无法对“{name}”求交，请选择直线、线段、箭头或圆"
);
message!(mark_count, "Use 1, 2 or 3 marks.", "标记数量应为 1、2 或 3");
message!(
    branch_number,
    "Choose solution 1 or 2.",
    "解的序号应为 1 或 2"
);
message!(
    not_measurable(name),
    "Cannot measure “{name}”. Choose a point, segment, arrow, circle, angle mark or triangle.",
    "无法测量“{name}”。请选择点、线段、箭头、圆、角标记或三角形。"
);
message!(
    measurement_precision,
    "Choose 0 to 9 decimal places for a measurement.",
    "测量标注的小数位数应为 0 到 9。"
);
message!(
    measurement_unit,
    "Use deg or rad for angles and none, mm, cm, m, km, in or ft for other measurements. Reset the label style before changing to an incompatible quantity.",
    "角度可选 deg、rad，其余测量可选 none、mm、cm、m、km、in、ft。改绑到单位不兼容的对象前，请先重置标注样式。"
);
message!(
    undefined_measurement(label, target),
    "“{label}” cannot measure “{target}”.",
    "标注“{label}”无法测量“{target}”。"
);
message!(
    publication_error(details),
    "{details} Fix the construction or hide the affected objects before exporting or printing.",
    "{details}请修复构造或隐藏相关对象，再导出或打印。"
);
message!(
    invalid_anchor(name),
    "Cannot attach a label to “{name}”. Choose a point, segment or arrow.",
    "无法将标注附在“{name}”上，请选择点、线段或箭头"
);
message!(
    text_string,
    "Use a nonempty JSON string of up to 4096 bytes. Only line breaks are allowed as control characters.",
    "请输入非空 JSON 字符串，解码后最多 4096 字节，控制字符只允许换行符"
);
message!(
    text_options,
    "After the text, specify width (auto or 1–10000), alignment (left, center, right), rotation in degrees, size (1–512) and line spacing (0.5–10) in order. Trailing options may be omitted.",
    "正文后依次填写宽度（auto 或 1 到 10000）、对齐（left、center、right）、旋转角度（度）、字号（1 到 512）和行距倍数（0.5 到 10），末尾选项可省略"
);
message!(
    inline_math,
    "Close each inline formula with $. For a literal dollar sign, type \\\\$ in the JSON string.",
    "请用 $ 闭合行内公式。要显示美元符号，请在 JSON 字符串中输入 \\\\$"
);
message!(
    text_overflow(width),
    "An unbreakable part of the label exceeds {width} page units. Increase the width or reduce the text size.",
    "标注中不可拆分的片段超出 {width} 的纸面宽度，请增大宽度或缩小字号"
);
message!(
    formula_string,
    "Enclose the LaTeX in double quotes and double each backslash.",
    "请用英文双引号括起 LaTeX，并将每个反斜杠写成两个"
);
message!(
    formula_length,
    "Enter one nonempty line of LaTeX up to 1024 bytes. Double each backslash.",
    "请输入不超过 1024 字节的非空单行 LaTeX，并将每个反斜杠写成两个"
);
message!(
    formula_groups,
    "Check the opening and closing braces in the formula.",
    "请检查公式中的花括号是否成对"
);
message!(
    formula_depth,
    "Use at most 32 nested groups in a formula.",
    "公式的花括号最多可嵌套 32 层"
);
message!(
    invalid_ink(value),
    "Choose an opaque SVG color instead of “{value}”.",
    "请将“{value}”替换为不透明的 SVG 颜色。"
);
message!(
    tikz_formula(token),
    "Cannot export {token} as editable TikZ math. Use outlined SVG or simplify the formula.",
    "无法将 {token} 导出为可编辑的 TikZ 公式。请改用轮廓 SVG 或简化公式。"
);
message!(
    tikz_dimensions,
    "TikZ coordinates exceed TeX limits. Refit the drawing or use SVG.",
    "TikZ 坐标超出 TeX 限制。请重新适配图稿或改用 SVG。"
);
message!(
    font_unavailable,
    "The selected font is unavailable.",
    "所选字体不可用。"
);
message!(
    embedding_denied(family),
    "Cannot subset “{family}”. Use outlined SVG or a standalone font that permits embedding and subsetting.",
    "无法嵌入“{family}”的子集。请改用轮廓 SVG，或使用允许嵌入和子集化的独立字体文件。"
);
message!(
    subset_failed(family, reason),
    "Could not build the font subset for “{family}”. {reason}",
    "生成“{family}”的字体子集失败。{reason}"
);
message!(
    unknown_format,
    "Choose svg, svg-text, svg-embedded, tikz, pdf or emf.",
    "请选择 svg、svg-text、svg-embedded、tikz、pdf 或 emf。"
);
message!(
    label_error(name, reason),
    "Label “{name}”. {reason}",
    "标注“{name}”。{reason}"
);
message!(
    formula_layout(reason),
    "Could not typeset the formula. {reason}",
    "公式排版失败。{reason}"
);
message!(
    empty_formula,
    "Cannot display the formula. Check that the LaTeX produces visible content.",
    "无法显示公式，请检查 LaTeX 是否生成可见内容"
);
message!(
    no_label(name),
    "Cannot position a label on “{name}”. Choose a point name, formula, text block, measurement or legend.",
    "无法调整“{name}”的标注位置，请选择点名、公式、文本块、测量标注或图例"
);
message!(
    axis_range,
    "Choose two distinct axis values with a finite difference.",
    "请选择两个不同的轴端数值，且差值须为有限数。"
);
message!(
    legend_pairs,
    "After the anchor point, give each object a quoted legend entry.",
    "请在锚点后依次填写对象名和用双引号括起的图例文字。"
);
message!(
    offset_range,
    "Label offsets must be finite numbers between -10000 and 10000 page units.",
    "标注偏移量必须为 -10000 到 10000 之间的有限数，单位为纸面单位"
);
message!(
    not_free(name),
    "“{name}” is not a free point.",
    "“{name}”不是自由点"
);
message!(
    duplicate_name(name),
    "Duplicate name “{name}”.",
    "名称“{name}”重复"
);
message!(
    declaration_limit(max),
    "A drawing can contain up to {max} declarations.",
    "图稿最多包含 {max} 条声明"
);
message!(
    source_budget(max),
    "Drawing source exceeds the {max}-byte input budget.",
    "图稿源码超过 {max} 字节的输入上限"
);
message!(
    reference_budget(max),
    "A drawing can contain up to {max} reference slots.",
    "图稿最多包含 {max} 个引用参数"
);
message!(
    legend_budget(max),
    "A legend can contain up to {max} entries.",
    "图例最多包含 {max} 个条目"
);

message!(
    unsupported_style(kind),
    "This style does not apply to {kind}.",
    "该样式不适用于 {kind}。"
);
message!(
    empty_style,
    "Specify at least one style property.",
    "请至少指定一项样式属性。"
);
message!(
    style_range,
    "Use a width of 0.25–24, opacity of 0–1, font size of 1–512 and point radius of 0.75–24.",
    "线宽范围为 0.25–24，不透明度为 0–1，字号为 1–512，点半径为 0.75–24。"
);
message!(invalid_color, "Use #RRGGBB for colors.", "颜色应为 #RRGGBB");
message!(
    inconsistent_objects,
    "The object list does not match the source.",
    "对象列表与源码不一致"
);
message!(
    missing_object(name),
    "Object “{name}” was not found.",
    "找不到对象“{name}”"
);
message!(
    locked(name),
    "Unlock “{name}” before editing or deleting it.",
    "请先解锁“{name}”，再修改或删除它"
);
message!(
    in_use(name, dependents),
    "Cannot delete “{name}” alone. Delete its dependents ({dependents}) first or together with it.",
    "无法单独删除“{name}”。请先删除依赖它的 {dependents}，或一起删除"
);
message!(
    invalid_id(name),
    "Object “{name}” has an invalid or duplicate ID.",
    "对象 {name} 的标识无效或重复"
);
message!(no_ids, "No object IDs left.", "对象标识已用尽");
message!(no_undo, "Nothing to undo.", "没有可撤销的修改");
message!(no_redo, "Nothing to redo.", "没有可重做的修改");
message!(warning(name, text), "{name}: {text}", "{name}：{text}");
message!(coincident, "The two points coincide.", "两点重合");
message!(
    no_intersection,
    "The requested intersection is undefined.",
    "指定的交点不存在或无法确定"
);
message!(
    no_tangent,
    "The requested tangent is undefined. Choose a point on or outside the circle.",
    "指定的切线不存在。请选圆上或圆外的点"
);
message!(not_right, "The angle is not a right angle.", "此角不是直角");
message!(
    unstable_geometry,
    "The construction exceeds numerical precision.",
    "此构造超出可计算的精度范围"
);
message!(
    degenerate,
    "The vertices coincide or lie on or near a straight line.",
    "顶点重合、共线或接近共线"
);
message!(
    invalid_frame,
    "Check the center and scale of the frame.",
    "取景范围无效，请检查中心和坐标间距"
);
message!(
    circle_projection(name),
    "Cannot project circle “{name}”. Fit the drawing to the canvas.",
    "无法投影圆 {name}，请重新取景"
);
message!(
    point_projection(name),
    "Cannot project point “{name}”. Fit the drawing to the canvas.",
    "无法投影点 {name}，请重新取景"
);

message!(
    decode(reason),
    "Cannot read the drawing or command: {reason}",
    "无法读取图稿或命令：{reason}"
);
message!(missing_op, "Missing operation name.", "缺少操作名");
message!(
    stale,
    "The drawing has changed. Read it again before editing.",
    "图稿已改变，请重新读取后再编辑"
);
message!(
    inspect,
    "Read the drawing source, revision, objects and diagnostics.",
    "读取当前图稿的源码、修订号、对象和诊断。"
);
message!(
    dependencies,
    "List all direct and indirect dependents of an object in source order and identify locked dependents before deleting.",
    "按声明顺序列出直接或间接依赖指定对象的所有对象，并指出其中已锁定的对象，供删除前检查。"
);
message!(
    apply,
    "Edit the current revision in one batch. Set preview to true to try edits without committing. \
     Use apply to replace the source, append to add declarations and fit to frame the drawing. \
     Write one declaration per line, e.g. A=(0,0), B=(4,0), M=midpoint(A,B), s=segment(A,B), c=circle(M,A). \
     Use line(A,B), foot(P,s), parallel(P,s), perpendicular(P,s) or bisector(A,B,C). \
     Use linebisector(s,t) for the supporting-line bisector with equal signed distances; branch 2 takes opposite signed distances. Parallel supports are undefined. \
     Use intersect(s,c) or tangent(P,c) with an optional last argument 1 or 2 for the solution. \
     Mark angles with angle(A,B,C) or rightangle(A,B,C) at B, segments or arrows with ticks(s) or parallelmark(s) and an optional count 1–3. \
     The triangle, incircle and circumcircle constructions take three point names. Use #RRGGBB for colors. \
     Use force=arrow(A,B) and f=formula(force,\"\\\\vec{F}\") for an annotated arrow. \
     Formulas take a point, segment or arrow and a JSON string of LaTeX. \
     For mixed text use title=text(A,\"Time $t$ / ms\\nSeries 1\",240,center,-90,24,1.2). Width (auto or numeric), alignment (left/center/right), clockwise degrees, size and line spacing are optional trailing arguments. \
     Use style with one or more properties, or resetstyle to restore defaults. Width and dash apply to strokes, fill to circles and triangles, arrow to arrows, fontSize to point names and annotations. Opacity ranges from 0 to 1. \
     Use axis(A,B,0,10,\"Time $t$ / s\") for automatic ticks and legend(P,s,\"Sample\",f,\"Fit\") for named swatches at a point. Use a=scalar(2), cs=coords(O,-6,6,-4,4,1,1), f=plot(cs,a*sin(x),-6,6) for real expressions, independent Cartesian coordinates and explicit function plots. Expressions use + - * / ^, pi/e, elementary functions and lazy if; x is local to each plot. Coordinate ranges and plot domains are finite increasing numeric literals; scale is positive world units per coordinate unit. Numerical values and samples are derived from source. \
     Use m=measure(s) for length (segment or arrow), radius (circle), angle (angle or rightangle), area (triangle) or coordinates (point). Set precision (0–9 decimal places) and unit in style. Angles convert between deg and rad. Other units label world values without conversion. Undefined visible measurements block export. \
     The label edit sets a point name, formula, text, measurement or legend offset to [dx,dy] in page units (right, down) or null for automatic placement. \
     Set visible with visibility for an object or pointlabel for a point name. Use lock with locked=true to prevent direct edits. \
     Check scene.dependencies before delete. Set cascade=true only to delete all dependents together.",
    "按当前修订号整批改图。preview 为 true 时只试算。apply 替换全文，append 追加声明，fit 适配画布。\
     每行一个声明，如 A=(0,0)、B=(4,0)、M=midpoint(A,B)、s=segment(A,B)、c=circle(M,A)。\
     可用 line(A,B)、foot(P,s)、parallel(P,s)、perpendicular(P,s)、bisector(A,B,C) 构造直线、垂足、平行线、垂线、角平分线。\
     linebisector(s,t) 取有向支撑线等有符号距离的角平分线，分支 2 取相反距离；平行支撑线无定义。\
     intersect(s,c) 求交点，tangent(P,c) 作切线，可在末尾加 1 或 2 选解。\
     angle(A,B,C)、rightangle(A,B,C) 以 B 为顶点标记角。ticks(s)、parallelmark(s) 标记线段或箭头，可在末尾指定数量 1 至 3。\
     triangle、incircle、circumcircle 接受三个点名。颜色用 #RRGGBB。\
     例如 force=arrow(A,B)、f=formula(force,\"\\\\vec{F}\") 可创建带标注的箭头。\
     公式接受点、线段或箭头以及用 JSON 字符串书写的 LaTeX。\
     混排用 title=text(A,\"时间 $t$ / ms\\n系列 1\",240,center,-90,24,1.2)。宽度（auto 或数字）、对齐（left/center/right）、顺时针角度、字号和行距可从末尾开始省略。\
     用 style 调整一项或多项样式，用 resetstyle 恢复默认值。线条支持 width 和 dash，圆和三角形支持 fill，箭头支持 arrow，点名与标注支持 fontSize。opacity 取值 0 到 1。\
     用 axis(A,B,0,10,\"时间 $t$ / s\") 自动排刻度，用 legend(P,s,\"实测\",f,\"拟合\") 在点旁排列图例。用 a=scalar(2)、cs=coords(O,-6,6,-4,4,1,1)、f=plot(cs,a*sin(x),-6,6) 声明实数表达式、独立直角坐标系与显函数图。支持 + - * / ^、pi/e、初等函数及惰性 if；x 为各函数图的局部变量。坐标范围及定义区间为有限递增数值字面量，正尺度为每个坐标单位对应的世界单位。数值与采样是源代码的派生结果。\
     用 m=measure(s) 标注线段或箭头的长度、圆的半径、角标记的角度、三角形的面积或点的坐标。用 style 设置小数位 precision（0 到 9）和单位 unit。角度在 deg 与 rad 间换算，其他单位只标明世界坐标的含义。未隐藏的测量标注失效时会阻止导出。\
     用 label 设置点名、公式、文本块、测量标注或图例的 offset 为纸面偏移 [dx,dy]（向右、向下），设为 null 恢复自动布局。\
     用 visibility 或 pointlabel 的 visible 控制对象或点名显隐，用 lock 的 locked 锁定或解锁对象。\
     删除前用 scene.dependencies 检查依赖关系，仅在确认一起删除所有依赖对象时才将 delete 的 cascade 设为 true。"
);
message!(
    preview,
    "Read the SVG source of the current drawing.",
    "读取当前图稿的 SVG 源码。"
);
message!(
    batch_args,
    "Expected a nonnegative integer revision, a boolean preview and a nonempty edits array.",
    "需要非负整数 revision、布尔值 preview 和非空数组 edits"
);
message!(
    dependency_args,
    "Provide only “name” as a nonempty string.",
    "scene.dependencies 只接受一个非空字符串参数 name"
);
message!(
    no_args(name),
    "{name} takes no arguments.",
    "{name} 不接受参数"
);
message!(unknown_tool, "Unknown tool", "未知工具");
message!(invalid_request, "Invalid Request", "无效的请求");
message!(invalid_params, "Invalid params", "无效的参数");
message!(unknown_method, "Method not found", "找不到方法");
message!(parse_error, "Parse error", "解析错误");
message!(
    emf_transparency,
    "EMF requires opaque objects. Use 0% or 100% overall, stroke and fill opacity, or export PDF, SVG or TikZ.",
    "EMF 需要不透明的对象。请将整体、描边和填充不透明度设为 0% 或 100%，或改用 PDF、SVG 或 TikZ。"
);
message!(
    vector_dimensions,
    "Coordinates exceed the vector export range. Refit the drawing or use SVG.",
    "坐标超出矢量导出范围。请重新适配图稿或改用 SVG。"
);

message!(
    export_region,
    "Invalid export region or output dimensions. Choose a finite rectangle and a positive output size.",
    "无效的导出范围或成品尺寸。请选择有限矩形和正的成品尺寸。"
);

message!(
    publication_scale,
    "Use a positive physical scale between 1e-9 and 1e9 mm per model unit, and a model-unit label of at most 64 characters.",
    "实际比例尺应在每模型单位 1e-9 至 1e9 毫米之间，模型单位标签最多 64 个字符。"
);

message!(
    arrange_minimum(count),
    "Select at least {count} objects for this arrangement.",
    "请至少选择 {count} 个对象。"
);
message!(
    arrange_mixed,
    "Arrange geometry and standalone labels separately.",
    "请分别排列几何对象和独立标注。"
);
message!(
    arrange_unavailable(name),
    "Cannot arrange {name}: select visible, defined finite objects.",
    "无法排列 {name}：请选择可见、已定义的有限对象。"
);
message!(
    arrange_shared(name),
    "The selected objects share free point {name}. Arrange independent constructions instead.",
    "选中的对象共用自由点 {name}，请排列相互独立的构造。"
);

message!(
    arrange_no_space,
    "Not enough space for equal non-overlapping gaps. Move the outer objects farther apart or distribute centers instead.",
    "没有足够空间形成等距且不重叠的间隔。请拉开两端对象距离，或改用等中心间距分布。"
);

message!(
    source_character(code),
    "Raw source character {code} cannot be edited losslessly. Use LF or CRLF line endings and JSON escapes for special characters in quoted text.",
    "无法无损编辑源码中的原始字符 {code}。请使用 LF 或 CRLF 换行，在引号中的文字使用 JSON 转义表示特殊字符。"
);

message!(
    not_coordinate_system(name),
    "“{name}” is not a coordinate system. Choose a coords declaration.",
    "“{name}”不是坐标系。请选择 coords 声明。"
);
message!(
    not_scalar(name),
    "“{name}” is not a scalar. Expressions can reference scalar, slider or geometric value declarations only.",
    "“{name}”不是标量。表达式只能引用 scalar、slider 或几何取值声明。"
);
message!(
    numeric_arguments,
    "Use scalar(expression), function(x,expression), point(xexpr,yexpr), length(s), radius(c), area(T), anglevalue(a), xcoord(P), ycoord(P), slider(value,min,max,step), coords(O,xmin,xmax,ymin,ymax,sx,sy), plot(cs,expression,xmin,xmax), parametric(cs,xexpr,yexpr,tmin,tmax), polar(cs,expression,amin,amax), conic(cs,A,B,C,D,E,F), ellipse(cs,h,k,a,b,theta), hyperbola(cs,h,k,a,b,theta), parabola(cs,h,k,p,theta), or implicit(cs,F).",
    "请使用 scalar(表达式)、function(x,表达式)、point(x表达式,y表达式)、length(s)、radius(c)、area(T)、anglevalue(a)、xcoord(P)、ycoord(P)、slider(值,最小值,最大值,步长)、coords(O,xmin,xmax,ymin,ymax,sx,sy)、plot(cs,表达式,xmin,xmax)、parametric(cs,x表达式,y表达式,tmin,tmax) 或 polar(cs,表达式,amin,amax)、conic(cs,A,B,C,D,E,F)、ellipse(cs,h,k,a,b,theta)、hyperbola(cs,h,k,a,b,theta)、parabola(cs,h,k,p,theta)、implicit(cs,F)。"
);
message!(
    coordinate_system_range,
    "Coordinate systems require finite increasing ranges and positive scales with finite, distinct mapped bounds.",
    "坐标系要求有限且递增的范围、正比例系数，以及有限且不重合的映射边界。"
);
message!(
    plot_domain,
    "A function domain requires two finite increasing bounds.",
    "函数定义域要求两个有限且递增的端点。"
);
message!(
    reserved_scalar_name,
    "Scalar names x, pi and e are reserved for expressions.",
    "标量名称 x、pi 和 e 为表达式保留。"
);
message!(
    local_plot_x,
    "The variable x is local to a plot or named function expression and cannot be used outside that scope.",
    "变量 x 仅在 plot 或命名函数表达式的局部作用域内有效。"
);

message!(
    expr_at(position, reason),
    "Expression at character {position}: {reason}",
    "表达式第 {position} 个字符：{reason}"
);
message!(
    expr_token(token),
    "Unexpected token '{token}'.",
    "意外的符号“{token}”。"
);
message!(expr_number, "Expected a finite number.", "需要有限数值。");
message!(
    expr_expected(token),
    "Expected '{token}'.",
    "需要“{token}”。"
);
message!(
    expr_operand,
    "Expected a number, variable, function or parenthesized expression.",
    "需要数值、变量、函数或括号表达式。"
);
message!(
    expr_function(name),
    "Unknown function '{name}'.",
    "未知函数“{name}”。"
);
message!(
    expr_arity(name, count),
    "Function '{name}' requires {count} arguments.",
    "函数“{name}”需要 {count} 个参数。"
);
message!(
    expr_comparison,
    "Chained comparisons are not supported. Use separate comparisons in nested if expressions.",
    "不支持链式比较，请在嵌套 if 表达式中分别比较。"
);
message!(
    expr_budget,
    "Expression exceeds the length, complexity or evaluation budget.",
    "表达式超出长度、复杂度或求值预算。"
);
message!(
    expr_undefined(name),
    "Undefined variable '{name}'.",
    "未定义变量“{name}”。"
);
message!(
    expr_domain,
    "Expression is outside its real domain.",
    "表达式超出实数定义域。"
);
message!(
    expr_precision,
    "Tangent argument is too large to resolve its angular phase in binary64.",
    "正切参数过大，无法以双精度浮点数可靠分辨角相位。"
);
message!(expr_division_zero, "Division by zero.", "除数不能为零。");
message!(
    expr_nonfinite,
    "Expression produced a non-finite result.",
    "表达式产生了非有限结果。"
);

message!(
    expr_undefined_generic,
    "Expression has an undefined variable.",
    "表达式中存在未定义变量。"
);
message!(
    expr_evaluation_failed,
    "Expression evaluation failed.",
    "表达式求值失败。"
);
message!(
    expr_trailing,
    "Unexpected text after the expression.",
    "表达式后存在多余内容。"
);

message!(
    plot_undefined(name),
    "Plot '{name}' has undefined inputs or no finite samples.",
    "函数图像「{name}」的输入未定义或没有有限采样值。"
);
message!(
    coordinates_undefined(name),
    "Coordinate system '{name}' is undefined.",
    "坐标系「{name}」未定义。"
);
message!(
    plot_budget(name),
    "Plot '{name}' exceeded the bounded sampling budget; its drawing is incomplete.",
    "函数图像「{name}」超出采样预算，图像不完整。"
);
message!(
    plot_unresolved(name),
    "Plot '{name}' contains unresolved intervals; those intervals were omitted instead of joined.",
    "函数图像「{name}」含无法可靠采样的区间，已省略而不强行连接。"
);
message!(
    plot_outside_domain(name),
    "Plot '{name}' has no domain inside the coordinate x range.",
    "函数图像「{name}」的定义域与坐标横向范围不相交。"
);
message!(
    plot_empty(name),
    "Plot '{name}' has no visible samples inside the coordinate rectangle.",
    "函数图像「{name}」在坐标矩形内没有可见采样。"
);

message!(
    coordinate_system_budget(limit),
    "A drawing supports at most {limit} coordinate systems.",
    "每份图稿最多支持 {limit} 个坐标系。"
);
message!(
    numeric_node_budget(limit),
    "Total expression complexity exceeds the drawing budget of {limit} nodes.",
    "表达式总复杂度超过图稿的 {limit} 个节点上限。"
);

message!(slider_range, "A slider requires finite min < max, a value within the inclusive range, and a positive step no larger than that range.", "滑块需要有限且递增的最小值和最大值，当前值在闭区间内，步长为正且不超过区间宽度。");
message!(
    slider_value,
    "Choose a finite slider value inside its inclusive range.",
    "请选择滑块闭区间内的有限数值。"
);
message!(
    not_slider(name),
    "'{name}' is not a slider.",
    "“{name}”不是滑块。"
);
message!(
    not_function_curve(name),
    "'{name}' is not a supported curve for this operation.",
    "“{name}”不是此操作支持的曲线。"
);
message!(
    captured_curve_variable(from, to),
    "Renaming '{from}' to '{to}' would capture a scalar reference as a local curve parameter.",
    "将“{from}”重命名为“{to}”会把标量引用错误地捕获为曲线局部参数。"
);
message!(
    curve_expression_count(count),
    "This curve requires {count} expressions.",
    "此曲线需要 {count} 个表达式。"
);
message!(
    curve_expression_line,
    "Use one expression on a single source line, without forbidden control characters.",
    "请在单个源码行中填写表达式，不使用非法控制字符。"
);

message!(
    geometry_value_target(accessor, name),
    "Geometry query '{accessor}' cannot read '{name}': incompatible object kind.",
    "几何取值 '{accessor}' 无法读取 '{name}'：对象类型不匹配。"
);
message!(
    not_scalar_expression(name),
    "'{name}' is not an editable scalar expression.",
    "“{name}”不是可编辑的标量表达式。"
);
message!(
    not_expression_point(name),
    "'{name}' is not an expression-driven point.",
    "“{name}”不是表达式驱动点。"
);
message!(
    expression_point_count,
    "An expression-driven point requires exactly two coordinate expressions.",
    "表达式驱动点必须有两个坐标表达式。"
);

message!(
    geometry_value_undefined,
    "The geometric quantity is undefined or non-finite.",
    "几何量无定义或非有限。"
);
message!(
    expression_point_range,
    "The coordinate expression result is outside the finite point coordinate range.",
    "坐标表达式的结果超出有限点坐标范围。"
);
message!(
    expression_point_movement(name),
    "Cannot guarantee rigid movement for '{name}': its construction uses an expression-driven point or geometry-derived value. Edit the expressions or driving inputs.",
    "无法保证“{name}”的刚性移动：其构造使用表达式驱动点或几何取值。请修改表达式或驱动输入。"
);
message!(
    expression_point_offset,
    "Cannot offset this clipboard fragment rigidly because it contains expression-driven points or geometry-derived values. Paste at the original position instead.",
    "剪贴板片段含表达式驱动点或几何取值，无法保证刚性偏移。请改为原位粘贴。"
);
message!(
    derived_geometry_undefined(name),
    "Cannot publish '{name}': an expression-defined point required by this object is undefined.",
    "无法出版“{name}”：该对象依赖的表达式驱动点无定义。"
);

message!(
    expr_undefined_function(name),
    "Undefined named function '{name}'.",
    "未定义命名函数“{name}”。"
);
message!(
    expr_undefined_function_generic,
    "Expression has an undefined named function.",
    "表达式存在未定义的命名函数。"
);

message!(
    not_named_function(name),
    "'{name}' is not a named function. A call requires a function(x,expression) declaration.",
    "“{name}”不是命名函数。函数调用需要 function(x,表达式) 声明。"
);
message!(
    reserved_function_name,
    "Named function names cannot be x, pi, e or built-in function names.",
    "命名函数名不能为 x、pi、e 或内建函数名称。"
);
message!(
    function_parameter,
    "Named functions require the fixed single parameter x: function(x,expression).",
    "命名函数需要固定的单参数 x：function(x,表达式)。"
);
message!(
    function_body_calls,
    "Named function bodies may use built-in functions only; named calls belong in caller expressions.",
    "命名函数体只能使用内建函数；命名函数调用仅用于调用方表达式。"
);
message!(
    expanded_expr_budget(limit),
    "Expression exceeds the expanded evaluation work budget of {limit} nodes.",
    "表达式展开后的求值工作量超出 {limit} 个节点的预算。"
);

message!(conic_parameters,
    "Invalid conic parameters: use positive semiaxes, a nonzero focal parameter and a finite supported angle.",
    "无效的圆锥曲线参数：半轴必须为正，焦参数非零，角度在支持范围内。");
message!(
    conic_uncertain(name),
    "Conic {name}: classification or analytical representation is numerically uncertain.",
    "圆锥曲线 {name}：分类或解析表示在数值上无法确定。"
);
message!(
    conic_whole_plane(name),
    "Conic {name}: the zero polynomial describes the whole plane, not a curve.",
    "圆锥曲线 {name}：零多项式描述整个平面，而非曲线。"
);
message!(
    implicit_unresolved(name, count),
    "Implicit curve {name}: {count} unresolved cells were omitted; topology is not certified.",
    "隐式曲线 {name}：已省略 {count} 个无法解析的单元，拓扑未经证实。"
);

message!(path_syntax,
    "Use path(A,line(B),quad(C,D),cubic(E,F,G),close), polyline(A,B,...), polygon(A,B,C,...) or bezier(A,B,C[,D]). Maximum 256 segments; close is optional and last.",
    "请使用 path(A,line(B),quad(C,D),cubic(E,F,G),close)、polyline(A,B,...)、polygon(A,B,C,...) 或 bezier(A,B,C[,D])。最多 256 段，close 可选且只能位于末尾。"
);
message!(
    path_degenerate,
    "The path has no distinct control points.",
    "路径的控制点全部重合。"
);
message!(
    path_undefined(name),
    "Path '{name}' has unavailable control points.",
    "路径“{name}”存在无定义的控制点。"
);
message!(
    not_path(name),
    "'{name}' is not an editable path.",
    "“{name}”不是可编辑路径。"
);

message!(region_syntax, "Use inequality(cs,F,lt|le|gt|ge), region(outer[,holes...]), union(A,B,...), intersection(A,B,...), difference(A,B,...), xor(A,B,...) or clip(A,B). Up to 8 operands.", "请使用 inequality(cs,F,lt|le|gt|ge)、region(外轮廓[,孔洞...])、union(A,B,...)、intersection(A,B,...)、difference(A,B,...)、xor(A,B,...) 或 clip(A,B)。最多 8 个操作数。");
message!(
    not_region_boundary(name),
    "'{name}' is not a closed path, circle, triangle or region.",
    "“{name}”不是闭合路径、圆、三角形或区域。"
);
message!(
    not_region(name),
    "'{name}' is not an editable region.",
    "“{name}”不是可编辑区域。"
);
message!(
    region_limit(max),
    "A drawing supports at most {max} regions.",
    "一个图稿最多支持 {max} 个区域。"
);
message!(
    region_budget,
    "Region computation exceeded the bounded geometry budget.",
    "区域计算超过几何预算。"
);
message!(
    drawing_input,
    "The drawing input is no longer available or is invalid.",
    "绘制输入已失效或不合法。"
);
message!(
    drawing_degenerate,
    "This construction is degenerate. Choose a different position.",
    "当前构造退化，请选择其他位置。"
);
message!(
    region_precision,
    "Region boundaries cannot be resolved at the supported precision.",
    "区域边界无法在支持的精度下可靠分辨。"
);
message!(
    region_domain,
    "The inequality has no usable defined domain.",
    "不等式没有可用的定义域。"
);
message!(
    region_undefined(name),
    "Region '{name}' is unavailable; check its operands and computation diagnostics.",
    "区域“{name}”无定义，请检查操作数与计算诊断。"
);
message!(
    region_unresolved(name, count),
    "Region '{name}': {count} unresolved cells were omitted; numerical topology is not certified.",
    "区域“{name}”：已省略 {count} 个未解决单元；数值拓扑未经认证。"
);
message!(
    region_underresolved(name, count),
    "Region '{name}': {count} components are below the supported sampling width; refine the coordinate domain before publication.",
    "区域“{name}”：{count} 个分量低于支持的采样宽度；请缩小坐标域后再出版。"
);
message!(
    region_empty(name),
    "Region '{name}' is empty at the available resolution.",
    "区域“{name}”在当前分辨率下为空。"
);

message!(
    inequality_limit(max),
    "A drawing supports at most {max} inequality fields.",
    "一个图稿最多支持 {max} 个不等式场。"
);

message!(
    curve_slider(name),
    "'{name}' must be a slider.",
    "“{name}”必须是参数滑块。"
);
message!(
    curve_parameter_target(name),
    "'{name}' must be a parameterized curve.",
    "“{name}”必须是可参数化曲线。"
);
message!(
    curve_operation_limit(limit),
    "At most {limit} curve operations are allowed.",
    "最多允许 {limit} 个曲线运算。"
);
message!(
    curve_operation_failed,
    "Curve operation is undefined: check parameter bounds, continuity, regularity and convergence.",
    "曲线运算无定义：请检查参数范围、连续性、正则性及收敛。"
);
message!(
    curve_operation_undefined(name),
    "Curve operation '{name}' is unavailable.",
    "曲线运算“{name}”不可用。"
);
message!(
    locus_sampled(name),
    "Locus '{name}' is a bounded numerical trajectory; topology is not certified.",
    "轨迹“{name}”为有限数值轨迹，未认证拓扑。"
);

message!(
    locus_limit,
    "At most four trajectories are allowed per drawing.",
    "每个图稿最多四个轨迹。"
);

message!(
    helper_preview,
    "List unused, reclaimable automatic helper points without changing the document.",
    "列出可安全回收的未使用自动辅助点，不修改图稿。"
);
