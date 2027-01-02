//! World-space measurements shared by the inspector and drawing labels.
use crate::{geometry::Angle, GeometryAccessor, Kind, Point, Shape, Style};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Quantity {
    Length,
    Radius,
    Angle,
    Area,
    Coordinates,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Measurement {
    Scalar(f64),
    Position(Point),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    None,
    Mm,
    Cm,
    M,
    Km,
    In,
    Ft,
    Deg,
    Rad,
}

impl Kind {
    /// Targets for a measurement label. The inspector also shows auxiliary
    /// values such as line directions and annotation anchors.
    pub fn quantity(&self) -> Option<Quantity> {
        match self {
            Self::Segment(_) | Self::Arrow(_) => Some(Quantity::Length),
            Self::Circle(_) | Self::Incircle(_) | Self::Circumcircle(_) => Some(Quantity::Radius),
            Self::Angle(_) | Self::RightAngle(_) => Some(Quantity::Angle),
            Self::Triangle(_) => Some(Quantity::Area),
            _ if self.is_point() => Some(Quantity::Coordinates),
            _ => None,
        }
    }
}

impl GeometryAccessor {
    /// Raw numeric geometry, independent of annotation precision or units.
    pub(crate) fn evaluate(self, shape: Shape) -> Option<f64> {
        let value = match (self, shape) {
            (Self::AngleValue, Shape::Angle(corners, _)) => Angle::new(corners)?.radians(),
            (Self::XCoord, Shape::Point((x, _))) => x,
            (Self::YCoord, Shape::Point((_, y))) => y,
            (Self::Length, Shape::Segment(_) | Shape::Arrow(_))
            | (Self::Radius, Shape::Circle(_))
            | (Self::Area, Shape::Triangle(_)) => match shape.measurement()? {
                Measurement::Scalar(value) => value,
                Measurement::Position(_) => return None,
            },
            _ => return None,
        };
        value.is_finite().then_some(value)
    }
}

impl Shape {
    pub fn measurement(self) -> Option<Measurement> {
        let value = match self {
            Self::Scalar(_)
            | Self::Function
            | Self::Conic(_)
            | Self::Implicit
            | Self::Path
            | Self::Region
            | Self::FunctionDefinition => return None,
            Self::Coordinates(c) => return Some(Measurement::Position(c.origin)),
            Self::Point((x, y)) | Self::Formula((x, y)) => {
                return (x.is_finite() && y.is_finite()).then_some(Measurement::Position((x, y)));
            }
            Self::Circle(c) => c.radius,
            Self::Line([a, b]) => (b.1 - a.1).atan2(b.0 - a.0).to_degrees().rem_euclid(180.),
            Self::Angle(corners, _) => Angle::new(corners)?.degrees(),
            Self::Segment([a, b]) | Self::Arrow([a, b]) | Self::Ticks([a, b], _, _) => {
                (b.0 - a.0).hypot(b.1 - a.1)
            }
            Self::Triangle([a, b, c]) => {
                let (ux, uy) = (b.0 - a.0, b.1 - a.1);
                let (vx, vy) = (c.0 - a.0, c.1 - a.1);
                let twice = ux * vy - uy * vx;
                if twice.is_finite() {
                    twice.abs() / 2.
                } else {
                    // The products can overflow even when the area fits.
                    let scale = ux.abs().max(uy.abs()).max(vx.abs()).max(vy.abs());
                    let cross = (ux / scale) * (vy / scale) - (uy / scale) * (vx / scale);
                    cross.abs() * (scale / 2.) * scale
                }
            }
        };
        value.is_finite().then_some(Measurement::Scalar(value))
    }
}

impl Quantity {
    pub fn default_unit(self) -> Unit {
        if self == Self::Angle {
            Unit::Deg
        } else {
            Unit::None
        }
    }

    pub fn accepts(self, unit: Unit) -> bool {
        (self == Self::Angle) == matches!(unit, Unit::Deg | Unit::Rad)
    }

    /// Length units describe the author's world coordinates, independent of
    /// the page scale. Only changing the angular unit converts the value.
    pub fn format(self, value: Measurement, style: &Style) -> String {
        let unit = style.unit.unwrap_or_else(|| self.default_unit());
        let precision = usize::from(style.precision.unwrap_or(2));
        let number = |x: f64| {
            let mut s = format!("{x:.precision$}");
            if s.starts_with('-') && s[1..].bytes().all(|b| b == b'0' || b == b'.') {
                s.remove(0);
            }
            s
        };
        let mut text = match value {
            Measurement::Position((x, y)) => format!("({}, {})", number(x), number(y)),
            Measurement::Scalar(x) if unit == Unit::Rad => number(x.to_radians()),
            Measurement::Scalar(x) => number(x),
        };
        text.push_str(match unit {
            Unit::None => "",
            Unit::Mm => " mm",
            Unit::Cm => " cm",
            Unit::M => " m",
            Unit::Km => " km",
            Unit::In => " in",
            Unit::Ft => " ft",
            Unit::Deg => "°",
            Unit::Rad => " rad",
        });
        if self == Self::Area && unit != Unit::None {
            text.push('²');
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{construction::Construction, syntax::compile};
    use Measurement::{Position, Scalar};

    #[test]
    fn labels_follow_world_anchors_for_each_quantity() {
        let program = compile(
            "A=(1,2)\nB=(4,2)\nC=(1,8)\nD=midpoint(B,C)\ns=segment(A,B)\nv=arrow(A,C)\n\
             c=circle(A,C)\na=angle(B,A,C)\nt=triangle(A,B,C)\n\
             xy=measure(D)\nl=measure(s)\nh=measure(v)\nr=measure(c)\nd=measure(a)\nz=measure(t)",
        )
        .unwrap();
        let scene = Construction::evaluate(&program.decls, program.order, None);
        for (name, point) in [
            ("xy", (2.5, 5.)),
            ("l", (2.5, 2.)),
            ("h", (1., 5.)),
            ("r", (7., 2.)),
            ("d", (1., 2.)),
            ("z", (2., 4.)),
        ] {
            assert_eq!(scene.shape(name), Some(Shape::Formula(point)), "{name}");
        }
    }

    #[test]
    fn interior_angle_is_independent_of_scale_and_orientation() {
        let origin = (0., 0.);
        for s in [1e-200, 1., 1e200] {
            let (a, b) = ((s, 0.), (-s, s));
            for corners in [[a, origin, b], [b, origin, a]] {
                let angle = Shape::Angle(corners, false);
                let Some(Scalar(degrees)) = angle.measurement() else {
                    panic!("nondegenerate angle");
                };
                assert!((degrees - 135.).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn area_includes_zero_but_never_returns_infinity() {
        let area = |b, c| Shape::Triangle([(0., 0.), b, c]).measurement();
        assert_eq!(area((4., 6.), (2., 3.)), Some(Scalar(0.)));
        assert_eq!(area((0., 3.), (4., 0.)), Some(Scalar(6.)));
        let Some(Scalar(large)) = area((1e154, 0.), (0., 2e154)) else {
            panic!("finite triangle area");
        };
        assert!((large / 1e308 - 1.).abs() < 1e-14);
        assert_eq!(area((1e200, 0.), (0., 1e200)), None);
    }

    #[test]
    fn labels_round_for_display_and_convert_only_angular_units() {
        let style = |unit, precision| Style {
            unit: Some(unit),
            precision: Some(precision),
            ..Style::default()
        };
        let angle = Scalar(90.);
        assert_eq!(Quantity::Angle.format(angle, &Style::default()), "90.00°");
        assert_eq!(
            Quantity::Angle.format(angle, &style(Unit::Rad, 4)),
            "1.5708 rad"
        );
        let cm = style(Unit::Cm, 2);
        assert_eq!(Quantity::Length.format(Scalar(5.), &cm), "5.00 cm");
        assert_eq!(Quantity::Radius.format(Scalar(0.236), &cm), "0.24 cm");
        assert_eq!(Quantity::Area.format(Scalar(8.), &cm), "8.00 cm²");
        let xy = Position((-0.0001, -2.));
        assert_eq!(Quantity::Coordinates.format(xy, &cm), "(0.00, -2.00) cm");
        assert_eq!(
            Quantity::Coordinates.format(xy, &style(Unit::M, 0)),
            "(0, -2) m"
        );
    }
}
