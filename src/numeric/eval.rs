//! Finite real evaluation and stable localized runtime diagnostics.
use super::{Expr, Function, NodeKind, MAX_EVAL_STEPS};
use crate::messages as msg;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvalError {
    UndefinedVariable(String),
    Domain,
    Precision,
    DivisionByZero,
    NonFinite,
    Budget,
}

impl EvalError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::UndefinedVariable(_) => "undefined_variable",
            Self::Domain => "domain",
            Self::Precision => "precision",
            Self::DivisionByZero => "division_by_zero",
            Self::NonFinite => "non_finite",
            Self::Budget => "budget",
        }
    }

    /// A localized category without dynamic variable details, for compact
    /// persistent warning records which retain only stable error codes.
    pub fn generic_message(code: &str) -> &'static str {
        match code {
            "undefined_variable" => msg::expr_undefined_generic(),
            "domain" => msg::expr_domain(),
            "precision" => msg::expr_precision(),
            "division_by_zero" => msg::expr_division_zero(),
            "non_finite" => msg::expr_nonfinite(),
            "budget" => msg::expr_budget(),
            _ => msg::expr_evaluation_failed(),
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::UndefinedVariable(name) => msg::expr_undefined(name),
            Self::Domain => msg::expr_domain().into(),
            Self::Precision => msg::expr_precision().into(),
            Self::DivisionByZero => msg::expr_division_zero().into(),
            Self::NonFinite => msg::expr_nonfinite().into(),
            Self::Budget => msg::expr_budget().into(),
        }
    }
}

impl std::fmt::Display for EvalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}
impl std::error::Error for EvalError {}

impl Expr {
    pub fn eval(
        &self,
        x: Option<f64>,
        resolve: impl Fn(&str) -> Option<f64>,
    ) -> Result<f64, EvalError> {
        let mut remaining = MAX_EVAL_STEPS;
        self.evaluate(
            self.root,
            x.map(|value| ("x", value)),
            &resolve,
            &mut remaining,
        )
    }

    pub fn eval_local(
        &self,
        local: &str,
        value: f64,
        resolve: impl Fn(&str) -> Option<f64>,
    ) -> Result<f64, EvalError> {
        let mut remaining = MAX_EVAL_STEPS;
        self.evaluate(self.root, Some((local, value)), &resolve, &mut remaining)
    }

    pub(super) fn evaluate(
        &self,
        index: usize,
        local: Option<(&str, f64)>,
        resolve: &impl Fn(&str) -> Option<f64>,
        remaining: &mut usize,
    ) -> Result<f64, EvalError> {
        *remaining = remaining.checked_sub(1).ok_or(EvalError::Budget)?;
        let value = match &self.nodes[index].kind {
            NodeKind::Number(value) => *value,
            NodeKind::Variable(i) => {
                let name = &self.variables[*i].0;
                local
                    .filter(|(symbol, _)| *symbol == name)
                    .map(|(_, value)| value)
                    .or_else(|| resolve(name))
                    .ok_or_else(|| EvalError::UndefinedVariable(name.clone()))?
            }
            NodeKind::Negate(child) => -self.evaluate(*child, local, resolve, remaining)?,
            NodeKind::Binary(op, a, b) => {
                let a = self.evaluate(*a, local, resolve, remaining)?;
                let b = self.evaluate(*b, local, resolve, remaining)?;
                op.eval(a, b)?
            }
            NodeKind::Call(forward, args) => {
                let a = self.evaluate(args[0], local, resolve, remaining)?;
                match forward {
                    // Do not evaluate the unused branch: its domain, variable
                    // errors and step cost must not affect the selected branch.
                    Function::If => {
                        let branch = if a != 0. { 1 } else { 2 };
                        self.evaluate(args[branch], local, resolve, remaining)?
                    }
                    Function::Min => a.min(self.evaluate(args[1], local, resolve, remaining)?),
                    Function::Max => a.max(self.evaluate(args[1], local, resolve, remaining)?),
                    _ => forward.unary(a)?,
                }
            }
        };
        if value.is_finite() {
            Ok(value)
        } else {
            Err(EvalError::NonFinite)
        }
    }
}
