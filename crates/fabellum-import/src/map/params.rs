// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Label parameters and call arguments: the pre-pass that decides which
//! Ren'Py parameter lists and `call` argument lists survive into Fabellum.
//!
//! A Ren'Py parameter is a Python name with an optional Python-expression
//! default; a call site passes Python expressions positionally or by name
//! (`call f(x, flag=True)`). Fabellum carries a parameter list on the label
//! (`label f(a=1):`) and positional arguments on the call (`call f(1):`),
//! typed once per parameter. Only literals survive: a number, a string,
//! `True`/`False` (lowercased) — and a keyword argument whose name is the
//! parameter at its position carries its literal value, since Fabellum
//! calls are positional. A parameter list survives only if every call of
//! its label can carry its arguments — otherwise a dropped argument list
//! would leave a required parameter unfilled, which Fabellum rejects.

use std::collections::{HashMap, HashSet};

use crate::scan::Line;
use crate::text::{
    delim_balance, find_string_span, is_fbl_number, is_label_name, normalize_string, quote_open,
    split_first_word,
};

/// Every label parameter list that parses into Fabellum literals: label
/// name to the emitted parameter specs (`a=1`, `b`), in source order.
/// A list that spans lines, carries a non-literal default, or repeats a
/// label is not a candidate.
pub(crate) fn candidates(lines: &[Line]) -> HashMap<String, Vec<String>> {
    let mut out = HashMap::new();
    for line in lines {
        let (keyword, tail) = split_first_word(&line.text);
        if keyword != "label" {
            continue;
        }
        let Some(tail) = tail.strip_suffix(':') else {
            continue;
        };
        let Some((bare, params)) = tail.split_once('(') else {
            continue;
        };
        let name = bare.trim();
        if !is_label_name(name) {
            continue;
        }
        // A parameter list that spans lines is not a candidate: the mapping
        // sees one line at a time.
        let Some(inner) = params.strip_suffix(')') else {
            continue;
        };
        let Some(specs) = parse_specs(inner) else {
            continue;
        };
        if !specs.is_empty() {
            out.entry(name.to_string()).or_insert(specs);
        }
    }
    out
}

/// Every `call NAME(...)` line: target name and its argument list — `None`
/// when the arguments span lines or cannot be split, `Some(empty)` for a
/// bare `call NAME`.
pub(crate) fn call_sites(lines: &[Line]) -> Vec<(String, Option<Vec<String>>)> {
    let mut out = Vec::new();
    for line in lines {
        let (keyword, tail) = split_first_word(&line.text);
        if keyword != "call" {
            continue;
        }
        let Some((target, args)) = split_call(tail) else {
            continue;
        };
        let args = match args {
            None => Some(Vec::new()),
            Some(_) if delim_balance(&line.text) > 0 || quote_open(&line.text) => None,
            Some(text) => split_top(&text),
        };
        out.push((target, args));
    }
    out
}

/// The candidates that survive: a label keeps its parameter list when every
/// call of the label can carry its arguments and every position takes one
/// type.
pub(crate) fn retained(
    candidates: HashMap<String, Vec<String>>,
    sites: &[(String, Option<Vec<String>>)],
) -> HashMap<String, Vec<String>> {
    let mut out = HashMap::new();
    for (label, params) in candidates {
        if keeps(&params, &label, sites) {
            out.insert(label, params);
        }
    }
    out
}

/// The argument text to emit for the `call` at this line, given the
/// label's retained parameter specs — `None` when the arguments drop
/// (multi-line, non-literal, or an arity the parameter list cannot take).
pub(crate) fn callable_args(line: &Line, params: &[String]) -> Option<String> {
    if delim_balance(&line.text) > 0 || quote_open(&line.text) {
        return None;
    }
    let (_, tail) = split_first_word(&line.text);
    let (_, args) = split_call(tail)?;
    let args = split_top(&args?)?;
    let required = required_count(params);
    if args.is_empty() || args.len() > params.len() || args.len() < required {
        return None;
    }
    let mut out = Vec::with_capacity(args.len());
    for (index, arg) in args.iter().enumerate() {
        out.push(arg_value(arg, &params[index])?);
    }
    Some(out.join(", "))
}

