// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Semantic analysis: label uniqueness, entry point, jump/call targets
//! (spec §3), and variable declarations (spec §4.9).

use crate::ast::{Expr, Param, Program, Statement, Type};
use std::collections::{HashMap, HashSet};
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

/// What `collect` gathers about a program.
#[derive(Default)]
struct Scope {
    /// Every label name, unique project-wide (spec §3).
    labels: HashSet<String>,
    /// Every readable variable name: `let` declarations and label
    /// parameters share one flat namespace (spec §4.9, §4.1), plus the
    /// built-in `_return` once any screen is called (spec §4.16).
    vars: HashSet<String>,
    /// Only the `let` declarations: a parameter may share a name with a
    /// `let` (Ren'Py parity), so the duplicate check runs against this set.
    lets: HashSet<String>,
    /// Each label's parameters, for `call` argument checks (spec §4.1).
    label_params: HashMap<String, Vec<Param>>,
    /// Every labeled `menu` name: a menu loop's re-display target, not a
    /// dispatch entry (spec §4.5). A jump may target it only from inside the
    /// menu's own choices; `call` never targets one.
    menu_labels: HashSet<String>,
}

/// Check a parsed program: unique labels, an existing `start` entry point,
/// defined `jump`/`call` targets, declared variables only (spec §3, §4.9),
/// `call` argument counts against the target's parameters (§4.1), and
/// `break`/`continue` inside loops.
///
/// # Errors
///
/// Returns the first semantic error found: a duplicate label or variable, a
/// missing entry point, an unknown `jump`/`call` target, an undefined
/// variable, a mismatched `call` argument list, or a `let` annotation
/// mismatched with its literal initializer.
pub fn analyze(program: &Program) -> Result<(), AnalyzeError> {
    let mut scope = Scope::default();
    collect(program, &mut scope)?;
    if !scope.labels.contains("start") {
        return Err(error("missing entry point `start`"));
    }
    check(program, &scope, 0, None)
}

/// Collect label and variable names, rejecting duplicates. Labels are
/// unique project-wide (spec §3); variables live in one flat namespace
/// per program (spec §4.9). Label parameters join the readable namespace
/// without a duplicate check: two labels may share a parameter name, and
/// a parameter may share a name with a `let`.
fn collect(stmts: &[Statement], scope: &mut Scope) -> Result<(), AnalyzeError> {
    for stmt in stmts {
        match stmt {
            Statement::Label { name, params, body } => {
                if !scope.labels.insert(name.clone()) {
                    return Err(error(format!("duplicate label `{name}`")));
                }
                let mut seen_params = HashSet::new();
                for param in params {
                    if !seen_params.insert(param.name.as_str()) {
                        return Err(error(format!(
                            "duplicate parameter `{}` in label `{name}`",
                            param.name
                        )));
                    }
                    scope.vars.insert(param.name.clone());
                }
                scope.label_params.insert(name.clone(), params.clone());
                collect(body, scope)?;
            }
            Statement::Let { name, ty, value } => {
                if !scope.lets.insert(name.clone()) {
                    return Err(error(format!("duplicate variable `{name}`")));
                }
                scope.vars.insert(name.clone());
                if let Some(mismatch) = type_mismatch(*ty, value) {
                    return Err(error(mismatch));
                }
            }
            Statement::Menu { label, choices, .. } => {
                if let Some(label) = label
                    && !scope.labels.insert(label.clone())
                {
                    return Err(error(format!("duplicate label `{label}`")));
                }
                if let Some(label) = label {
                    scope.menu_labels.insert(label.clone());
                }
                for choice in choices {
                    collect(&choice.body, scope)?;
                }
            }
            Statement::If {
                branches,
                else_body,
            } => {
                for branch in branches {
                    collect(&branch.body, scope)?;
                }
                if let Some(body) = else_body {
                    collect(body, scope)?;
                }
            }
            Statement::While { body, .. } => collect(body, scope)?,
            Statement::CallScreen { .. } => {
                // A `call screen` brings the built-in `_return` into the
                // readable namespace (§4.16); uncalled screens never do.
                scope.vars.insert("_return".to_owned());
            }
            _ => {}
        }
    }
    Ok(())
}

