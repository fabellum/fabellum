// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Conditional transfers and positional label arguments.

use super::{CodegenError, Edge, Graph, Scope, Statement, error, option_literal, rust_string};
use crate::ast::{BinOp, Expr, Param, UnaryOp};
use std::fmt::Write as _;

impl<'a> Graph<'a> {
    pub(super) fn menu(
        &mut self,
        stmt: &'a Statement,
        next: usize,
        scope: Scope<'a>,
    ) -> Result<usize, CodegenError> {
        let Statement::Menu {
            label,
            caption,
            say,
            choices,
        } = stmt
        else {
            return Err(error("expected a menu"));
        };
        let head = self.push(Edge::Goto(0));
        let inside = Scope {
            menu: label.as_deref().map(|name| (name, head)).or(scope.menu),
            ..scope
        };
        let targets = choices
            .iter()
            .map(|c| self.block(&c.body, next, inside))
            .collect::<Result<Vec<_>, _>>()?;
        let prompts = choices
            .iter()
            .map(|c| rust_string(&c.prompt))
            .collect::<Vec<_>>();
        let caption = option_literal(caption.as_deref());
        // A menu with any condition evaluates them once at display time and
        // stores the available indices (spec §4.5); an unconditional menu
        // keeps the static prompt list.
        let menu = if choices.iter().any(|c| c.condition.is_some()) {
            let mut conditions = Vec::new();
            for choice in choices {
                match &choice.condition {
                    Some(expr) => conditions.push(Some(self.value(expr)?.boolean())),
                    None => conditions.push(None),
                }
            }
            let select = self.push(Edge::CondSelect(targets));
            self.push(Edge::CondMenu {
                conditions,
                prompts,
                caption,
                skip: next,
                select,
            })
        } else {
            let select = self.push(Edge::Select(targets));
            self.push(Edge::Wait(
                format!("Menu({caption}, vec![{}])", prompts.join(",")),
                select,
            ))
        };
        self.edges[head - 1] = if let Some((name, text)) = say {
            Edge::Wait(
                format!("Say(Some({}),{})", rust_string(name), rust_string(text)),
                menu,
            )
        } else {
            Edge::Goto(menu)
        };
        Ok(head)
    }

    pub(super) fn branch(
        &mut self,
        expr: &Expr,
        yes: usize,
        no: usize,
    ) -> Result<usize, CodegenError> {
        match expr {
            Expr::Unary {
                op: UnaryOp::Not,
                expr,
            } => self.branch(expr, no, yes),
            Expr::Binary {
                left,
                op: BinOp::And,
                right,
            } => {
                let rhs = self.branch(right, yes, no)?;
                self.branch(left, rhs, no)
            }
            Expr::Binary {
                left,
                op: BinOp::Or,
                right,
            } => {
                let rhs = self.branch(right, yes, no)?;
                self.branch(left, yes, rhs)
            }
            _ => {
                let check = self.value(expr)?.boolean();
                Ok(self.push(Edge::Branch(check, yes, no)))
            }
        }
    }

    // Evaluate the complete argument tuple before changing any parameter.
    // In particular call swap(b,a) must read both original values.
    pub(super) fn arguments(
        &self,
        params: &[Param],
        args: &[Expr],
    ) -> Result<String, CodegenError> {
        if args.len() > params.len() {
            return Err(error("too many arguments"));
        }
        if params.is_empty() {
            return Ok(String::new());
        }
        let mut fields = String::new();
        let mut values = String::new();
        for (i, p) in params.iter().enumerate() {
            let field = self.field(&p.name)?;
            let value = if let Some(arg) = args.get(i).or(p.default.as_ref()) {
                self.value(arg)?.into_type(field.kind)?
            } else {
                field.kind.zero().into()
            };
            write!(fields, "{},", field.code).unwrap();
            write!(values, "{value},").unwrap();
        }
        Ok(format!("({fields})=({values});"))
    }

    pub(super) fn transfer(
        &self,
        label: &str,
        args: &[Expr],
        resume: Option<usize>,
    ) -> Result<String, CodegenError> {
        let target = self.target(label)?;
        let params = self.params[label];
        let mut code = String::new();
        if let Some(next) = resume {
            let id = self.frames[label];
            code.push_str(
                "if self.stack.len() >= 1024 {return Err(StoryError::CallDepth(_site));}",
            );
            write!(code, "let frame=Frame::F{id}({next},").unwrap();
            for p in params {
                write!(code, "{}.clone(),", self.field(&p.name)?.code).unwrap();
            }
            code.push_str(");");
        }
        code.push_str(&self.arguments(params, args)?);
        if resume.is_some() {
            code.push_str("self.stack.push(frame);");
        }
        write!(code, "self.pc={target}; Ok(None)").unwrap();
        Ok(code)
    }

    // A frame stores only the shadowed parameter bindings, so mutations to
    // unrelated story variables survive a return.
    pub(super) fn frames_source(&self) -> Result<(String, String), CodegenError> {
        let mut types = format!("{} enum Frame {{", super::durable::DERIVE);
        let mut restore = String::from(
            "let Some(frame)=self.stack.pop() else {return Ok(Action::Finished)}; match frame {",
        );
        for (label, id) in &self.frames {
            write!(types, "F{id}(usize,").unwrap();
            write!(restore, "Frame::F{id}(pc,").unwrap();
            let mut bindings = String::new();
            for (i, p) in self.params[label].iter().enumerate() {
                let field = self.field(&p.name)?;
                write!(types, "{},", field.kind.name()).unwrap();
                write!(restore, "p{i},").unwrap();
                write!(bindings, "{}=p{i};", field.code).unwrap();
            }
            types.push_str("),");
            write!(restore, ")=>{{self.pc=pc;{bindings}}},").unwrap();
        }
        types.push_str("}\n");
        restore.push_str("} continue;");
        Ok((types, restore))
    }
}
