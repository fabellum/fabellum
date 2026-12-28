// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Experimental terminal backend. Edges exist only during compilation.
//! Each emitted function performs native Rust transitions for a bounded
//! group of positions. Position zero ends the playthrough.

use super::{CodegenError, error, expr::rust_string, render::option_literal, ty};
use crate::ast::{AssignOp, BinOp, Expr, Program, Statement};
use std::collections::HashMap;
mod emit;

const GROUP: usize = 128;

enum Edge<'a> {
    Wait(String, usize),
    Present(&'a [Statement], usize),
    Select(Vec<usize>),
    Jump(&'a str),
    Write(String, usize),
    Branch(String, usize, usize),
}

#[derive(Default)]
struct Graph<'a> {
    edges: Vec<Edge<'a>>,
    labels: HashMap<&'a str, usize>,
    variables: HashMap<&'a str, usize>,
}

impl<'a> Graph<'a> {
    fn push(&mut self, edge: Edge<'a>) -> usize {
        self.edges.push(edge);
        self.edges.len()
    }

    fn field(&self, name: &str) -> Result<String, CodegenError> {
        self.variables
            .get(name)
            .map(|id| format!("self.v{id}"))
            .ok_or_else(|| error(format!("unknown FSM variable {name}")))
    }

    // Lower backwards so both arms of a branch can share a continuation.
    fn block(&mut self, body: &'a [Statement], mut next: usize) -> Result<usize, CodegenError> {
        let mut end = body.len();
        while end > 0 {
            let stmt = &body[end - 1];
            // Consecutive presentation data needs one native continuation.
            // Never group choices, control flow, mutations or effect results.
            let count = body[..end]
                .iter()
                .rev()
                .take(4096)
                .take_while(|s| {
                    matches!(
                        s,
                        Statement::Narrator { .. }
                            | Statement::Say { .. }
                            | Statement::Scene { .. }
                            | Statement::Show { .. }
                            | Statement::Pause { .. }
                    )
                })
                .count();
            if count > 0 {
                next = self.push(Edge::Present(&body[end - count..end], next));
                end -= count;
                continue;
            }
            end -= 1;
            let edge = match stmt {
                Statement::Return => {
                    next = 0;
                    continue;
                }
                Statement::Pass => continue,
                Statement::Jump { label } => Edge::Jump(label),
                Statement::Menu {
                    label: None,
                    caption,
                    say: None,
                    choices,
                } => {
                    let targets = choices
                        .iter()
                        .map(|c| self.block(&c.body, next))
                        .collect::<Result<Vec<_>, _>>()?;
                    let select = self.push(Edge::Select(targets));
                    let prompts = choices
                        .iter()
                        .map(|c| rust_string(&c.prompt))
                        .collect::<Vec<_>>()
                        .join(",");
                    let caption = option_literal(caption.as_deref());
                    Edge::Wait(format!("Menu({caption}, &[{prompts}])"), select)
                }
                Statement::If {
                    branches,
                    else_body,
                } => {
                    let mut otherwise =
                        self.block(else_body.as_deref().unwrap_or_default(), next)?;
                    for branch in branches.iter().rev() {
                        let yes = self.block(&branch.body, next)?;
                        let condition = self.condition(&branch.condition)?;
                        otherwise = self.push(Edge::Branch(condition, yes, otherwise));
                    }
                    next = otherwise;
                    continue;
                }
                Statement::Let {
                    name,
                    value: Expr::Int(n),
                    ..
                }
                | Statement::Assign {
                    name,
                    value: Expr::Int(n),
                    op: AssignOp::Set,
                } => Edge::Write(format!("{} = {n}", self.field(name)?), next),
                Statement::Assign {
                    name,
                    value: Expr::Int(n),
                    op: op @ (AssignOp::Add | AssignOp::Sub),
                } => {
                    let field = self.field(name)?;
                    let method = if *op == AssignOp::Add {
                        "checked_add"
                    } else {
                        "checked_sub"
                    };
                    Edge::Write(
                        format!(
                            "{field} = {field}.{method}({n}).ok_or(StoryError::ArithmeticOverflow)?"
                        ),
                        next,
                    )
                }
                _ => return Err(error(format!("unsupported FSM statement: {stmt:?}"))),
            };
            next = self.push(edge);
        }
        Ok(next)
    }

    fn condition(&self, expr: &Expr) -> Result<String, CodegenError> {
        let Expr::Binary { left, op, right } = expr else {
            return Err(error("unsupported FSM condition"));
        };
        let (Expr::Var(name), Expr::Int(n)) = (&**left, &**right) else {
            return Err(error("unsupported FSM comparison"));
        };
        let operator = match op {
            BinOp::Eq => "==",
            BinOp::NotEq => "!=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            _ => return Err(error("unsupported FSM operator")),
        };
        Ok(format!("{} {operator} {n}", self.field(name)?))
    }

    fn target(&self, name: &str) -> Result<usize, CodegenError> {
        self.labels
            .get(name)
            .copied()
            .ok_or_else(|| error(format!("missing FSM label {name}")))
    }
}

fn action(stmt: &Statement) -> Result<String, CodegenError> {
    Ok(match stmt {
        Statement::Scene { image, at, with } => format!(
            "Scene({}, {}, {})",
            rust_string(image),
            option_literal(at.as_deref()),
            option_literal(with.as_deref())
        ),
        Statement::Pause { seconds: None } => "Pause(None)".to_owned(),
        Statement::Pause {
            seconds: Some(seconds),
        } => {
            let duration = std::time::Duration::try_from_secs_f64(*seconds)
                .map_err(|_| error("pause duration is out of range"))?;
            format!(
                "Pause(Some(std::time::Duration::new({},{})))",
                duration.as_secs(),
                duration.subsec_nanos()
            )
        }
        Statement::Show {
            character,
            expression,
            transform: None,
            with: None,
            zorder: None,
        } => format!(
            "Show({}, {})",
            rust_string(character),
            option_literal(expression.as_deref())
        ),
        Statement::Narrator { text } => format!("Say(None,{})", rust_string(text)),
        Statement::Say { speaker, text } => {
            format!("Say(Some({}),{})", rust_string(speaker), rust_string(text))
        }
        _ => return Err(error(format!("unsupported FSM statement: {stmt:?}"))),
    })
}

/// Emits a standalone native terminal game from an analyzed story.
///
/// # Errors
/// Rejects unsupported constructs instead of silently switching backends.
pub fn generate(program: &Program) -> Result<String, CodegenError> {
    let vars = ty::infer_variables(program)?;
    let mut graph = Graph::default();
    for (i, (name, kind)) in vars.iter().enumerate() {
        if *kind != ty::RustType::Int {
            return Err(error(format!("unsupported FSM variable type for {name}")));
        }
        graph.variables.insert(name, i);
    }
    for stmt in program {
        match stmt {
            Statement::Label { name, params, body } if params.is_empty() => {
                let start = graph
                    .block(body, 0)
                    .map_err(|e| error(format!("label {name}: {e}")))?;
                graph.labels.insert(name, start);
            }
            Statement::Let { .. } => (),
            _ => return Err(error("unsupported FSM top-level declaration")),
        }
    }
    let mut entry = graph.target("start")?;
    for stmt in program.iter().rev() {
        if matches!(stmt, Statement::Let { .. }) {
            entry = graph.block(std::slice::from_ref(stmt), entry)?;
        }
    }
    graph.emit(entry)
}
