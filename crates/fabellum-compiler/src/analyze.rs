// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Semantic analysis: label uniqueness, entry point, and jump/call targets
//! (spec §3).

use crate::ast::{Program, Statement};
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

/// Check a parsed program: every label is unique, the `start` entry point
/// exists, and every `jump`/`call` target is defined (spec §3).
///
/// # Errors
///
/// Returns the first semantic error found: a duplicate label, a missing
/// entry point, or a `jump`/`call` to an undefined label.
pub fn analyze(program: &Program) -> Result<(), AnalyzeError> {
    let mut labels: HashSet<String> = HashSet::new();
    collect_labels(program, &mut labels)?;
    if !labels.contains("start") {
        return Err(error("missing entry point `start`"));
    }
    check_targets(program, &labels)
}

/// Collect every label name, rejecting duplicates (spec §3: labels are
/// unique project-wide; within one file, uniqueness is per program).
fn collect_labels(stmts: &[Statement], labels: &mut HashSet<String>) -> Result<(), AnalyzeError> {
    for stmt in stmts {
        match stmt {
            Statement::Label { name, body } => {
                if !labels.insert(name.clone()) {
                    return Err(error(format!("duplicate label `{name}`")));
                }
                collect_labels(body, labels)?;
            }
            Statement::Menu { choices } => {
                for choice in choices {
                    collect_labels(&choice.body, labels)?;
                }
            }
            Statement::If {
                branches,
                else_body,
            } => {
                for branch in branches {
                    collect_labels(&branch.body, labels)?;
                }
                if let Some(body) = else_body {
                    collect_labels(body, labels)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Verify every `jump`/`call` target names a collected label.
fn check_targets(stmts: &[Statement], labels: &HashSet<String>) -> Result<(), AnalyzeError> {
    for stmt in stmts {
        match stmt {
            Statement::Jump { label } | Statement::Call { label } => {
                if !labels.contains(label.as_str()) {
                    return Err(error(format!("unknown label `{label}`")));
                }
            }
            Statement::Label { body, .. } => check_targets(body, labels)?,
            Statement::Menu { choices } => {
                for choice in choices {
                    check_targets(&choice.body, labels)?;
                }
            }
            Statement::If {
                branches,
                else_body,
            } => {
                for branch in branches {
                    check_targets(&branch.body, labels)?;
                }
                if let Some(body) = else_body {
                    check_targets(body, labels)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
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
}