/// The argument text to emit for the argument at position `index` of a
/// call, given the parameter spec at that position: a Fabellum literal,
/// or a Ren'Py keyword argument (`name=value`) whose name matches the
/// parameter — its value carries, since Fabellum calls are positional.
/// `None` for anything else.
pub(crate) fn arg_value(arg: &str, param: &str) -> Option<String> {
    let arg = arg.trim();
    if let Some((name, value)) = keyword_split(arg) {
        let param_name = param.split_once('=').map_or(param, |(name, _)| name).trim();
        return (name == param_name).then(|| mappable(value)).flatten();
    }
    mappable(arg)
}

/// Splits a keyword argument `name=value`: the name is a bare label name
/// and the value does not start with `=` — a value starting with `=` is
/// the right half of a comparison (`x=="y"`), not an assignment.
fn keyword_split(arg: &str) -> Option<(&str, &str)> {
    let (name, value) = arg.split_once('=')?;
    let name = name.trim();
    if !is_label_name(name) || value.starts_with('=') {
        return None;
    }
    Some((name, value.trim()))
}

/// Whether a candidate parameter list survives its label's call sites.
fn keeps(params: &[String], label: &str, sites: &[(String, Option<Vec<String>>)]) -> bool {
    let required = required_count(params);
    if required > 0 {
        // Every call must carry every required argument: a call that drops
        // its arguments would leave a required parameter unfilled, which
        // Fabellum rejects.
        let mut seen = false;
        for (target, args) in sites {
            if target != label {
                continue;
            }
            seen = true;
            let Some(args) = args else {
                return false;
            };
            if args.len() > params.len() || args.len() < required {
                return false;
            }
            if !args
                .iter()
                .enumerate()
                .all(|(index, arg)| arg_value(arg, &params[index]).is_some())
            {
                return false;
            }
        }
        if !seen {
            return false;
        }
    }
    // Every position takes one type: the default and every carried argument
    // must agree, or the generated label function would not compile.
    for (index, param) in params.iter().enumerate() {
        let mut kind = param
            .split_once('=')
            .and_then(|(_, default)| kind_of(default));
        for (target, args) in sites {
            if target != label {
                continue;
            }
            let Some(args) = args else {
                continue;
            };
            if args.len() > params.len() {
                // This call drops its arguments; it says nothing.
                continue;
            }
            let Some(value) = args.get(index).and_then(|arg| arg_value(arg, param)) else {
                continue;
            };
            let Some(arg_kind) = kind_of(&value) else {
                continue;
            };
            if let Some(expected) = kind
                && expected != arg_kind
            {
                return false;
            }
            kind = Some(arg_kind);
        }
    }
    true
}

/// The names the retained parameter lists declare: a phantom `let` for one
/// would collide with the parameter on type — the parameter is the
/// declaration.
pub(crate) fn declared_names(params: &HashMap<String, Vec<String>>) -> HashSet<String> {
    params
        .values()
        .flatten()
        .map(|spec| {
            spec.split_once('=')
                .map_or(spec.as_str(), |(name, _)| name)
                .to_string()
        })
        .collect()
}

/// The leading parameters without a default — the ones every call must
/// pass (Ren'Py keeps defaults at the end of the list).
fn required_count(params: &[String]) -> usize {
    params
        .iter()
        .take_while(|param| !param.contains('='))
        .count()
}

/// The parameter specs of a label header's parameter list, emitted for
/// Fabellum: `name=literal` with `True`/`False` lowercased, or a bare
/// required `name`. `None` when any spec is not a Fabellum literal.
fn parse_specs(inner: &str) -> Option<Vec<String>> {
    let specs = split_top(inner)?;
    let mut out = Vec::with_capacity(specs.len());
    for spec in &specs {
        if let Some((name, default)) = spec.split_once('=') {
            let name = name.trim();
            if !is_label_name(name) || default.starts_with('=') {
                return None;
            }
            out.push(format!("{name}={}", mappable(default)?));
        } else {
            if !is_label_name(spec) {
                return None;
            }
            out.push(spec.clone());
        }
    }
    Some(out)
}

