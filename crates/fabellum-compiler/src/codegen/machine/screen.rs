// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Screen lowering (spec §4.16): `call screen` behaves like a menu whose
//! choices carry `Return`, `Jump` and `Call` actions. Button conditions
//! become a conditional menu, so hidden buttons never display and the
//! availability is durable state.

use super::value::standalone;
use super::{CodegenError, Edge, Graph, Scope, error, option_literal, rust_string, ty};
use crate::ast::{BinOp, Expr, ScreenAction, ScreenBranch, ScreenElement, UnaryOp};
use std::fmt::Write as _;

impl<'a> Graph<'a> {
    pub(super) fn call_screen(
        &mut self,
        name: &str,
        args: &[Expr],
        next: usize,
        _scope: Scope<'a>,
    ) -> Result<usize, CodegenError> {
        let def = self
            .screens
            .get(name)
            .cloned()
            .ok_or_else(|| error(format!("missing screen definition `{name}`")))?;
        // Parameters bind before the menu displays; a button action reads
        // them through the bound fields (spec §4.16).
        let params = ty::scoped_params(name, &def.params);
        let bind = self.arguments(&params, args)?;
        let (caption, buttons) = screen_elements(&def.body);
        // A screen with no buttons is skipped silently, like an empty menu.
        if buttons.is_empty() {
            return Ok(next);
        }
        self.screen_fields = def
            .params
            .iter()
            .zip(params)
            .map(|(p, slot)| (p.name.clone(), slot.name))
            .collect();
        let mut conditions = Vec::new();
        let mut prompts = Vec::new();
        let mut targets = Vec::new();
        for button in &buttons {
            prompts.push(rust_string(&button.label));
            match &button.guard {
                Some(expr) => conditions.push(Some(self.value(expr)?.boolean())),
                None => conditions.push(None),
            }
            targets.push(self.screen_target(&button.action, next)?);
        }
        self.screen_fields.clear();
        let caption = option_literal(caption.as_deref());
        // Mirrors `menu()` (spec §4.5): any condition evaluates once at
        // display time and the available indices become durable menu state.
        let menu = if conditions.iter().any(Option::is_some) {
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
        let head = if bind.is_empty() {
            self.push(Edge::Goto(menu))
        } else {
            let code = bind.strip_suffix(';').unwrap_or(&bind);
            self.push(Edge::Write(code.to_owned(), menu))
        };
        Ok(head)
    }

    fn screen_target(&mut self, action: &ScreenAction, next: usize) -> Result<usize, CodegenError> {
        match action {
            ScreenAction::Return(value) => self.screen_return(value.as_ref(), next),
            ScreenAction::Jump(expr) => self.screen_transfer(expr, false, next),
            ScreenAction::Call(expr) => self.screen_transfer(expr, true, next),
        }
    }

    /// `Return(value)` stores the value in `_return` and continues the story
    /// at the call site (spec §4.16). A bare return stores null.
    fn screen_return(&mut self, value: Option<&Expr>, next: usize) -> Result<usize, CodegenError> {
        let field = self.global_field("_return")?;
        let write = match value {
            Some(expr) => {
                let converted = self.value(expr)?.into_type(field.kind)?;
                format!("{} = {}", field.code, standalone(&converted))
            }
            None => format!("{} = {}", field.code, field.kind.zero()),
        };
        Ok(self.push(Edge::Write(write, next)))
    }

    /// `Jump(label)` transfers control without a frame: the story does not
    /// continue after it. `Call(label)` pushes a frame and resumes at the
    /// call site when the callee returns (spec §4.16). A literal target is a
    /// static edge; a computed label matches against the sorted label table,
    /// and an unknown label is a runtime error.
    fn screen_transfer(
        &mut self,
        expr: &Expr,
        call: bool,
        next: usize,
    ) -> Result<usize, CodegenError> {
        let target = self.value(expr)?;
        if let Expr::Str(label) = expr {
            let (&target, _) = self
                .params
                .get_key_value(label.as_str())
                .ok_or_else(|| error(format!("missing FSM label {label}")))?;
            return Ok(if call {
                let id = self.frames.len();
                self.frames.entry(target).or_insert(id);
                self.push(Edge::Call(target, &[], next))
            } else {
                self.push(Edge::Jump(target))
            });
        }
        if target.kind != ty::RustType::Str {
            return Err(error("screen label must be a string"));
        }
        // The label table is only complete once every label body is
        // lowered, so the match is built in `resolve_transfers` instead.
        let index = self.edges.len();
        let id = self.push(Edge::Transfer(String::new()));
        self.deferred.push((index, target.code, call, next));
        Ok(id)
    }

    /// Builds the deferred dynamic transfers' match tables from the now
    /// complete label set (spec §4.16). A `Call` arm registers a frame and
    /// pushes one; a `Jump` arm only moves the program counter. The
    /// generated arms sort by label, and an unknown label is a runtime error.
    pub(super) fn resolve_transfers(&mut self) -> Result<(), CodegenError> {
        for (index, target, call, next) in std::mem::take(&mut self.deferred) {
            let mut table: Vec<(&str, usize)> =
                self.labels.iter().map(|(name, &pc)| (*name, pc)).collect();
            table.sort_unstable();
            let mut arms = String::new();
            for (name, pc) in table {
                if call {
                    // Reuse an existing registration: a literal `Call`
                    // may have registered this label while lowering.
                    let fresh = self.frames.len();
                    self.frames.entry(name).or_insert(fresh);
                    let id = self.frames[name];
                    self.dynamic_frames.entry(id).or_default().push(next);
                    let code = self.transfer(name, &[], Some(next))?;
                    writeln!(arms, "{} => {{{code}}},", rust_string(name)).unwrap();
                } else {
                    writeln!(arms, "{} => {{self.pc={pc}; Ok(None)}},", rust_string(name)).unwrap();
                }
            }
            // The label is a `String`; match arms are `&str` literals.
            let mut code = String::from("match ");
            code.push_str(&target);
            code.push_str(".as_str() {");
            code.push_str(&arms);
            code.push_str("_ => Err(StoryError::InvalidPosition)}");
            self.edges[index] = Edge::Transfer(code);
        }
        Ok(())
    }
}

/// A screen button with its display label, the conjunction of its enclosing
/// `if`/`elif` guards (`None` when unconditional), and its action.
struct Button {
    label: String,
    guard: Option<Expr>,
    action: ScreenAction,
}

/// The caption (first `text` element) and the buttons in display order.
fn screen_elements(elements: &[ScreenElement]) -> (Option<String>, Vec<Button>) {
    let mut caption = None;
    let mut buttons = Vec::new();
    collect_buttons(elements, &[], &mut caption, &mut buttons);
    (caption, buttons)
}

// An `elif` branch only runs when every earlier condition at this level
// failed, so its guard negates them; an `else` body negates the whole set.
// Nested guards accumulate into one conjunction.
fn collect_buttons(
    elements: &[ScreenElement],
    guards: &[Expr],
    caption: &mut Option<String>,
    buttons: &mut Vec<Button>,
) {
    for element in elements {
        match element {
            ScreenElement::Text { content, .. } => {
                if caption.is_none() {
                    *caption = Some(content.clone());
                }
            }
            ScreenElement::TextButton { label, action, .. } => buttons.push(Button {
                label: label.clone(),
                guard: combine(guards),
                action: action.clone(),
            }),
            ScreenElement::VStack { children }
            | ScreenElement::HBox { children }
            | ScreenElement::Frame { children } => {
                collect_buttons(children, guards, caption, buttons);
            }
            ScreenElement::If {
                branches,
                else_body,
            } => {
                let mut failed: Vec<&Expr> = Vec::new();
                for branch in branches {
                    let (condition, body) = match branch {
                        ScreenBranch::If { condition, body }
                        | ScreenBranch::Elif { condition, body } => (condition, body),
                    };
                    let mut nested = guards.to_vec();
                    nested.extend(failed.iter().copied().map(negate));
                    nested.push(condition.clone());
                    collect_buttons(body, &nested, caption, buttons);
                    failed.push(condition);
                }
                if let Some(body) = else_body {
                    let mut nested = guards.to_vec();
                    nested.extend(failed.iter().copied().map(negate));
                    collect_buttons(body, &nested, caption, buttons);
                }
            }
            ScreenElement::Add { .. } => {}
        }
    }
}

/// The `And` of all guards, or `None` when there are none.
fn combine(guards: &[Expr]) -> Option<Expr> {
    let mut guards = guards.iter();
    let mut condition = guards.next()?.clone();
    for guard in guards {
        condition = Expr::Binary {
            op: BinOp::And,
            left: Box::new(condition),
            right: Box::new(guard.clone()),
        };
    }
    Some(condition)
}

fn negate(condition: &Expr) -> Expr {
    Expr::Unary {
        op: UnaryOp::Not,
        expr: Box::new(condition.clone()),
    }
}
