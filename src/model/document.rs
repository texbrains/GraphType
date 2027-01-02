//! Editable native document schema and declaration metadata validation.
use crate::construction::Construction;
use crate::{messages as msg, Declaration, Frame, Kind, Point, Quantity, Style};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Item {
    pub id: u32,
    pub color: String,
    #[serde(flatten)]
    pub style: Style,
    /// Label center relative to its anchor, in page units. None requests automatic placement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<Point>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub label_hidden: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Created by an interactive construction as a hidden free input.
    /// Provenance only; future cleanup must separately check the live DAG.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_helper: bool,
}

/// Publication scale is independent of geometry, model-unit labels and the camera.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationScale {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mm_per_world_unit: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_unit: Option<String>,
}

impl PublicationScale {
    pub(super) fn validate(&self) -> Result<(), String> {
        if self
            .mm_per_world_unit
            .is_some_and(|v| !(1e-9..=1e9).contains(&v))
            || self.model_unit.as_ref().is_some_and(|v| {
                v.trim() != v
                    || v.is_empty()
                    || v.chars().count() > 64
                    || v.chars().any(char::is_control)
            })
        {
            return Err(msg::publication_scale().into());
        }
        Ok(())
    }
}

/// Document-level mathematical typography. The default is omitted from native
/// drawings so existing documents retain their exact layout and representation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MathFont {
    #[default]
    ComputerModern,
    Times,
}

impl MathFont {
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<Frame>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publication: Option<PublicationScale>,
    #[serde(
        default,
        rename = "mathFont",
        skip_serializing_if = "MathFont::is_default"
    )]
    pub math_font: MathFont,
    pub source: String,
    pub objects: BTreeMap<String, Item>,
}

pub(crate) fn check_color(color: &str) -> Result<(), String> {
    if color.len() == 7
        && color.starts_with('#')
        && color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
    {
        Ok(())
    } else {
        Err(msg::invalid_color().into())
    }
}

impl Kind {
    pub fn appearance(&self) -> (&'static str, &'static str) {
        match self {
            Self::Scalar { .. } => ("scalar", "#59657d"),
            Self::GeometryValue { .. } => ("geometryvalue", "#59657d"),
            Self::ExpressionPoint { .. } => ("expressionpoint", "#8756c5"),
            Self::Slider { .. } => ("slider", "#59657d"),
            Self::Parametric { .. } => ("parametric", "#3565ed"),
            Self::Polar { .. } => ("polar", "#3565ed"),
            Self::CurveOperation { op, .. } => (
                op.name(),
                if matches!(
                    op,
                    crate::CurveOp::Point
                        | crate::CurveOp::Intersection
                        | crate::CurveOp::LevelIntersection
                ) {
                    "#8756c5"
                } else {
                    "#3565ed"
                },
            ),
            Self::CurveLabel { .. } => ("curvelabel", "#252d41"),
            Self::Coordinates { .. } => ("coords", "#59657d"),
            Self::Function { .. } => ("plot", "#3565ed"),
            Self::Conic { .. } => ("conic", "#3565ed"),
            Self::Implicit { .. } => ("implicit", "#8756c5"),
            Self::NamedFunction { .. } => ("function", "#59657d"),
            Self::Line(_) => ("line", "#59657d"),
            Self::Intersect(..) | Self::Common(_) => ("intersect", "#8756c5"),
            Self::Foot(_) => ("foot", "#8756c5"),
            Self::Parallel(_) => ("parallel", "#59657d"),
            Self::Perpendicular(_) => ("perpendicular", "#59657d"),
            Self::Bisector(_) => ("bisector", "#3565ed"),
            Self::LineBisector(..) => ("linebisector", "#3565ed"),
            Self::Tangent(..) => ("tangent", "#3565ed"),
            Self::Angle(_) => ("angle", "#e36545"),
            Self::RightAngle(_) => ("rightangle", "#e36545"),
            Self::Ticks(..) => ("ticks", "#252d41"),
            Self::ParallelMark(..) => ("parallelmark", "#252d41"),
            Self::Midpoint(_) => ("midpoint", "#8756c5"),
            Self::Center(_) => ("center", "#8756c5"),
            Self::Region { .. } => ("region", "#4774ca"),
            Self::Path { spec, .. } => (if spec.closed { "closedpath" } else { "path" }, "#3565ed"),
            Self::Segment(_) => ("segment", "#59657d"),
            Self::Arrow(_) => ("arrow", "#3565ed"),
            Self::Measure(_) => ("measure", "#252d41"),
            Self::Formula { .. } => ("formula", "#252d41"),
            Self::Text { .. } => ("text", "#252d41"),
            Self::Axis { .. } => ("axis", "#45546c"),
            Self::Legend { .. } => ("legend", "#252d41"),
            Self::Circle(_) => ("circle", "#3565ed"),
            Self::Point(..) => ("point", "#252d41"),
            Self::Triangle(_) => ("triangle", "#252d41"),
            Self::Incircle(_) => ("incircle", "#e36545"),
            Self::Circumcircle(_) => ("circumcircle", "#3565ed"),
        }
    }
}

impl Declaration {
    // Resolve the quantity from the declaration, even when the geometry is undefined.
    pub(super) fn measured(
        &self,
        decls: &[Declaration],
        geometry: &Construction,
    ) -> Option<Quantity> {
        let Kind::Measure(target) = &self.kind else {
            return None;
        };
        decls[geometry.index(target)?].kind.quantity()
    }

    pub(super) fn check_point(&self) -> Result<(), String> {
        if !self.kind.is_point() {
            return Err(msg::line(self.line, msg::not_point(&self.name)));
        }
        Ok(())
    }

    pub(super) fn check_label(&self, offset: Option<Point>) -> Result<(), String> {
        if !self.kind.is_point()
            && !matches!(
                self.kind,
                Kind::Formula { .. }
                    | Kind::CurveLabel { .. }
                    | Kind::Text { .. }
                    | Kind::Legend { .. }
                    | Kind::Measure(_)
            )
        {
            return Err(msg::line(self.line, msg::no_label(&self.name)));
        }
        if let Some((x, y)) = offset {
            if !(x.abs() <= 10_000. && y.abs() <= 10_000.) {
                return Err(msg::line(self.line, msg::offset_range()));
            }
        }
        Ok(())
    }
}