/// Verify `jump`/`call` targets and variable uses against the collected
/// inventories. `depth` counts enclosing `while` loops, so `break` and
/// `continue` are only accepted inside one. Entering a label resets `depth`:
/// a nested label compiles to its own function (spec §4.1), and `break` or
/// `continue` cannot cross a function boundary. `menu` names the innermost
/// enclosing labeled menu: a jump may target a menu label only from inside
/// that menu's own choices (spec §4.5), and the menu scope resets at nested
/// label boundaries too — the hoisted function has no menu context.
fn check(
    stmts: &[Statement],
    scope: &Scope,
    depth: usize,
    menu: Option<&str>,
) -> Result<(), AnalyzeError> {
    for stmt in stmts {
        match stmt {
            Statement::Jump { label } => {
                if scope.menu_labels.contains(label.as_str()) {
                    if menu != Some(label.as_str()) {
                        return Err(error(format!("cannot jump to menu `{label}`")));
                    }
                } else if !scope.labels.contains(label.as_str()) {
                    return Err(error(format!("unknown label `{label}`")));
                }
            }
            Statement::Call { label, args } => {
                if scope.menu_labels.contains(label.as_str()) {
                    return Err(error(format!("cannot call menu `{label}`")));
                }
                if !scope.labels.contains(label.as_str()) {
                    return Err(error(format!("unknown label `{label}`")));
                }
                check_call_args(label, args, &scope.label_params)?;
                for arg in args {
                    check_expr(arg, &scope.vars)?;
                }
            }
            Statement::Assign { name, value, .. } => {
                if !scope.vars.contains(name.as_str()) {
                    return Err(error(format!("undefined variable `{name}`")));
                }
                check_expr(value, &scope.vars)?;
            }
            Statement::Let { value, .. } => check_expr(value, &scope.vars)?,
            Statement::Expr { expr } => check_expr(expr, &scope.vars)?,
            Statement::If {
                branches,
                else_body,
            } => {
                for branch in branches {
                    check_expr(&branch.condition, &scope.vars)?;
                    check(&branch.body, scope, depth, menu)?;
                }
                if let Some(body) = else_body {
                    check(body, scope, depth, menu)?;
                }
            }
            // The menu scope resets at a nested-label boundary like `depth`:
            // the label also compiles to a hoisted function with no menu
            // context, so a re-display jump inside it is not sound.
            Statement::Label { body, .. } => check(body, scope, 0, None)?,
            Statement::Menu { label, choices, .. } => {
                // An unlabeled menu keeps the enclosing menu's context,
                // mirroring codegen's menu-label tracking (spec §4.5).
                let menu_scope = match label {
                    Some(name) => Some(name.as_str()),
                    None => menu,
                };
                for choice in choices {
                    if let Some(condition) = &choice.condition {
                        check_expr(condition, &scope.vars)?;
                    }
                    check(&choice.body, scope, depth, menu_scope)?;
                }
            }
            Statement::While { condition, body } => {
                check_expr(condition, &scope.vars)?;
                check(body, scope, depth + 1, menu)?;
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

/// Verify a `call`'s arguments against the target label's parameters
/// (spec §4.1): arguments bind positionally, so more arguments than the
/// label takes is an error, and every omitted trailing parameter must have
/// a default.
fn check_call_args(
    label: &str,
    args: &[Expr],
    label_params: &HashMap<String, Vec<Param>>,
) -> Result<(), AnalyzeError> {
    let Some(params) = label_params.get(label).map(Vec::as_slice) else {
        return Ok(());
    };
    if args.len() > params.len() {
        return Err(error(format!(
            "call `{label}` passes {} arguments but the label takes {}",
            args.len(),
            params.len()
        )));
    }
    for param in &params[args.len()..] {
        if param.default.is_none() {
            return Err(error(format!(
                "call `{label}` omits parameter `{}` which has no default",
                param.name
            )));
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
/// kind, describe the mismatch. Non-literal initializers are not
/// statically checked (spec §5: `int` promotes to `float`).
fn type_mismatch(ty: Option<Type>, value: &Expr) -> Option<String> {
    let ty = ty?;
    let found = match value {
        Expr::Int(_) => "int",
        Expr::Float(_) => "float",
        Expr::Bool(_) => "bool",
        Expr::Str(_) => "string",
        Expr::Null => "null",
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
        Type::Null => "null",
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
    fn accepts_return_value_from_called_screen() {
        // §4.16: a `call screen` makes `_return` readable in the story.
        let source = concat!(
            "screen choice(x):\n",
            "    textbutton \"A\" action Return(x)\n",
            "label start:\n",
            "    call screen choice(1)\n",
            "    if _return == 1:\n",
            "        narrator \"yes\"\n",
            "    return\n",
        );
        assert!(analyze_source(source).is_ok());
    }

    #[test]
    fn rejects_return_without_call_screen() {
        // `_return` exists only once some screen is called (§4.16).
        let source = "label start:\n    if _return == 1:\n        narrator \"y\"\n    return\n";
        assert_eq!(error(source), "undefined variable `_return`");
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
    fn rejects_jump_to_a_menu_label_in_another_label() {
        // AUD-10: a menu label is the menu loop's re-display target, not a
        // dispatch entry — a jump from another label compiled and silently
        // ended the game at runtime (dispatch falls through to `_ => None`).
        let source = concat!(
            "label start:\n",
            "    jump pick\n",
            "label other:\n",
            "    menu pick:\n",
            "        \"go\":\n",
            "            pass\n",
        );
        assert_eq!(error(source), "cannot jump to menu `pick`");
    }

    #[test]
    fn rejects_call_to_a_menu_label() {
        // A menu is not a function: `call` has no dispatch entry to bind,
        // and re-display semantics do not apply to a call.
        let source = concat!(
            "label start:\n",
            "    call pick\n",
            "label other:\n",
            "    menu pick:\n",
            "        \"go\":\n",
            "            pass\n",
        );
        assert_eq!(error(source), "cannot call menu `pick`");
    }

    #[test]
    fn accepts_jump_to_the_enclosing_menu_label() {
        // Guard: the re-display jump inside the menu's own choices stays
        // legal (spec §4.5) — it compiles to `continue`, not a dispatch jump.
        let source = concat!(
            "label start:\n",
            "    menu again:\n",
            "        \"go\":\n",
            "            jump again\n",
            "        \"stop\":\n",
            "            return\n",
        );
        assert!(analyze_source(source).is_ok());
    }

    #[test]
    fn rejects_menu_jump_from_a_nested_label() {
        // A nested label also compiles to a hoisted function with no menu
        // context, so a re-display jump inside it cannot be sound from every
        // entry path — the menu scope resets at the label boundary, exactly
        // like `break`/`continue` depth.
        let source = concat!(
            "label start:\n",
            "    menu pick:\n",
            "        \"go\":\n",
            "            label inner:\n",
            "                jump pick\n",
        );
        assert_eq!(error(source), "cannot jump to menu `pick`");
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
    fn rejects_undefined_variable_in_a_menu_choice_condition() {
        let source = "label start:\n    menu:\n        \"go\" if ghost:\n            return\n";
        assert_eq!(error(source), "undefined variable `ghost`");
    }

    #[test]
    fn accepts_a_menu_choice_condition_on_a_declared_variable() {
        let source = "label start:\n    let trust = 0\n    menu:\n        \"go\" if trust > 5:\n            return\n";
        assert!(analyze_source(source).is_ok());
    }

    #[test]
    fn rejects_duplicate_variable() {
        let source = concat!("label start:\n", "    let x = 0\n", "    let x = 1\n",);
        assert_eq!(error(source), "duplicate variable `x`");
    }

    #[test]
    fn rejects_duplicate_parameter_in_a_label() {
        // AUD-09: two parameters with one name generate a Rust signature
        // that binds `a` twice (E0415); the definition must be rejected up
        // front, before codegen or cargo.
        let source = concat!(
            "label test(a, a):\n",
            "    pass\n",
            "label start:\n",
            "    call test(1, 2)\n",
        );
        assert_eq!(error(source), "duplicate parameter `a` in label `test`");
    }

    #[test]
    fn rejects_duplicate_parameter_in_a_nested_label() {
        let source = concat!(
            "label start:\n",
            "    while true:\n",
            "        label inner(a = 0, a = 1):\n",
            "            pass\n",
        );
        assert_eq!(error(source), "duplicate parameter `a` in label `inner`");
    }

    #[test]
    fn accepts_the_same_parameter_name_in_two_labels() {
        // Ren'Py parity (spec §4.1): two labels may share a parameter name;
        // the duplicate check is per label definition, not project-wide.
        let source = concat!(
            "label greet(a = 1):\n",
            "    pass\n",
            "label farewell(a = 2):\n",
            "    pass\n",
            "label start:\n",
            "    call greet\n",
            "    call farewell\n",
        );
        assert!(analyze_source(source).is_ok());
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

    #[test]
    fn accepts_parameter_reads_inside_the_label() {
        // A parameter is a variable read like any other (spec §4.1).
        let source = concat!(
            "label start:\n",
            "    call greet(\"mei\")\n",
            "label greet(name = \"x\"):\n",
            "    if name == \"mei\":\n",
            "        pass\n",
        );
        assert!(analyze_source(source).is_ok());
    }

    #[test]
    fn rejects_call_with_too_many_arguments() {
        let source = concat!(
            "label start:\n",
            "    call greet(1, 2)\n",
            "label greet(a = 0):\n",
            "    pass\n",
        );
        assert_eq!(
            error(source),
            "call `greet` passes 2 arguments but the label takes 1"
        );
    }

    #[test]
    fn rejects_call_omitting_a_parameter_without_default() {
        let source = concat!(
            "label start:\n",
            "    call greet\n",
            "label greet(target, note = \"x\"):\n",
            "    pass\n",
        );
        assert_eq!(
            error(source),
            "call `greet` omits parameter `target` which has no default"
        );
    }

    #[test]
    fn accepts_parameter_name_sharing_a_variable() {
        // A parameter and a `let` may share a name (Ren'Py parity: the
        // parameter shadows the store variable inside the label); the type
        // collision is caught later, by codegen.
        let source = concat!(
            "label greet(text = \"y\"):\n",
            "    if text == \"y\":\n",
            "        pass\n",
            "label start:\n",
            "    let text = 1\n",
            "    call greet(\"x\")\n",
        );
        assert!(analyze_source(source).is_ok());
    }

    #[test]
    fn rejects_undefined_variable_in_call_argument() {
        let source = concat!(
            "label start:\n",
            "    call greet(ghost)\n",
            "label greet(a = 0):\n",
            "    pass\n",
        );
        assert_eq!(error(source), "undefined variable `ghost`");
    }
}
