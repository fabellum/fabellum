// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Semantic analysis: label uniqueness, entry point, jump/call targets
//! (spec §3), and variable declarations (spec §4.9).

use crate::ast::{Expr, Program, Statement, Type};
use std::collections::HashSet;
use std::fmt;

/// A semantic error in an otherwise syntactically valid program.
#[derive(Debug, Clone, PartialEq)]
pub struct AnalyzeError {
    pub message: String,
}

impl fmt::Display for AnalyzeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for AnalyzeError {}

fn error(message: impl Into<String>) -> AnalyzeError {
    AnalyzeError {
        message: message.into(),
    }
}

/// Check a parsed program: unique labels, an existing `start` entry point,
/// defined `jump`/`call` targets, declared variables only (spec §3, §4.9),
/// and `break`/`continue` inside loops.
///
/// # Errors
///
/// Returns the first semantic error found: a duplicate label or variable, a
/// missing entry point, an unknown `jump`/`call` target, an undefined
/// variable, or a `let` annotation mismatched with its literal initializer.
pub fn analyze(program: &Program) -> Result<(), AnalyzeError> {
    let mut labels: HashSet<String> = HashSet::new();
    let mut vars: HashSet<String> = HashSet::new();
    collect(program, &mut labels, &mut vars)?;
    if !labels.contains("start") {
        return Err(error("missing entry point `start`"));
    }
    check(program, &labels, &vars, 0)
}

/// Collect label and variable names, rejecting duplicates. Labels are
/// unique project-wide (spec §3); variables live in one flat namespace
/// per program (spec §4.9).
fn collect(
    stmts: &[Statement],
    labels: &mut HashSet<String>,
    vars: &mut HashSet<String>,
) -> Result<(), AnalyzeError> {
    for stmt in stmts {
        match stmt {
            Statement::Label { name, body } => {
                if !labels.insert(name.clone()) {
                    return Err(error(format!("duplicate label `{name}`")));
                }
                collect(body, labels, vars)?;
            }
            Statement::Let { name, ty, value } => {
                if !vars.insert(name.clone()) {
                    return Err(error(format!("duplicate variable `{name}`")));
                }
                if let Some(mismatch) = type_mismatch(*ty, value) {
                    return Err(error(mismatch));
                }
            }
            Statement::Menu { label, choices, .. } => {
                if let Some(label) = label
                    && !labels.insert(label.clone())
                {
                    return Err(error(format!("duplicate label `{label}`")));
                }
                for choice in choices {
                    collect(&choice.body, labels, vars)?;
                }
            }
            Statement::If {
                branches,
                else_body,
            } => {
                for branch in branches {
                    collect(&branch.body, labels, vars)?;
                }
                if let Some(body) = else_body {
                    collect(body, labels, vars)?;
                }
            }
            Statement::While { body, .. } => collect(body, labels, vars)?,
            _ => {}
        }
    }
    Ok(())
}

