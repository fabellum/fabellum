// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Typed expressions for native transitions. Each variable gets a numeric
//! Rust field id, independent of story spelling and Rust keywords.

use super::super::{expr::rust_float, ty::RustType as Kind};
use super::{CodegenError, Graph, error, rust_string};
use crate::ast::{AssignOp, BinOp, Expr, UnaryOp};

pub(super) struct Value {
    pub code: String,
    pub kind: Kind,
}

// Binary expressions and numeric casts are grouped for nesting. Remove
// exactly their outer pair at assignment and branch boundaries.
pub(super) fn standalone(s: &str) -> &str {
    if s == "()" {
        return s;
    }
    s.strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
        .unwrap_or(s)
}

impl Value {
    pub fn boolean(&self) -> String {
        let v = &self.code;
        match self.kind {
            Kind::Null => "true".into(),
            Kind::Result => format!("!matches!({v},fabellum_runtime::machine::ScreenResult::Null)"),
            Kind::Bool => v.clone(),
            Kind::Str => format!("!({v}).is_empty()"),
            Kind::Int => format!("({v}) != 0"),
            Kind::Float => format!("({v}) != 0.0"),
        }
    }

    pub fn into_type(self, target: Kind) -> Result<String, CodegenError> {
        if target == Kind::Result {
            let code = self.code;
            let name = target.name();
            return Ok(match self.kind {
                Kind::Null => format!("{{let _={code};{name}::Null}}"),
                Kind::Int => format!("{name}::Int({code})"),
                Kind::Bool => format!("{name}::Bool({code})"),
                Kind::Float => format!("{name}::Float({code})"),
                Kind::Str => format!("{name}::Str({code})"),
                Kind::Result => code,
            });
        }
        if self.kind == target {
            return Ok(self.code);
        }
        if self.kind == Kind::Int && target == Kind::Float {
            return Ok(format!("({} as f64)", self.code));
        }
        Err(error(format!(
            "cannot convert {} to {}",
            self.kind.fbl_name(),
            target.fbl_name()
        )))
    }

    fn binary(self, op: BinOp, rhs: Self) -> Result<Self, CodegenError> {
        if matches!(op, BinOp::And | BinOp::Or) {
            let symbol = if op == BinOp::And { "&&" } else { "||" };
            return Ok(Self {
                code: format!("(({}) {symbol} ({}))", self.boolean(), rhs.boolean()),
                kind: Kind::Bool,
            });
        }
        if self.kind == Kind::Result || rhs.kind == Kind::Result {
            let symbol = match op {
                BinOp::Eq => "==",
                BinOp::NotEq => "!=",
                _ => return Err(error("_return supports equality only")),
            };
            let a = self.into_type(Kind::Result)?;
            let b = rhs.into_type(Kind::Result)?;
            return Ok(Self {
                code: format!("({a} {symbol} {b})"),
                kind: Kind::Bool,
            });
        }
        if self.kind == Kind::Null || rhs.kind == Kind::Null {
            let same = self.kind == rhs.kind;
            let result = match op {
                BinOp::Eq => same,
                BinOp::NotEq => !same,
                _ => return Err(error("null supports only equality and logical operations")),
            };
            // Evaluate both operands even when the types determine equality.
            // A query can suspend the transition and arithmetic can fail.
            return Ok(Self {
                code: format!("{{ let _ = ({}, {}); {result} }}", self.code, rhs.code),
                kind: Kind::Bool,
            });
        }
        let kind = if self.kind == Kind::Float || rhs.kind == Kind::Float {
            Kind::Float
        } else {
            self.kind
        };
        let a = self.into_type(kind)?;
        let b = rhs.into_type(kind)?;
        let method = match op {
            BinOp::Add => "add",
            BinOp::Sub => "sub",
            BinOp::Mul => "mul",
            BinOp::Div => "div",
            BinOp::Mod => "rem",
            _ => {
                let symbol = match op {
                    BinOp::Eq => "==",
                    BinOp::NotEq => "!=",
                    BinOp::Lt => "<",
                    BinOp::Le => "<=",
                    BinOp::Gt => ">",
                    BinOp::Ge => ">=",
                    _ => return Err(error("invalid comparison")),
                };
                return Ok(Self {
                    code: format!("({a} {symbol} {b})"),
                    kind: Kind::Bool,
                });
            }
        };
        let code = match kind {
            Kind::Int if matches!(op, BinOp::Div | BinOp::Mod) => {
                format!(
                    "{{ let dividend={a}; let divisor={b}; if divisor==0 {{return Err(StoryError::DivisionByZero(_site));}} dividend.checked_{method}(divisor).ok_or(StoryError::ArithmeticOverflow(_site))? }}"
                )
            }
            Kind::Int => {
                format!("({a}).checked_{method}({b}).ok_or(StoryError::ArithmeticOverflow(_site))?")
            }
            Kind::Float => {
                let symbol = match op {
                    BinOp::Add => "+",
                    BinOp::Sub => "-",
                    BinOp::Mul => "*",
                    BinOp::Div => "/",
                    _ => "%",
                };
                format!("({a} {symbol} {b})")
            }
            Kind::Str if op == BinOp::Add => format!("({a} + &{b})"),
            _ => return Err(error("invalid arithmetic operands")),
        };
        Ok(Self { code, kind })
    }
}

