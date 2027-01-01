//! Publication requests reuse the confirmed editor and display list.
use super::{decode, Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use graphtype::{messages as msg, DisplayList};
use serde_json::{json, Value};

impl Session {
    pub(super) fn export_request(&self, request: &Value) -> Result<Value, String> {
        let name = request
            .get("format")
            .map(|v| v.as_str().ok_or_else(msg::unknown_format))
            .transpose()?
            .unwrap_or("svg");
        if let Some(region) = request.get("region") {
            let list = DisplayList::build_workspace(self.editor.current(), self.last.as_ref())?;
            let bounds = match region.as_str() {
                Some("auto") => list.automatic_region(),
                Some("paper") => [0., 0., 900., 640.],
                Some(_) => return Err(msg::export_region().into()),
                None => decode::<[f64; 4]>(region.clone())?,
            };
            let width = request
                .get("width")
                .map(|w| decode::<f64>(w.clone()))
                .transpose()?
                .or_else(|| {
                    self.editor
                        .current()
                        .document()
                        .publication
                        .as_ref()
                        .and_then(|s| s.mm_per_world_unit)
                        .map(|mm| (bounds[2] - bounds[0]) / list.frame.scale * mm * (96. / 25.4))
                });
            // Output enlargement changes the approximation error in
            // physical page space. Refine plot strokes without moving
            // chart labels or modifying editable inputs. The normal
            // export path still validates the original output width.
            let quality = width
                .map(|width| width / (bounds[2] - bounds[0]))
                .filter(|factor| factor.is_finite() && *factor > 1.)
                .unwrap_or(1.);
            let list = if quality > 1. {
                list.publication_quality(self.editor.current(), quality)?
            } else {
                list
            };
            if matches!(name, "pdf" | "emf") {
                let bytes = if name == "pdf" {
                    list.pdf_region(bounds, width)?
                } else {
                    list.emf_region(bounds, width)?
                };
                return Ok(json!({"ok":true,"base64":STANDARD.encode(bytes)}));
            }
            let format = graphtype::Format::parse(name)?;
            let key = if format == graphtype::Format::Tikz {
                "tikz"
            } else {
                "svg"
            };
            return Ok(json!({"ok":true,(key):list.export_region(format, bounds, width)?}));
        }
        if request.get("width").is_some() {
            return Err(msg::export_region().into());
        }
        if matches!(name, "pdf" | "emf") {
            let page = DisplayList::build(self.editor.current(), self.last.as_ref())?;
            let bytes = if name == "pdf" {
                page.pdf()?
            } else {
                page.emf()?
            };
            return Ok(json!({"ok":true,"base64":STANDARD.encode(bytes)}));
        }
        let format = graphtype::Format::parse(name)?;
        let key = if format == graphtype::Format::Tikz {
            "tikz"
        } else {
            "svg"
        };
        Ok(json!({"ok":true,(key):self.export(format)?}))
    }
}
