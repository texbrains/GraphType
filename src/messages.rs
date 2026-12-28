//! A process uses one language. Documents, source tokens and protocol keys stay unchanged.
use std::fmt::Display;
use std::sync::OnceLock;

enum Language {
    English,
    SimplifiedChinese,
}

static LANGUAGE: OnceLock<Language> = OnceLock::new();

/// Called once by the CLI before opening its session. Library users default to English.
pub fn init_from_env() {
    LANGUAGE.get_or_init(|| match std::env::var("GRAPHTYPE_LANGUAGE").as_deref() {
        Ok("zh_CN") => Language::SimplifiedChinese,
        _ => Language::English,
    });
}

// Format strings are checked at compile time in both languages.
macro_rules! message {
    ($name:ident, $en:literal, $zh:literal) => {
        pub fn $name() -> &'static str {
            match LANGUAGE.get().unwrap_or(&Language::English) {
                Language::English => $en,
                Language::SimplifiedChinese => $zh,
            }
        }
    };
    ($name:ident($($arg:ident),+), $en:literal, $zh:literal) => {
        pub fn $name($($arg: impl Display),+) -> String {
            match LANGUAGE.get().unwrap_or(&Language::English) {
                Language::English => format!($en),
                Language::SimplifiedChinese => format!($zh),
            }
        }
    };
}

message!(
    line(number, reason),
    "Line {number}: {reason}",
    "第 {number} 行：{reason}"
);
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
    invalid_anchor(name),
    "Cannot attach a formula to “{name}”. Choose a point, segment or arrow.",
    "无法将公式标注附在“{name}”上，请选择点、线段或箭头"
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
    "Cannot position a label on “{name}”. Choose a point name or a formula.",
    "无法调整“{name}”的标注位置，请选择点名或公式"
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
    declaration_limit,
    "A drawing can contain up to 512 declarations.",
    "图稿最多包含 512 条声明"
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
    apply,
    "Edit the current revision in one batch. Set preview to true to try edits without committing. \
     Use apply to replace the source, append to add declarations and fit to frame the drawing. \
     Write one declaration per line, e.g. A=(0,0), B=(4,0), M=midpoint(A,B), s=segment(A,B), c=circle(M,A). \
     The triangle, incircle and circumcircle constructions take three point names. Use #RRGGBB for colors. \
     Use force=arrow(A,B) and f=formula(force,\"\\\\vec{F}\") for an annotated arrow. \
     Formulas take a point, segment or arrow and a JSON string of LaTeX. \
     The label edit sets a point name or formula offset to [dx,dy] in page units (right, down) or null for automatic placement.",
    "按当前修订号整批改图。preview 为 true 时只试算。apply 替换全文，append 追加声明，fit 适配画布。\
     每行一个声明，如 A=(0,0)、B=(4,0)、M=midpoint(A,B)、s=segment(A,B)、c=circle(M,A)。\
     triangle、incircle、circumcircle 接受三个点名。颜色用 #RRGGBB。\
     例如 force=arrow(A,B)、f=formula(force,\"\\\\vec{F}\") 可创建带标注的箭头。\
     公式接受点、线段或箭头以及用 JSON 字符串书写的 LaTeX。\
     用 label 设置点名或公式的 offset 为纸面偏移 [dx,dy]（向右、向下），设为 null 恢复自动布局。"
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
    no_args(name),
    "{name} takes no arguments.",
    "{name} 不接受参数"
);
message!(unknown_tool, "Unknown tool", "未知工具");
message!(invalid_request, "Invalid Request", "无效的请求");
message!(invalid_params, "Invalid params", "无效的参数");
message!(unknown_method, "Method not found", "找不到方法");
message!(parse_error, "Parse error", "解析错误");