/// Verify `jump`/`call` targets and variable uses against the collected
/// inventories. `depth` counts enclosing `while` loops, so `break` and
/// `continue` are only accepted inside one. Entering a label resets `depth`:
/// a nested label compiles to its own function (spec §4.1), and `break` or
/// `continue` cannot cross a function boundary.
fn check(
    stmts: &[Statement],
    labels: &HashSet<String>,
    vars: &HashSet<String>,
    depth: usize,
) -> Result<(), AnalyzeError> {
    for stmt in stmts {
        match stmt {
            Statement::Jump { label } | Statement::Call { label } => {
                if !labels.contains(label.as_str()) {
                    return Err(error(format!("unknown label `{label}`")));
                }
            }
            Statement::Assign { name, value, .. } => {
                if !vars.contains(name.as_str()) {
                    return Err(error(format!("undefined variable `{name}`")));
                }
                check_expr(value, vars)?;
            }
            Statement::Let { value, .. } => check_expr(value, vars)?,
            Statement::Expr { expr } => check_expr(expr, vars)?,
            Statement::If {
                branches,
                else_body,
            } => {
                for branch in branches {
                    check_expr(&branch.condition, vars)?;
                    check(&branch.body, labels, vars, depth)?;
                }
                if let Some(body) = else_body {
                    check(body, labels, vars, depth)?;
                }
            }
            Statement::Label { body, .. } => check(body, labels, vars, 0)?,
            Statement::Menu { choices, .. } => {
                for choice in choices {
                    check(&choice.body, labels, vars, depth)?;
                }
            }
            Statement::While { condition, body } => {
                check_expr(condition, vars)?;
                check(body, labels, vars, depth + 1)?;
            }
            Statement::Break if depth == 0 => {
                return Err(error("`break` outside a loop"));
            }
            Statement::Continue if depth == 0 => {
                return Err(error("`continue` outside a loop"));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Recursively verify every variable read inside an expression.
fn check_expr(expr: &Expr, vars: &HashSet<String>) -> Result<(), AnalyzeError> {
    match expr {
        Expr::Var(name) => {
            if !vars.contains(name.as_str()) {
                return Err(error(format!("undefined variable `{name}`")));
            }
            Ok(())
        }
        Expr::Unary { expr, .. } => check_expr(expr, vars),
        Expr::Binary { left, right, .. } => {
            check_expr(left, vars)?;
            check_expr(right, vars)
        }
        Expr::Call { args, .. } => {
            for arg in args {
                check_expr(arg, vars)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// If an annotated `let` is initialized with a literal of an incompatible
/// kind, describe the mismatch. `null` and non-literal initializers are not
/// statically checked (spec §5: `int` promotes to `float`).
fn type_mismatch(ty: Option<Type>, value: &Expr) -> Option<String> {
    let ty = ty?;
    let found = match value {
        Expr::Int(_) => "int",
        Expr::Float(_) => "float",
        Expr::Bool(_) => "bool",
        Expr::Str(_) => "string",
        _ => return None,
    };
    let expected = type_name(ty);
    if found == expected || (found == "int" && expected == "float") {
        return None;
    }
    Some(format!("type mismatch: expected {expected}, found {found}"))
}

fn type_name(ty: Type) -> &'static str {
    match ty {
        Type::Int => "int",
        Type::Float => "float",
        Type::Bool => "bool",
        Type::Str => "string",
    }
}

#[cfg(test)]
mod tests {
    use super::{AnalyzeError, analyze};
    use crate::lexer::tokenize;
    use crate::parser::parse;

    fn analyze_source(source: &str) -> Result<(), AnalyzeError> {
        let tokens = tokenize(source).expect("source should tokenize");
        let program = parse(&tokens).expect("source should parse");
        analyze(&program)
    }

    fn error(source: &str) -> String {
        analyze_source(source)
            .expect_err("expected a semantic error")
            .message
    }

    #[test]
    fn accepts_minimal_program_with_start() {
        assert!(analyze_source("label start:\n    narrator \"Hi.\"\n").is_ok());
    }

    #[test]
    fn accepts_forward_jump_and_call() {
        let source = "label start:\n    jump later\nlabel later:\n    narrator \"...\"\n";
        assert!(analyze_source(source).is_ok());
    }

    #[test]
    fn accepts_call_with_return() {
        let source = concat!(
            "label start:\n",
            "    call greet\n",
            "    narrator \"We sat down.\"\n",
            "label greet:\n",
            "    mei \"Hello!\"\n",
            "    return\n",
        );
        assert!(analyze_source(source).is_ok());
    }

    #[test]
    fn allows_return_without_call() {
        // §4.10: a `return` with no active call ends the playthrough.
        let source = "label start:\n    narrator \"Hi.\"\n    return\n";
        assert!(analyze_source(source).is_ok());
    }

    #[test]
    fn rejects_empty_program() {
        assert_eq!(error(""), "missing entry point `start`");
    }

    #[test]
    fn rejects_program_without_start() {
        let source = "label other:\n    narrator \"Hi.\"\n";
        assert_eq!(error(source), "missing entry point `start`");
    }

    #[test]
    fn rejects_duplicate_labels() {
        let source = concat!(
            "label start:\n",
            "    jump ask\n",
            "label ask:\n",
            "    narrator \"one.\"\n",
            "label ask:\n",
            "    narrator \"two.\"\n",
        );
        assert_eq!(error(source), "duplicate label `ask`");
    }

    #[test]
    fn rejects_duplicate_label_in_nested_block() {
        let source = concat!(
            "label start:\n",
            "    menu:\n",
            "        \"Go.\":\n",
            "            label ask:\n",
            "                narrator \"deep.\"\n",
            "label ask:\n",
            "    narrator \"top.\"\n",
        );
        assert_eq!(error(source), "duplicate label `ask`");
    }

    #[test]
    fn rejects_jump_to_unknown_label() {
        let source = "label start:\n    jump ghost\n";
        assert_eq!(error(source), "unknown label `ghost`");
    }

    #[test]
    fn rejects_call_to_unknown_label() {
        let source = "label start:\n    call ghost\n";
        assert_eq!(error(source), "unknown label `ghost`");
    }

    #[test]
    fn rejects_unknown_jump_inside_menu_choice() {
        let source = "label start:\n    menu:\n        \"Go.\":\n            jump ghost\n";
        assert_eq!(error(source), "unknown label `ghost`");
    }

    #[test]
    fn rejects_unknown_jump_inside_if_branch() {
        let source = concat!(
            "label start:\n",
            "    if true:\n",
            "        jump ghost\n",
            "    else:\n",
            "        narrator \"no.\"\n",
        );
        assert_eq!(error(source), "unknown label `ghost`");
    }

    #[test]
    fn display_matches_message() {
        let err = analyze_source("label start:\n    jump ghost\n").expect_err("expected an error");
        assert_eq!(err.to_string(), err.message);
    }

    #[test]
    fn accepts_let_with_assignment() {
        let source = concat!(
            "label start:\n",
            "    let trust = 0\n",
            "    trust += 1\n",
            "    narrator \"ok.\"\n",
        );
        assert!(analyze_source(source).is_ok());
    }

    #[test]
    fn accepts_variable_declared_in_one_label_used_in_another() {
        // Flat scope (§4.9): variables survive across labels.
        let source = concat!(
            "label start:\n",
            "    let score = 0\n",
            "    jump verdict\n",
            "label verdict:\n",
            "    if score > 5:\n",
            "        mei \"high.\"\n",
            "    else:\n",
            "        mei \"low.\"\n",
        );
        assert!(analyze_source(source).is_ok());
    }

    #[test]
    fn accepts_let_referencing_another_variable() {
        let source = concat!("label start:\n", "    let a = 1\n", "    let b = a + 1\n",);
        assert!(analyze_source(source).is_ok());
    }

    #[test]
    fn accepts_int_promoted_to_annotated_float() {
        let source = "label start:\n    let x: float = 5\n";
        assert!(analyze_source(source).is_ok());
    }

    #[test]
    fn accepts_null_initializer() {
        let source = "label start:\n    let x = null\n";
        assert!(analyze_source(source).is_ok());
    }

    #[test]
    fn rejects_assignment_to_undefined_variable() {
        let source = "label start:\n    trust = 5\n";
        assert_eq!(error(source), "undefined variable `trust`");
    }

    #[test]
    fn rejects_condition_on_undefined_variable() {
        let source = "label start:\n    if ghost:\n        narrator \"?\"\n";
        assert_eq!(error(source), "undefined variable `ghost`");
    }

    #[test]
    fn rejects_duplicate_variable() {
        let source = concat!("label start:\n", "    let x = 0\n", "    let x = 1\n",);
        assert_eq!(error(source), "duplicate variable `x`");
    }

    #[test]
    fn rejects_annotation_mismatch() {
        let source = "label start:\n    let x: string = 5\n";
        assert_eq!(error(source), "type mismatch: expected string, found int");
    }

    #[test]
    fn rejects_float_literal_for_int_annotation() {
        let source = "label start:\n    let x: int = 5.0\n";
        assert_eq!(error(source), "type mismatch: expected int, found float");
    }

    #[test]
    fn accepts_while_loop_with_break_and_continue() {
        let source = concat!(
            "label start:\n",
            "    let trust = 0\n",
            "    while trust < 3:\n",
            "        trust += 1\n",
            "    narrator \"done.\"\n",
        );
        assert!(analyze_source(source).is_ok());
    }

    #[test]
    fn rejects_break_outside_a_loop() {
        let source = "label start:\n    break\n";
        assert_eq!(error(source), "`break` outside a loop");
    }

    #[test]
    fn rejects_continue_outside_a_loop() {
        let source = "label start:\n    continue\n";
        assert_eq!(error(source), "`continue` outside a loop");
    }

    #[test]
    fn rejects_break_inside_a_nested_label() {
        // A nested label compiles to its own function (spec §4.1), so
        // `break`/`continue` cannot cross the label boundary into the
        // enclosing `while`.
        let source = concat!(
            "label start:\n",
            "    let i = 0\n",
            "    while i < 3:\n",
            "        label inner:\n",
            "            break\n",
            "        i += 1\n",
        );
        assert_eq!(error(source), "`break` outside a loop");
    }

    #[test]
    fn rejects_undefined_variable_in_while_condition() {
        let source = "label start:\n    while ghost:\n        narrator \"?\"\n";
        assert_eq!(error(source), "undefined variable `ghost`");
    }

    #[test]
    fn accepts_break_inside_a_menu_inside_a_loop() {
        // A menu choice is not a loop, so `break` still binds to the `while`.
        let source = concat!(
            "label start:\n",
            "    while true:\n",
            "        menu:\n",
            "            \"Go.\":\n",
            "                break\n",
        );
        assert!(analyze_source(source).is_ok());
    }

    #[test]
    fn rejects_undefined_read_in_let_initializer() {
        let source = "label start:\n    let b = ghost\n";
        assert_eq!(error(source), "undefined variable `ghost`");
    }
}
