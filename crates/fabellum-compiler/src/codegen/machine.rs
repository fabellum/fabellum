// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Native backend. Edges exist only during compilation.
//! Each emitted function performs native Rust transitions for a bounded
//! group of positions. Position zero ends the playthrough.

use super::{CodegenError, Flavor, error, expr::option_literal, expr::rust_string, labels, ty};
use crate::ast::{AssignOp, Expr, Param, Program, Statement};
use std::collections::HashMap;
mod durable;
mod emit;
mod flow;
mod source;
mod value;
pub use source::{compile, compile_for};

#[derive(Clone, Copy, Default)]
struct Scope<'a> {
    cycle: Option<(usize, usize)>,
    menu: Option<(&'a str, usize)>,
    nested: Option<(&'a str, usize)>,
}

const GROUP: usize = 128;

enum Edge<'a> {
    Wait(String, usize),
    Present(&'a [Statement], usize),
    Select(Vec<usize>),
    /// A menu with optional per-choice conditions (spec §4.5). Each
    /// condition is pre-lowered boolean code; `None` means unconditional.
    /// The availability is computed once at display time and stored in
    /// `menu_avail`; `skip` continues the story when no choice remains.
    CondMenu {
        conditions: Vec<Option<String>>,
        prompts: Vec<String>,
        caption: String,
        skip: usize,
        select: usize,
    },
    /// The choice edge of a conditional menu: maps the displayed index
    /// through `menu_avail` to the choice body.
    CondSelect(Vec<usize>),
    Jump(&'a str),
    Call(&'a str, &'a [Expr], usize),
    Goto(usize),
    Unlock(String, usize),
    Write(String, usize),
    Branch(String, usize, usize),
}

#[derive(Default)]
struct Graph<'a> {
    transforms: std::collections::HashSet<&'a str>,
    edges: Vec<Edge<'a>>,
    source: source::Lines,
    line: usize,
    positions: Vec<usize>,
    labels: HashMap<&'a str, usize>,
    variables: HashMap<&'a str, usize>,
    kinds: Vec<ty::RustType>,
    params: HashMap<&'a str, &'a [Param]>,
    frames: std::collections::BTreeMap<&'a str, usize>,
}

impl<'a> Graph<'a> {
    fn push(&mut self, edge: Edge<'a>) -> usize {
        self.positions.push(self.line);
        self.edges.push(edge);
        self.edges.len()
    }

    // Lower backwards so both arms of a branch can share a continuation.
    fn block(
        &mut self,
        body: &'a [Statement],
        mut next: usize,
        scope: Scope<'a>,
    ) -> Result<usize, CodegenError> {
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
                            | Statement::Hide { .. }
                            | Statement::Music { .. }
                            | Statement::Ambient { .. }
                            | Statement::Sound { .. }
                            | Statement::StopSound { .. }
                            | Statement::Voice { .. }
                            | Statement::Window { .. }
                            | Statement::Language { .. }
                            | Statement::PreloadScene { .. }
                            | Statement::PreloadCharacter { .. }
                    )
                })
                .count();
            if count > 0 {
                next = self.push(Edge::Present(&body[end - count..end], next));
                end -= count;
                continue;
            }
            end -= 1;
            let previous = self.line;
            self.line = self.source.line(stmt);
            let result = self
                .lower(stmt, next, scope)
                .map_err(|e| source::at(e, self.line));
            self.line = previous;
            next = result?;
        }
        Ok(next)
    }

    fn lower_while(
        &mut self,
        condition: &'a Expr,
        body: &'a [Statement],
        next: usize,
        scope: Scope<'a>,
    ) -> Result<usize, CodegenError> {
        let head = self.push(Edge::Goto(0));
        let inside = Scope {
            cycle: Some((head, next)),
            ..scope
        };
        let body = self.block(body, head, inside)?;
        let check = self.branch(condition, body, next)?;
        self.edges[head - 1] = Edge::Goto(check);
        Ok(head)
    }

    fn lower(
        &mut self,
        stmt: &'a Statement,
        next: usize,
        scope: Scope<'a>,
    ) -> Result<usize, CodegenError> {
        let edge = match stmt {
            Statement::Style { name, props } => Edge::Wait(
                format!("Style(Box::new({}))", super::style_literal(name, props)),
                next,
            ),
            Statement::Save { slot } => Edge::Wait(format!("Save({})", rust_string(slot)), next),
            Statement::Load { slot } => Edge::Wait(format!("Load({})", rust_string(slot)), next),
            Statement::Overlay => Edge::Wait("Overlay".to_owned(), next),
            Statement::Gallery => Edge::Wait("Gallery".to_owned(), next),
            Statement::MainMenu { on } => Edge::Wait(format!("MainMenu({on})"), next),
            Statement::Expr {
                expr: Expr::Call { name, args },
            } if name == "unlock" => {
                let [key] = args.as_slice() else {
                    return Err(error("expected one achievement name"));
                };
                Edge::Unlock(self.value(key)?.into_type(super::ty::RustType::Str)?, next)
            }
            Statement::Expr { expr } => {
                Edge::Write(format!("let _={}", self.value(expr)?.code), next)
            }
            Statement::Return => {
                return Ok(0);
            }
            Statement::Pass => return Ok(next),
            Statement::Jump { label } => {
                if let Some((_, target)) = [scope.menu, scope.nested]
                    .into_iter()
                    .flatten()
                    .find(|(name, _)| *name == label)
                {
                    return Ok(target);
                }
                Edge::Jump(label)
            }
            Statement::Call { label, args } => {
                let id = self.frames.len();
                self.frames.entry(label).or_insert(id);
                Edge::Call(label, args, next)
            }
            Statement::Label { name, params, body } => {
                let head = self.push(Edge::Goto(0));
                let inside = Scope {
                    nested: Some((name, head)),
                    ..Scope::default()
                };
                let target = self.block(body, next, inside)?;
                self.edges[head - 1] = Edge::Write(self.arguments(params, &[])?, target);
                return Ok(head);
            }
            Statement::While { condition, body } => {
                return self.lower_while(condition, body, next, scope);
            }
            Statement::Break | Statement::Continue => {
                let (head, exit) = scope
                    .cycle
                    .ok_or_else(|| error("loop control outside while"))?;
                return Ok(if matches!(stmt, Statement::Break) {
                    exit
                } else {
                    head
                });
            }
            Statement::Menu { .. } => return self.menu(stmt, next, scope),
            Statement::If {
                branches,
                else_body,
            } => {
                let mut otherwise =
                    self.block(else_body.as_deref().unwrap_or_default(), next, scope)?;
                for branch in branches.iter().rev() {
                    let yes = self.block(&branch.body, next, scope)?;
                    otherwise = self.branch(&branch.condition, yes, otherwise)?;
                }
                return Ok(otherwise);
            }
            Statement::Let { name, value, .. } => {
                Edge::Write(self.write(name, AssignOp::Set, value)?, next)
            }
            Statement::Assign { name, op, value } => {
                Edge::Write(self.write(name, *op, value)?, next)
            }
            Statement::Image { .. } => {
                return Err(error("image definitions must be at the top level"));
            }
            Statement::Transform { .. } => {
                return Err(error("transform definitions must be at the top level"));
            }
            Statement::Table { .. } => {
                return Err(error("translation tables must be at the top level"));
            }
            _ => return Err(error("unsupported statement")),
        };
        Ok(self.push(edge))
    }

    fn target(&self, name: &str) -> Result<usize, CodegenError> {
        self.labels
            .get(name)
            .copied()
            .ok_or_else(|| error(format!("missing FSM label {name}")))
    }
}

