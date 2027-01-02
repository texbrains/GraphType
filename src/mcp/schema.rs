//! MCP tool descriptors and input schemas.
use graphtype::messages as msg;
use serde_json::{json, Value};

pub(super) fn tools() -> Value {
    let empty = json!({"type":"object", "additionalProperties":false});
    let edit = |op: &str, fields: &[&str]| {
        let mut properties = json!({"op":{"const":op}});
        let mut required = vec!["op"];
        for &field in fields {
            properties[field] = match field {
                "x" | "y" | "value" => json!({"type":"number"}),
                "visible" | "locked" => json!({"type":"boolean"}),
                "cascade" => json!({"type":"boolean","default":false}),
                "names" => {
                    json!({"type":"array","minItems":1,"items":{"type":"string","minLength":1},"uniqueItems":true})
                }
                "mode" => {
                    json!({"enum":["left","hcenter","right","top","vcenter","bottom","distribute_horizontal","distribute_vertical","distribute_horizontal_gaps","distribute_vertical_gaps"]})
                }
                "delta" | "domain" => {
                    json!({"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2})
                }
                "expressions" => {
                    json!({"type":"array","minItems":if op == "setExpressionPoint" {2} else {1},"maxItems":if op == "setPlaneCurve" {6} else {2},
                    "items":{"type":"string","minLength":1}})
                }
                "expression" => json!({"type":"string","minLength":1}),
                "font" => json!({"enum":["computerModern","times"]}),
                "publication" => json!({"type":["object","null"],"additionalProperties":false,
                    "properties":{"mmPerWorldUnit":{"type":"number","minimum":1e-9,"maximum":1e9},
                        "modelUnit":{"type":"string","minLength":1,"maxLength":64}}}),
                "offset" => json!({"type":["array","null"],"items":{"type":"number"},
                    "minItems":2,"maxItems":2}),
                _ => json!({"type":"string"}),
            };
            if field != "cascade" {
                required.push(field);
            }
        }
        json!({"type":"object", "properties":properties, "additionalProperties":false,
               "required":required})
    };
    let style = json!({"type":"object","additionalProperties":false,"minProperties":3,
    "required":["op","name"],"properties":{
        "op":{"const":"style"},"name":{"type":"string"},
        "color":{"type":"string","pattern":"^#[a-fA-F0-9]{6}$"},
        "fill":{"type":"string","pattern":"^(none|#[a-fA-F0-9]{6})$"},
        "width":{"type":"number","minimum":0.25,"maximum":24},
        "dash":{"enum":["solid","dashed","dotted","dashdot"]},
        "opacity":{"type":"number","minimum":0,"maximum":1},
        "strokeOpacity":{"type":"number","minimum":0,"maximum":1},
        "fillOpacity":{"type":"number","minimum":0,"maximum":1},
        "arrow":{"enum":["end","start","both","none","open"]},
        "fontSize":{"type":"number","minimum":1,"maximum":512},
        "pointRadius":{"type":"number","minimum":0.75,"maximum":24},
        "precision":{"type":"integer","minimum":0,"maximum":9},
        "unit":{"enum":["none","mm","cm","m","km","in","ft","deg","rad"]}
    }});
    let drawing = json!({"type":"object","additionalProperties":false,"required":["op","mode","points"],"properties":{
        "op":{"const":"draw"},"mode":{"enum":["point","segment","line","arrow","circle","polyline","polygon","bezier","path","closedpath","triangle","midpoint","perpendicularbisector","foot","parallel","perpendicular","intersect","tangent","bisector","linebisector","angle","rightangle","ticks","parallelmark","incircle","circumcircle","measure","distance","formula","text"]},
        "points":{"type":"array","minItems":1,"maxItems":769,"items":{"oneOf":[
            {"type":"object","additionalProperties":false,"required":["id"],"properties":{"id":{"type":"integer","minimum":1},"side":{"type":"integer","minimum":0,"maximum":2}}},
            {"type":"object","additionalProperties":false,"required":["draftIndex"],"properties":{"draftIndex":{"type":"integer","minimum":0,"maximum":768}}},
            {"type":"object","additionalProperties":false,"required":["position"],"properties":{"position":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"number"}}}}
        ]}},"arities":{"type":"array","maxItems":256,"items":{"type":"integer","minimum":1,"maximum":3}},"branch":{"type":"integer","minimum":1,"maximum":3},"content":{"type":"string","minLength":1}
    }});
    let construction = json!({"type":"object","additionalProperties":false,"required":["op","mode","ids"],"properties":{"op":{"const":"construct"},"mode":{"enum":["pointon","tangentat","trim","union","intersection","difference","xor","center"]},"ids":{"type":"array","minItems":1,"maxItems":2,"uniqueItems":true,"items":{"type":"integer","minimum":1}},"parameters":{"type":"array","maxItems":2,"items":{"type":"number"}}}});
    json!({"tools":[
        {"name":"scene.helperPreview","description":msg::helper_preview(),"inputSchema":empty},
        {"name":"scene.inspect", "description":msg::inspect(),"inputSchema":empty},
        {"name":"scene.dependencies","description":msg::dependencies(),
         "inputSchema":{"type":"object","additionalProperties":false,
            "required":["name"],"properties":{"name":{"type":"string","minLength":1}}}},
        {"name":"scene.apply", "description":msg::apply(),
         "inputSchema":{"type":"object","additionalProperties":false,
            "required":["revision","preview","edits"],
            "properties":{
                "revision":{"type":"integer","minimum":0},
                "preview":{"type":"boolean"},
                "edits":{"type":"array","minItems":1,"items":{"oneOf":[
                    drawing,
                    construction,
                    edit("keepHelper",&["name"]), edit("cleanupHelpers",&["names"]),
                    edit("apply",&["source"]), edit("append",&["source"]), edit("fit",&[]), edit("publicationScale",&["publication"]), edit("mathFont",&["font"]),
                    edit("move",&["name","x","y"]), edit("setSlider",&["name","value"]), edit("setScalar",&["name","expression"]), edit("setFunction",&["name","expression"]), edit("setExpressionPoint",&["name","expressions"]), edit("setCurve",&["name","expressions","domain"]), edit("setPlaneCurve",&["name","expressions"]), edit("setPath",&["name","definition"]), edit("setRegion",&["name","definition"]), edit("setCurveOperation",&["name","definition"]),
                    edit("label",&["name","offset"]),
                    edit("rename",&["name","to"]), style, edit("resetstyle",&["name"]),
                    edit("visibility",&["name","visible"]), edit("pointlabel",&["name","visible"]),
                    edit("lock",&["name","locked"]), edit("delete",&["name","cascade"]),
                    edit("arrange",&["names","mode"]), edit("translate",&["names","delta"]), edit("deleteMany",&["names","cascade"])
                ]}}
            }
        }},
        {"name":"render.preview","description":msg::preview(),"inputSchema":empty}
    ]})
}
