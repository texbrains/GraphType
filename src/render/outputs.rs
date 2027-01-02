//! Publication boundary: order ink, clip infinite lines and dispatch formats.
use super::{marks, DisplayList, Graphic, InkKind};
use crate::{
    paint::Paint,
    placement::{overlaps, Bounds},
    publication::{self, Format},
    Point, Shape, Style,
};

impl DisplayList {
    /// Finite visible ink, including annotations, with a modest margin.
    /// Infinite lines are clipped only by the selected export or view region.
    pub fn automatic_region(&self) -> Bounds {
        let mut bounds: Option<Bounds> = None;
        for node in self.nodes.values() {
            if node.is_infinite_line() || !node.visible_ink() {
                continue;
            }
            let [l, t, r, b] = node.paint_bounds();
            bounds = Some(match bounds {
                None => [l, t, r, b],
                Some([a, c, d, e]) => [a.min(l), c.min(t), d.max(r), e.max(b)],
            });
        }
        bounds.map_or([0., 0., 900., 640.], |[l, t, r, b]| {
            let pad = 24.;
            [l - pad, t - pad, r + pad, b + pad]
        })
    }

    fn ordered(&self) -> impl Iterator<Item = (&Paint, Point, &Style)> {
        let mut ordered: Vec<_> = self.nodes.values().collect();
        ordered.sort_by_key(|n| (n.layer, n.order));
        ordered
            .into_iter()
            .map(|n| (&n.ink.body, n.offset, &n.ink.style))
    }

    // Retain the canonical geometry and label positions. Only the
    // publication boundary clips an infinite line to finite endpoints.
    fn region_nodes(&self, region: Bounds) -> Vec<(&Graphic, Option<Paint>)> {
        let mut parts = Vec::new();
        for node in self.nodes.values() {
            let replacement = if let InkKind::Mark {
                shape: Shape::Line(points),
                ..
            } = node.ink.kind
            {
                let width = node.ink.body.width();
                let [l, t, r, b] = region;
                let pad = width / 2. + 1.;
                let Some([a, b]) = marks::clipped(
                    points.map(|p| self.frame.project(p)),
                    [l - pad, t - pad, r + pad, b + pad],
                ) else {
                    continue;
                };
                Some(Paint::Segment {
                    line: [a.0, a.1, b.0, b.1],
                    stroke: node.ink.color.clone(),
                    width,
                })
            } else {
                if !overlaps(node.bounds, region) {
                    continue;
                }
                None
            };
            parts.push((node, replacement));
        }
        parts.sort_by_key(|(node, _)| (node.layer, node.order));
        parts
    }

    fn region_parts<'a>(
        nodes: &'a [(&'a Graphic, Option<Paint>)],
    ) -> impl Iterator<Item = (&'a Paint, Point, &'a Style)> {
        nodes.iter().map(|(node, body)| {
            (
                body.as_ref().unwrap_or(&node.ink.body),
                node.offset,
                &node.ink.style,
            )
        })
    }

    /// Publish a finite rectangle of a workspace list, at its native scale
    /// or an explicitly requested physical width in CSS pixels.
    pub fn export_region(
        &self,
        format: Format,
        bounds: Bounds,
        width: Option<f64>,
    ) -> Result<String, String> {
        self.check_publication()?;
        let sheet = publication::Sheet::new(bounds, width)?;
        let nodes = self.region_nodes(bounds);
        let parts = Self::region_parts(&nodes);
        match format {
            Format::Tikz => crate::tikz::write_in(parts, sheet, self.math_font),
            _ => publication::svg_in(parts, format, sheet),
        }
    }

    pub fn pdf_region(&self, bounds: Bounds, width: Option<f64>) -> Result<Vec<u8>, String> {
        self.check_publication()?;
        let sheet = publication::Sheet::new(bounds, width)?;
        let nodes = self.region_nodes(bounds);
        crate::vector::pdf_in(Self::region_parts(&nodes), sheet)
    }

    /// Publish the same finite crop on a physical paper with margins.
    pub fn pdf_page(&self, page: publication::PdfPage) -> Result<Vec<u8>, String> {
        self.check_publication()?;
        let nodes = self.region_nodes(page.sheet.bounds);
        crate::vector::pdf_page(Self::region_parts(&nodes), page.sheet, Some(page))
    }

    pub fn emf_region(&self, bounds: Bounds, width: Option<f64>) -> Result<Vec<u8>, String> {
        self.check_publication()?;
        let sheet = publication::Sheet::new(bounds, width)?;
        let nodes = self.region_nodes(bounds);
        crate::vector::emf_in(Self::region_parts(&nodes), sheet)
    }

    fn check_publication(&self) -> Result<(), String> {
        match &self.publication_error {
            Some(error) => Err(error.clone()),
            None => Ok(()),
        }
    }

    pub fn pdf(&self) -> Result<Vec<u8>, String> {
        self.check_publication()?;
        crate::vector::pdf(self.ordered())
    }

    pub fn emf(&self) -> Result<Vec<u8>, String> {
        self.check_publication()?;
        crate::vector::emf(self.ordered())
    }

    pub fn export(&self, format: Format) -> Result<String, String> {
        self.check_publication()?;
        let parts = self.ordered();
        match format {
            Format::Tikz => crate::tikz::write(parts, self.math_font),
            _ => publication::svg(parts, format),
        }
    }
    /// In-editor preview, including incomplete constructions. Use export for publication.
    pub fn svg(&self) -> String {
        publication::svg(self.ordered(), Format::Svg)
            .expect("outlined SVG uses only resolved paths")
    }
}