/// Emits a standalone native terminal game from an analyzed story.
///
/// # Errors
/// Rejects unsupported constructs and invalid transitions.
pub fn generate(program: &Program) -> Result<String, CodegenError> {
    generate_with(program, Flavor::Terminal)
}

/// Generate a complete program for the chosen renderer.
///
/// # Errors
/// Returns an error for unsupported or inconsistent story data.
pub fn generate_with(program: &Program, flavor: Flavor) -> Result<String, CodegenError> {
    generate_at(program, source::Lines::default(), flavor)
}

fn generate_at(
    program: &Program,
    source: source::Lines,
    flavor: Flavor,
) -> Result<String, CodegenError> {
    let vars = ty::infer_variables(program)?;
    let mut graph = Graph {
        source,
        ..Graph::default()
    };
    for (i, (name, kind)) in vars.iter().enumerate() {
        graph.kinds.push(*kind);
        graph.variables.insert(name, i);
    }
    let mut setup = super::image_table(program).unwrap_or_default();
    for stmt in program {
        if let Some(line) = super::registration(stmt) {
            setup.push_str(&line);
            setup.push('\n');
        }
        if let Statement::Transform { name, .. } = stmt {
            graph.transforms.insert(name);
        }
    }
    for label in labels::collect(program) {
        graph.params.insert(label.name, label.params);
        let start = graph
            .block(label.body, 0, Scope::default())
            .map_err(|e| error(format!("label {}: {e}", label.name)))?;
        graph.labels.insert(label.name, start);
    }
    let mut entry = graph.target("start")?;
    let init = graph.arguments(graph.params["start"], &[])?;
    if !init.is_empty() {
        entry = graph.push(Edge::Write(init, entry));
    }
    for stmt in program.iter().rev() {
        match stmt {
            Statement::Let { .. } => {
                entry = graph.block(std::slice::from_ref(stmt), entry, Scope::default())?;
            }
            Statement::Label { .. }
            | Statement::Transform { .. }
            | Statement::Image { .. }
            | Statement::Table { .. } => (),
            _ => {
                return Err(source::at(
                    error("unsupported FSM top-level declaration"),
                    graph.source.line(stmt),
                ));
            }
        }
    }
    graph.emit(entry, flavor, &setup)
}
