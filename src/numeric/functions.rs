//! Operator precedence and real-valued arithmetic/function semantics.
use super::EvalError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Binary {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Equal,
    NotEqual,
}

impl Binary {
    pub(super) fn comparison(self) -> bool {
        matches!(
            self,
            Self::Less
                | Self::LessEqual
                | Self::Greater
                | Self::GreaterEqual
                | Self::Equal
                | Self::NotEqual
        )
    }

    pub(super) fn binding(self) -> (u8, u8) {
        match self {
            Self::Add | Self::Subtract => (3, 4),
            Self::Multiply | Self::Divide => (5, 6),
            // Equal binding powers deliberately make exponentiation right-associative.
            Self::Power => (7, 7),
            _ => (1, 2),
        }
    }

    pub(super) fn eval(self, a: f64, b: f64) -> Result<f64, EvalError> {
        Ok(match self {
            Self::Add => a + b,
            Self::Subtract => a - b,
            Self::Multiply => a * b,
            Self::Divide => {
                if b == 0. {
                    return Err(EvalError::DivisionByZero);
                }
                a / b
            }
            Self::Power => {
                if a == 0. && b < 0. {
                    return Err(EvalError::DivisionByZero);
                }
                if (a == 0. && b == 0.) || (a < 0. && b.fract() != 0.) {
                    return Err(EvalError::Domain);
                }
                a.powf(b)
            }
            Self::Less => f64::from(a < b),
            Self::LessEqual => f64::from(a <= b),
            Self::Greater => f64::from(a > b),
            Self::GreaterEqual => f64::from(a >= b),
            Self::Equal => f64::from(a == b),
            Self::NotEqual => f64::from(a != b),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Function {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sqrt,
    Exp,
    Ln,
    Log10,
    Abs,
    Floor,
    Ceil,
    Min,
    Max,
    If,
}

impl Function {
    pub(super) fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "sin" => Self::Sin,
            "cos" => Self::Cos,
            "tan" => Self::Tan,
            "asin" => Self::Asin,
            "acos" => Self::Acos,
            "atan" => Self::Atan,
            "sqrt" => Self::Sqrt,
            "exp" => Self::Exp,
            "ln" => Self::Ln,
            "log" | "log10" => Self::Log10,
            "abs" => Self::Abs,
            "floor" => Self::Floor,
            "ceil" => Self::Ceil,
            "min" => Self::Min,
            "max" => Self::Max,
            "if" => Self::If,
            _ => return None,
        })
    }

    pub(super) fn arity(self) -> usize {
        match self {
            Self::Min | Self::Max => 2,
            Self::If => 3,
            _ => 1,
        }
    }

    pub(super) fn unary(self, x: f64) -> Result<f64, EvalError> {
        Ok(match self {
            Self::Sin => x.sin(),
            Self::Cos => x.cos(),
            Self::Tan => {
                // f64 pi/2 has a nonzero computed cosine from rounding.
                // Treat a machine-resolution pole as outside the real domain.
                if x.cos().abs() <= f64::EPSILON {
                    return Err(EvalError::Domain);
                }
                x.tan()
            }
            Self::Asin if (-1. ..=1.).contains(&x) => x.asin(),
            Self::Acos if (-1. ..=1.).contains(&x) => x.acos(),
            Self::Atan => x.atan(),
            Self::Sqrt if x >= 0. => x.sqrt(),
            Self::Exp => x.exp(),
            Self::Ln if x > 0. => x.ln(),
            Self::Log10 if x > 0. => x.log10(),
            Self::Abs => x.abs(),
            Self::Floor => x.floor(),
            Self::Ceil => x.ceil(),
            Self::Asin | Self::Acos | Self::Sqrt | Self::Ln | Self::Log10 => {
                return Err(EvalError::Domain);
            }
            _ => unreachable!("compiled unary function"),
        })
    }
}
