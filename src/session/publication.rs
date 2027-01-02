//! Publication requests reuse the confirmed editor and display list.
use super::{decode, Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use graphtype::{messages as msg, DisplayList, PdfPage};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageRequest {
    size: [f64; 2],
    margins: [f64; 4],
}

impl Session {
    pub(super) fn export_request(&self, request: &Value) -> Result<Value, String> {
        let name = request
            .get("format")
            .map(|v| v.as_str().ok_or_else(msg::unknown_format))
            .transpose()?
            .unwrap_or("svg");
        let page = request.get("page");
        if page.is_some() && (name != "pdf" || request.get("region").is_none()) {
            return Err(msg::export_region().into());
        }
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
                .transpose()?;
            // A page request without width explicitly means fit to its
            // printable area; document scale is chosen by the print UI.
            let width = if page.is_none() {
                width.or_else(|| {
                    self.editor
                        .current()
                        .document()
                        .publication
                        .as_ref()
                        .and_then(|s| s.mm_per_world_unit)
                        .map(|mm| (bounds[2] - bounds[0]) / list.frame.scale * mm * (96. / 25.4))
                })
            } else {
                width
            };
            let page = page
                .map(|value| {
                    let request = decode::<PageRequest>(value.clone())?;
                    PdfPage::new(bounds, width, request.size, request.margins)
                })
                .transpose()?;
            // Output enlargement changes the approximation error in
            // physical page space. Refine plot strokes without moving
            // chart labels or modifying editable inputs. The normal
            // export path still validates the original output width.
            let quality = page
                .map(PdfPage::scale)
                .or_else(|| width.map(|width| width / (bounds[2] - bounds[0])))
                .filter(|factor| factor.is_finite() && *factor > 1.)
                .unwrap_or(1.);
            let list = if quality > 1. {
                list.publication_quality(self.editor.current(), quality)?
            } else {
                list
            };
            if matches!(name, "pdf" | "emf") {
                let bytes = if let Some(page) = page {
                    list.pdf_page(page)?
                } else if name == "pdf" {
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