/// Splits a call's remainder into its target and argument text: the target
/// is a plain label name (a `from` tag stripped), the arguments `None` for
/// a bare call, `Some(inner)` between the parentheses — possibly
/// unbalanced when the call spans lines.
fn split_call(rest: &str) -> Option<(String, Option<String>)> {
    let name = strip_from_tag(rest.trim());
    if let Some((base, args)) = name.split_once('(') {
        let base = base.trim();
        if !is_label_name(base) {
            return None;
        }
        let inner = args.strip_suffix(')').unwrap_or(args);
        return Some((base.to_string(), Some(inner.to_string())));
    }
    let name = name.trim();
    if !is_label_name(name) {
        return None;
    }
    Some((name.to_string(), None))
}

/// The text before a `from` tag (`call f(1) from y` names `f(1)`); a
/// `from` inside a string literal is part of the word around it.
fn strip_from_tag(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    match words.iter().position(|word| *word == "from") {
        Some(pos) => words[..pos].join(" "),
        None => text.to_string(),
    }
}

/// Splits on top-level commas: grouping and string literals nest, so a
/// comma inside them belongs to one element. `None` when a quote or group
/// stays open.
fn split_top(text: &str) -> Option<Vec<String>> {
    if text.trim().is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    let mut current = String::new();
    let mut depth = 0;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in text.chars() {
        if let Some(open) = quote {
            current.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == open {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(ch);
    }
    if quote.is_some() || depth != 0 {
        return None;
    }
    out.push(current);
    Some(out.iter().map(|part| part.trim().to_string()).collect())
}

/// A Ren'Py literal Fabellum can carry: a number, a string (escapes
/// normalized), or `True`/`False` lowercased. Everything else — a bare
/// name, `None`, a member access, a call — is `None`.
fn mappable(text: &str) -> Option<String> {
    let text = text.trim();
    if text == "True" {
        return Some("true".to_string());
    }
    if text == "False" {
        return Some("false".to_string());
    }
    if is_fbl_number(text) {
        return Some(text.to_string());
    }
    let (span, start, end) = find_string_span(text)?;
    (start == 0 && end == text.len()).then(|| normalize_string(span))
}

/// The type a literal takes in Fabellum: `bool`, `int`, `float`, or `str`.
/// Positions must not mix them — the label function takes one type. Both
/// spellings of a boolean count: the Ren'Py form (`True`/`False`) in a call
/// argument, the Fabellum form (`true`/`false`) in a parameter default.
pub(crate) fn kind_of(text: &str) -> Option<&'static str> {
    let text = text.trim();
    if text == "True" || text == "False" || text == "true" || text == "false" {
        return Some("bool");
    }
    if is_fbl_number(text) {
        return Some(if text.contains(['.', 'e', 'E']) {
            "float"
        } else {
            "int"
        });
    }
    let (_, start, end) = find_string_span(text)?;
    (start == 0 && end == text.len()).then_some("str")
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::{call_sites, callable_args, candidates, retained};
    use crate::scan::scan;

    #[test]
    fn candidates_keep_literals_and_required_parameters() {
        let lines = scan("label f(a=1, b=\"x\", c, d=True):\n    pass\n").unwrap();
        assert_eq!(
            candidates(&lines)["f"].as_slice(),
            ["a=1", "b=\"x\"", "c", "d=true"]
        );
    }

    #[test]
    fn candidates_drop_non_literal_lists() {
        for source in [
            "label f(a=None):\n    pass\n",
            "label f(a=other):\n    pass\n",
            "label f(a=obj.x):\n    pass\n",
            // A list that spans lines is not a candidate.
            "label f(a,\n    b=1):\n    pass\n",
        ] {
            assert!(candidates(&scan(source).unwrap()).is_empty(), "{source}");
        }
    }

    #[test]
    fn retained_demotes_when_a_call_cannot_carry_the_arguments() {
        let candidates = HashMap::from([("f".to_string(), vec!["a".to_string()])]);
        // No call site: the required parameter has no inferable type.
        assert!(retained(candidates.clone(), &[]).is_empty());
        // An unmappable argument: the call would drop it.
        let sites = vec![("f".to_string(), Some(vec!["x[0]".to_string()]))];
        assert!(retained(candidates.clone(), &sites).is_empty());
        // A literal argument: the list survives.
        let sites = vec![("f".to_string(), Some(vec!["\"mei\"".to_string()]))];
        assert_eq!(retained(candidates, &sites)["f"].as_slice(), ["a"]);
    }

    #[test]
    fn retained_demotes_on_a_type_mixed_position() {
        let candidates = HashMap::from([("f".to_string(), vec!["a".to_string()])]);
        let sites = vec![
            ("f".to_string(), Some(vec!["1".to_string()])),
            ("f".to_string(), Some(vec!["\"s\"".to_string()])),
        ];
        assert!(retained(candidates, &sites).is_empty());
    }

    #[test]
    fn retained_keeps_a_defaulted_list_when_one_call_drops() {
        // All parameters defaulted: a call that cannot carry its arguments
        // still maps (as a bare call), the list survives.
        let candidates = HashMap::from([("f".to_string(), vec!["a=1".to_string()])]);
        let sites = vec![("f".to_string(), Some(vec!["obj.x".to_string()]))];
        assert_eq!(retained(candidates, &sites)["f"].as_slice(), ["a=1"]);
    }

    #[test]
    fn call_sites_split_targets_and_argument_lists() {
        let lines =
            scan("call f(1, \"two\")\ncall g\ncall h(1,\n    2)\ncall screen m(1)\n").unwrap();
        assert_eq!(
            call_sites(&lines),
            [
                (
                    "f".to_string(),
                    Some(vec!["1".to_string(), "\"two\"".to_string()])
                ),
                ("g".to_string(), Some(Vec::new())),
                ("h".to_string(), None),
            ]
        );
    }

    #[test]
    fn callable_args_emits_only_literal_lists() {
        let lines = scan("call f(1, True)\ncall f(x)\ncall f(\n 1)\ncall f()").unwrap();
        let params = ["a=1".to_string(), "b=2".to_string()];
        assert_eq!(
            callable_args(&lines[0], &params).as_deref(),
            Some("1, true")
        );
        assert_eq!(callable_args(&lines[1], &params), None);
        assert_eq!(callable_args(&lines[2], &params), None);
        assert_eq!(callable_args(&lines[3], &params), None);
    }

    #[test]
    fn callable_args_carries_a_keyword_argument_matching_its_parameter() {
        // Ren'Py keyword arguments bind by name; Fabellum calls are
        // positional, so `is_h=True` at the position of parameter `is_h`
        // carries its value.
        let lines = scan("call f(\"x\", is_h=True)").unwrap();
        let params = ["target".to_string(), "is_h=false".to_string()];
        assert_eq!(
            callable_args(&lines[0], &params).as_deref(),
            Some("\"x\", true")
        );
    }

    #[test]
    fn callable_args_drops_a_keyword_argument_whose_name_mismatches() {
        // A keyword name that is not the parameter at its position cannot
        // be carried positionally: the whole list drops.
        let lines = scan("call f(\"x\", other=True)").unwrap();
        let params = ["target".to_string(), "is_h=false".to_string()];
        assert_eq!(callable_args(&lines[0], &params), None);
    }

    #[test]
    fn a_comparison_is_not_a_keyword_argument() {
        // `x=="y"` is a boolean expression, not `x` assigned `"y"`: it
        // stays unmappable and the list drops.
        let lines = scan("call f(x==\"y\")").unwrap();
        let params = ["x=\"\"".to_string()];
        assert_eq!(callable_args(&lines[0], &params), None);
    }

    #[test]
    fn retained_keeps_a_list_whether_a_call_passes_keyword_arguments() {
        let candidates = HashMap::from([(
            "f".to_string(),
            vec!["target".to_string(), "is_h=false".to_string()],
        )]);
        let sites = vec![
            ("f".to_string(), Some(vec!["\"x\"".to_string()])),
            (
                "f".to_string(),
                Some(vec!["\"x\"".to_string(), "is_h=True".to_string()]),
            ),
        ];
        assert_eq!(
            retained(candidates, &sites)["f"].as_slice(),
            ["target", "is_h=false"]
        );
    }

    #[test]
    fn retained_demotes_on_a_keyword_argument_of_a_mixed_type() {
        // The keyword value takes the position's type: a string at a
        // boolean parameter mixes the position and demotes the list.
        let candidates = HashMap::from([("f".to_string(), vec!["is_h=false".to_string()])]);
        let sites = vec![("f".to_string(), Some(vec!["is_h=\"yes\"".to_string()]))];
        assert!(retained(candidates, &sites).is_empty());
    }
}
