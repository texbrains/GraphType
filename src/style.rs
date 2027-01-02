//! Sparse presentation overrides, shared by native items and style edits.
use crate::{messages as msg, Item, Kind, Quantity, Unit};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dash {
    Solid,
    Dashed,
    Dotted,
    DashDot,
}

impl Dash {
    pub(crate) fn pattern(self, width: f64) -> Vec<f64> {
        let units: &[f64] = match self {
            Self::Solid => &[],
            Self::Dashed => &[4., 2.],
            Self::Dotted => &[1., 2.],
            Self::DashDot => &[4., 2., 1., 2.],
        };
        units.iter().map(|n| n * width).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArrowStyle {
    End,
    Start,
    Both,
    None,
    Open,
}

// Omitted fields leave that property alone. An explicit null is not a value.
fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Style {
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub width: Option<f64>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub dash: Option<Dash>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub fill: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub opacity: Option<f64>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub fill_opacity: Option<f64>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub stroke_opacity: Option<f64>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub arrow: Option<ArrowStyle>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub font_size: Option<f64>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub point_radius: Option<f64>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub precision: Option<u8>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub unit: Option<Unit>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StyleEdit {
    pub name: String,
    #[serde(default, deserialize_with = "present")]
    pub color: Option<String>,
    #[serde(flatten)]
    pub style: Style,
}

impl Kind {
    pub fn default_width(&self) -> f64 {
        match self {
            Self::Circle(_) | Self::Incircle(_) | Self::Circumcircle(_) => 2.8,
            Self::Triangle(_) => 3.2,
            Self::Arrow(_) => 3.,
            Self::Segment(_)
            | Self::Path { .. }
            | Self::CurveOperation {
                op: crate::CurveOp::Trim | crate::CurveOp::Locus,
                ..
            } => 2.5,
            Self::Region { .. } => 1.8,
            Self::Coordinates { .. } => 1.2,
            Self::Function { .. }
            | Self::Parametric { .. }
            | Self::Polar { .. }
            | Self::Conic { .. }
            | Self::Implicit { .. } => 2.2,
            _ => 2.,
        }
    }

    pub fn default_font_size(&self) -> Option<f64> {
        match self {
            Self::Text { block, .. } => Some(block.size),
            Self::Axis { .. } | Self::Legend { .. } | Self::Measure(_) => Some(20.),
            Self::Coordinates { .. } => Some(16.),
            Self::Formula { .. } | Self::CurveLabel { .. } => Some(32.),
            _ if self.is_point() => Some(32.),
            _ => None,
        }
    }
}

impl Style {
    pub(crate) fn validate(&self, kind: &Kind, measured: Option<Quantity>) -> Result<(), String> {
        if matches!(
            kind,
            Kind::Scalar { .. }
                | Kind::Slider { .. }
                | Kind::GeometryValue { .. }
                | Kind::NamedFunction { .. }
        ) && self != &Self::default()
        {
            return Err(msg::unsupported_style(kind.appearance().0));
        }
        let label = kind.default_font_size().is_some();
        let closed = matches!(
            kind,
            Kind::Circle(_) | Kind::Incircle(_) | Kind::Circumcircle(_) | Kind::Triangle(_)
        ) || matches!(kind, Kind::Path { spec, .. } if spec.closed)
            || matches!(kind, Kind::Region { .. });
        if (self.point_radius.is_some() && !kind.is_point())
            || (label && (self.width.is_some() || self.dash.is_some()))
            || (!label && self.font_size.is_some())
            || (!closed && (self.fill.is_some() || self.fill_opacity.is_some()))
            || (label && self.stroke_opacity.is_some())
            || (!matches!(kind, Kind::Arrow(_)) && self.arrow.is_some())
            || (measured.is_none() && (self.precision.is_some() || self.unit.is_some()))
        {
            return Err(msg::unsupported_style(kind.appearance().0));
        }
        if self.width.is_some_and(|v| !(0.25..=24.).contains(&v))
            || self.opacity.is_some_and(|v| !(0.0..=1.).contains(&v))
            || self.fill_opacity.is_some_and(|v| !(0.0..=1.).contains(&v))
            || self
                .stroke_opacity
                .is_some_and(|v| !(0.0..=1.).contains(&v))
            || self.font_size.is_some_and(|v| !(1.0..=512.).contains(&v))
            || self
                .point_radius
                .is_some_and(|v| !(0.75..=24.).contains(&v))
        {
            return Err(msg::style_range().into());
        }
        if self.precision.is_some_and(|p| p > 9) {
            return Err(msg::measurement_precision().into());
        }
        if let (Some(quantity), Some(unit)) = (measured, self.unit) {
            if !quantity.accepts(unit) {
                return Err(msg::measurement_unit().into());
            }
        }
        if let Some(fill) = self.fill.as_deref().filter(|s| *s != "none") {
            crate::model::check_color(fill)?;
        }
        Ok(())
    }
}

impl StyleEdit {
    pub(crate) fn apply(
        self,
        item: &mut Item,
        kind: &Kind,
        measured: Option<Quantity>,
    ) -> Result<(), String> {
        let s = self.style;
        if self.color.is_none() && s == Style::default() {
            return Err(msg::empty_style().into());
        }
        s.validate(kind, measured)?;
        if let Some(color) = self.color {
            crate::model::check_color(&color)?;
            item.color = color;
        }
        let old = &mut item.style;
        old.width = s.width.or(old.width).filter(|w| *w != kind.default_width());
        old.dash = s.dash.or(old.dash).filter(|d| *d != Dash::Solid);
        if let Some(fill) = s.fill {
            old.fill = (fill != "none" || matches!(kind, Kind::Region { .. })).then_some(fill);
        }
        old.opacity = s.opacity.or(old.opacity).filter(|o| *o != 1.);
        old.fill_opacity = s.fill_opacity.or(old.fill_opacity).filter(|o| *o != 1.);
        old.stroke_opacity = s.stroke_opacity.or(old.stroke_opacity).filter(|o| *o != 1.);
        old.arrow = s.arrow.or(old.arrow).filter(|a| *a != ArrowStyle::End);
        old.font_size = s.font_size.or(old.font_size);
        old.point_radius = s.point_radius.or(old.point_radius).filter(|r| *r != 7.5);
        old.precision = s.precision.or(old.precision).filter(|p| *p != 2);
        if let (Some(quantity), Some(unit)) = (measured, s.unit) {
            old.unit = (unit != quantity.default_unit()).then_some(unit);
        }
        Ok(())
    }
}
