// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Assemble the native graph and its startup registrations.
use super::super::{image_table, registration};
use super::Edge;
use super::{CodegenError, Flavor, Graph, Program, Scope, Statement, error, labels, source, ty};

pub(super) fn generate_at(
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
    let mut setup = image_table(program).unwrap_or_default();
    for stmt in program {
        if let Some(line) = registration(stmt) {
            setup.push_str(&line);
            setup.push('\n');
        }
        if let Statement::Transform { name, .. } = stmt {
            graph.transforms.insert(name);
        }
        if let Statement::Screen { name, params, body } = stmt {
            let def = crate::ast::ScreenDef {
                name: name.clone(),
                params: params.clone(),
                body: body.clone(),
            };
            graph.screens.insert(name.clone(), def);
        }
    }

    let labels = labels::collect(program);
    // Intern literal screen targets in the existing label set, including
    // labels declared after their first caller.
    for label in &labels {
        graph.params.insert(label.name, label.params);
    }
    for label in labels {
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
            | Statement::Table { .. }
            | Statement::Screen { .. } => (),
            _ => {
                return Err(source::at(
                    error("unsupported FSM top-level declaration"),
                    graph.source.line(stmt),
                ));
            }
        }
    }
    graph.resolve_transfers()?;
    graph.emit(entry, flavor, &setup)
}