impl Graph<'_> {
    pub(super) fn field(&self, name: &str) -> Result<Value, CodegenError> {
        if let Some(&(id, kind)) = self.locals.get(name) {
            return Ok(Value {
                code: format!("_arg{id}"),
                kind,
            });
        }
        self.global_field(self.screen_fields.get(name).map_or(name, String::as_str))
    }
    pub(super) fn global_field(&self, name: &str) -> Result<Value, CodegenError> {
        let id = self
            .variables
            .get(name)
            .ok_or_else(|| error(format!("unknown variable {name}")))?;
        Ok(Value {
            code: format!("self.v{id}"),
            kind: self.kinds[*id],
        })
    }

    pub(super) fn value(&self, expr: &Expr) -> Result<Value, CodegenError> {
        let (code, kind) = match expr {
            Expr::Var(name) => {
                let mut field = self.field(name)?;
                if matches!(field.kind, Kind::Str | Kind::Result) {
                    field.code.push_str(".clone()");
                }
                return Ok(field);
            }
            Expr::Str(text) => (format!("String::from({})", rust_string(text)), Kind::Str),
            Expr::Bool(b) => (b.to_string(), Kind::Bool),
            Expr::Int(i) => (format!("{i}i64"), Kind::Int),
            Expr::Float(f) => (rust_float(*f), Kind::Float),
            Expr::Unary { op, expr } => {
                let v = self.value(expr)?;
                match op {
                    UnaryOp::Not => (format!("!({})", v.boolean()), Kind::Bool),
                    UnaryOp::Neg if v.kind == Kind::Int => (
                        format!(
                            "({}).checked_neg().ok_or(StoryError::ArithmeticOverflow(_site))?",
                            v.code
                        ),
                        Kind::Int,
                    ),
                    UnaryOp::Neg if v.kind == Kind::Float => {
                        (format!("(-{})", v.code), Kind::Float)
                    }
                    UnaryOp::Neg => return Err(error("expected a number after unary minus")),
                }
            }
            Expr::Binary { left, op, right } => {
                return self.value(left)?.binary(*op, self.value(right)?);
            }
            Expr::Call { name, args } if matches!(name.as_str(), "has_save" | "is_unlocked") => {
                let [key] = args.as_slice() else {
                    return Err(error("expected one query argument"));
                };
                let key = self.value(key)?.into_type(Kind::Str)?;
                let action = if name == "has_save" {
                    "HasSave"
                } else {
                    "IsUnlocked"
                };
                // On resumption reuse only answers from this transition. Native
                // short circuiting determines which requests are actually issued.
                (
                    format!(
                        "(match answers.next() {{ Some(v)=>*v, None=>return Ok(Some(Action::{action}({key}))) }})"
                    ),
                    Kind::Bool,
                )
            }
            Expr::Null => ("()".into(), Kind::Null),
            Expr::Call { .. } => return Err(error("unsupported FSM expression")),
        };
        Ok(Value { code, kind })
    }

    pub(super) fn write(
        &self,
        name: &str,
        op: AssignOp,
        expr: &Expr,
    ) -> Result<String, CodegenError> {
        let field = self.field(name)?;
        let right = self.value(expr)?;
        let result = if op == AssignOp::Set {
            right
        } else {
            let op = match op {
                AssignOp::Add => BinOp::Add,
                AssignOp::Sub => BinOp::Sub,
                AssignOp::Mul => BinOp::Mul,
                AssignOp::Div => BinOp::Div,
                AssignOp::Mod => BinOp::Mod,
                AssignOp::Set => return Err(error("invalid compound assignment")),
            };
            self.value(&Expr::Var(name.to_string()))?
                .binary(op, right)?
        };
        Ok(format!(
            "{} = {}",
            field.code,
            standalone(&result.into_type(field.kind)?)
        ))
    }
}
