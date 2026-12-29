// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Importer from Ren'Py scripts (`.rpy`) to Fabellum Script (`.fbl`).
//!
//! [`import`] maps the Ren'Py constructions that have a Fabellum equivalent
//! (see spec §8) and reports everything else: project configuration
//! (`define` of a `Character`, `python`, ...) is skipped with a warning,
//! while statements the importer cannot represent are errors with line
//! numbers. `image` definitions and `transform` blocks are mapped and hoisted
//! to the top of the output, since Fabellum requires them at the top level
//! (spec §4.3a, §4.3b).

mod map;
mod project;
mod scan;
mod text;

pub use project::{ProjectFile, import_project};

/// One problem found in a Ren'Py script, anchored at a 1-based line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// The script the diagnostic points at, when it came from a project
    /// import of several scripts; `None` for a single-script import.
    pub file: Option<String>,
    /// 1-based line the diagnostic points at.
    pub line: usize,
    /// Human-readable explanation.
    pub message: String,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.file {
            Some(file) => write!(f, "{file}:{}: {}", self.line, self.message),
            None => write!(f, "line {}: {}", self.line, self.message),
        }
    }
}

/// A successful import: the `.fbl` script plus non-fatal warnings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    /// The converted Fabellum Script.
    pub script: String,
    /// Skipped constructs and dropped details, in source order.
    pub warnings: Vec<Diagnostic>,
}

/// Converts a Ren'Py script to Fabellum Script.
///
/// # Errors
///
/// Returns every diagnostic for statements the importer cannot represent;
/// the caller decides whether to abort (the CLI does).
pub fn import(source: &str) -> Result<Import, Vec<Diagnostic>> {
    let lines = scan::scan(source).map_err(|error| vec![error])?;
    let mut mapped = map::map(&lines);
    if !mapped.errors.is_empty() {
        return Err(mapped.errors);
    }
    let declared = std::mem::take(&mut mapped.declared);
    let mut warnings = std::mem::take(&mut mapped.warnings);
    warnings.extend(map::declare_phantoms(&mut mapped, &declared));
    map::declare_stub_labels(&mut mapped);
    Ok(Import {
        script: mapped.script(),
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::{Import, import};

    fn imported(source: &str) -> Import {
        import(source).expect("import succeeds")
    }

    #[test]
    fn converts_core_statements() {
        let source = "\
label start:
    scene bg street at dusk with dissolve
    show mei happy
    mei \"You're late.\"
    \"The rain hadn't stopped.\"
    play music \"theme.ogg\"
    stop music
    play sound \"click.ogg\"
    $ trust = 0
    $ trust += 1
    if trust > 3:
        mei \"I trust you.\"
    menu:
        \"Open the letter.\":
            jump letter
        \"Ask.\":
            call ask
            return
label letter:
    narrator \"Done.\"
    return
label ask:
    pass
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "\
label start:
    scene street at dusk with dissolve
    show mei happy
    mei \"You're late.\"
    narrator \"The rain hadn't stopped.\"
    music \"theme.ogg\"
    music stop
    sound \"click.ogg\"
    let trust = 0
    trust = trust + 1
    if trust > 3:
        mei \"I trust you.\"
    menu:
        \"Open the letter.\":
            jump letter
        \"Ask.\":
            call ask
            return
label letter:
    narrator \"Done.\"
    return
label ask:
    pass
"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn while_loops_break_and_continue_pass_through() {
        let source = "\
label start:
    $ trust = 0
    while trust < 3:
        narrator \"tick\"
        $ trust += 1
    while true:
        narrator \"loop\"
        continue
    while true:
        break
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "\
label start:
    let trust = 0
    while trust < 3:
        narrator \"tick\"
        trust = trust + 1
    while true:
        narrator \"loop\"
        continue
    while true:
        break
"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn pass_statements_pass_through() {
        let result = imported("label start:\n    pass\n    narrator \"x\"\n");
        assert_eq!(
            result.script,
            "label start:\n    pass\n    narrator \"x\"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_condition_variable_that_is_never_introduced_is_declared_with_a_warning() {
        // Ren'Py games set some globals inside `python:` blocks, which the
        // import skips. Dropping the branch would lose story content, so the
        // variable is declared with a fresh-game value instead — the
        // analyzer rejects a read of an undeclared name.
        let result =
            imported("label start:\n    if ghost:\n        narrator \"x\"\n        return\n");
        assert_eq!(
            result.script,
            "let ghost = false\nlabel start:\n    if ghost:\n        narrator \"x\"\n        return\n"
        );
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(result.warnings[0].message.contains("ghost"));
    }

    #[test]
    fn fractional_threshold_does_not_override_a_later_float_declaration() {
        let condition = "label start:\n    if ratio > 0.5:\n        pass\n";
        let missing = imported(condition);
        assert_eq!(missing.script, format!("let ratio = 0\n{condition}"));
        assert_eq!(missing.warnings.len(), 1);
        assert!(missing.warnings[0].message.contains("ratio"));

        let assigned = imported(&format!("{condition}    $ ratio = 0.75\n"));
        assert_eq!(
            assigned.script,
            format!("{condition}    let ratio = 0.75\n")
        );
        assert!(assigned.warnings.is_empty(), "{:?}", assigned.warnings);
    }

    #[test]
    fn a_numeric_condition_variable_is_declared_as_zero() {
        let result = imported("label start:\n    if score > 1:\n        narrator \"x\"\n");
        assert!(
            result.script.starts_with("let score = 0\n"),
            "{}",
            result.script
        );
        assert!(
            result.warnings.iter().any(|w| w.message.contains("score")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_define_kind_reaches_a_phantom_compared_to_it() {
        // `DRAW` is an integer defined by a literal; `_return` is only ever
        // compared with it, so the phantom must be an integer too — a
        // `let _return = ""` would not compile against `let DRAW = 4`.
        let result = imported(
            "define DRAW = 4\nlabel start:\n    if _return == DRAW:\n        narrator \"x\"\n",
        );
        assert!(
            result.script.starts_with("let _return = 0\n"),
            "{}",
            result.script
        );
    }

    #[test]
    fn a_phantom_kind_spreads_to_names_compared_with_it() {
        // The first comparison makes `_return` an integer (of the `define`),
        // the second spreads that to `player_color`: both must be declared
        // with the same kind or the generated comparisons would not typecheck.
        let result = imported(
            "define DRAW = 4\n\
             label start:\n    \
             if _return == DRAW:\n        narrator \"a\"\n    \
             if _return == player_color:\n        narrator \"b\"\n",
        );
        assert!(
            result
                .script
                .starts_with("let _return = 0\nlet player_color = 0\n"),
            "{}",
            result.script
        );
    }

    #[test]
    fn a_python_unknown_escape_in_dialogue_becomes_an_escaped_backslash() {
        // Python keeps the backslash for an unknown escape (`\%` is a literal
        // backslash plus `%`); Fabellum needs `\\%` to say the same thing.
        let result = imported("label start:\n    player \"It's not 100\\% perfect.\"\n");
        assert!(
            result
                .script
                .contains("player \"It's not 100\\\\% perfect.\""),
            "{}",
            result.script
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_python_unknown_escape_in_a_condition_is_normalized() {
        let result = imported(
            "define tag = \"x\"\n\
             label start:\n    \
             if tag == \"100\\%\":\n        narrator \"a\"\n",
        );
        assert!(
            result.script.contains("if tag == \"100\\\\%\":"),
            "{}",
            result.script
        );
    }

    #[test]
    fn a_python_unknown_escape_in_a_translation_pair_is_normalized() {
        let result = imported(
            "language english\n\
             translate english strings:\n    \
             old \"100\\%\"\n    \
             new \"100 percent\"\n",
        );
        assert!(result.script.contains("100\\\\%"), "{}", result.script);
    }

    #[test]
    fn a_menu_choice_with_pass_keeps_its_body() {
        let result = imported("label start:\n    menu:\n        \"quiet\":\n            pass\n");
        assert_eq!(
            result.script,
            "label start:\n    menu:\n        \"quiet\":\n            pass\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn inline_comments_do_not_break_block_headers() {
        let result = imported(
            "define trust = False\n\
             label start:\n    if trust:\n        narrator \"x\" # trailing\n    return # end\n",
        );
        assert_eq!(
            result.script,
            "let trust = false\nlabel start:\n    if trust:\n        narrator \"x\"\n    return\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn an_else_branch_whose_only_statement_is_dropped_gets_a_pass() {
        // `$ replay_end()` is a call: the `$` mapper drops it, leaving the
        // `else` body empty. Fabellum rejects an empty block, so the importer
        // backfills `pass` (the imachine_replay shape: a dedented statement
        // follows the empty branch).
        let source = "\
define trust = 0
label start:
    if trust == 1:
        narrator \"a\"
    else:
        $ replay_end()
    narrator \"done\"
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "\
let trust = 0
label start:
    if trust == 1:
        narrator \"a\"
    else:
        pass
    narrator \"done\"
"
        );
    }

    #[test]
    fn an_if_chain_with_empty_branches_backfills_each() {
        // Both the `if` and the `elif` bodies are a single dropped `$` call;
        // each empty branch gets its own `pass`, the `else` keeps its body.
        let source = "\
define a = False
define b = False
label start:
    if a:
        $ replay_end()
    elif b:
        $ replay_end()
    else:
        narrator \"c\"
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "\
let a = false
let b = false
label start:
    if a:
        pass
    elif b:
        pass
    else:
        narrator \"c\"
"
        );
    }

    #[test]
    fn an_empty_while_body_gets_a_pass() {
        let source = "\
define count = 0
label start:
    while count < 3:
        $ replay_end()
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "let count = 0\nlabel start:\n    while count < 3:\n        pass\n"
        );
    }

    #[test]
    fn a_label_whose_body_is_entirely_dropped_gets_a_pass() {
        // A non-flat label (indented body) whose only statement is dropped:
        // the flat-region mechanism does not cover it, so the backfill does.
        let source = "\
label start:
    narrator \"x\"
label lonely:
    $ replay_end()
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "label start:\n    narrator \"x\"\nlabel lonely:\n    pass\n"
        );
    }

    #[test]
    fn nested_empty_bodies_backfill_at_their_own_depth() {
        // The outer `if` keeps its body (the inner `if`); only the inner,
        // empty `if` gets a `pass`, at the inner header's depth.
        let source = "\
define a = False
define b = False
label start:
    if a:
        if b:
            $ replay_end()
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "let a = false\nlet b = false\nlabel start:\n    if a:\n        if b:\n            pass\n"
        );
    }

    #[test]
    fn an_empty_menu_choice_body_gets_a_pass() {
        // The `$ replay_end()` call is unmappable (a `$` call drops), leaving
        // the choice body empty; Fabellum rejects an empty block, so the
        // backfill fills choice bodies too — the `menu` header itself still
        // expects choices, never a `pass`.
        let source = "\
label start:
    menu:
        \"Play\":
            $ replay_end()
        \"Quit\":
            return
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "label start:\n    menu:\n        \"Play\":\n            pass\n        \"Quit\":\n            return\n"
        );
    }

    #[test]
    fn multiline_dialogue_strings_join_into_one_line() {
        let result = imported("label start:\n    mei \"\"\"\n    Hello.\n    \"\"\"\n");
        assert_eq!(
            result.script,
            "label start:\n    mei \"\\n    Hello.\\n    \"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn translation_wrappers_are_dropped_from_defines() {
        let result = imported("define intro = _p(\"Hello.\")\ndefine x = _(\"World.\")\n");
        assert_eq!(
            result.script,
            "let intro = \"Hello.\"\nlet x = \"World.\"\n"
        );
        assert_eq!(result.warnings.len(), 2, "{:?}", result.warnings);
        assert!(
            result
                .warnings
                .iter()
                .all(|w| w.message.contains("wrapper")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_multiline_translation_define_maps_to_a_let_string() {
        let result = imported("define intro = _p(\"\"\"\nText.\n\"\"\")\n");
        assert_eq!(result.script, "let intro = \"\\nText.\\n\"\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    }

    #[test]
    fn call_screen_statements_are_skipped_with_a_warning() {
        let result = imported("label start:\n    call screen pong\n    narrator \"after\"\n");
        assert_eq!(result.script, "label start:\n    narrator \"after\"\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert_eq!(result.warnings[0].line, 2);
        assert!(
            result.warnings[0].message.contains("call screen"),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_multiline_call_screen_skips_until_its_parens_balance() {
        let result = imported(
            "label start:\n    call screen confirm(\n        \"Sure (really)?\",\n        )\n    narrator \"after\"\n",
        );
        assert_eq!(result.script, "label start:\n    narrator \"after\"\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    }

    #[test]
    fn a_call_screen_dialog_maps_to_a_menu_with_an_ok_choice() {
        // The modal message box every Ren'Py game shares: the message is the
        // menu caption, the OK button a choice whose `Return` action
        // continues the story (`pass`).
        let result = imported(
            "label start:\n    call screen dialog(\"Hello.\", ok_action=Return())\n    narrator \"after\"\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    menu:\n        \"Hello.\"\n        \"OK\":\n            pass\n    narrator \"after\"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_call_screen_confirm_maps_to_a_menu_with_yes_and_no_choices() {
        let result = imported(
            "label start:\n    call screen confirm(\"Sure?\", Return(True), Return(False))\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    menu:\n        \"Sure?\"\n        \"Yes\":\n            pass\n        \"No\":\n            pass\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_dialog_message_may_be_a_keyword_argument() {
        // `message=` names the text; a `Quit` action has no Fabellum
        // equivalent, so it drops with a warning and the choice continues.
        let result = imported(
            "label start:\n    call screen dialog(message=\"Bye.\", ok_action=Quit(confirm=False))\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    menu:\n        \"Bye.\"\n        \"OK\":\n            pass\n"
        );
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(
            result.warnings[0].message.contains("action dropped"),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_multiline_dialog_call_maps_once_its_parens_balance() {
        let result = imported(
            "label start:\n    call screen dialog(\"Hello, again.\",\n        [Hide(\"dialog\"), Return()])\n    narrator \"x\"\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    menu:\n        \"Hello, again.\"\n        \"OK\":\n            pass\n    narrator \"x\"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn an_empty_dialog_message_still_maps_to_a_menu() {
        let result =
            imported("label start:\n    call screen confirm(\"\", Return(True), Return(True))\n");
        assert_eq!(
            result.script,
            "label start:\n    menu:\n        \"\"\n        \"Yes\":\n            pass\n        \"No\":\n            pass\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_dialog_message_that_is_not_a_string_literal_is_skipped() {
        let result = imported(
            "label start:\n    call screen dialog(greeting, ok_action=Return())\n    narrator \"after\"\n",
        );
        assert_eq!(result.script, "label start:\n    narrator \"after\"\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(
            result.warnings[0].message.contains("string literal"),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_dialog_action_can_jump_to_a_label() {
        // A `Jump`/`Call` action is a transfer: the choice body becomes the
        // jump or call instead of `pass`.
        let result = imported(
            "label start:\n    call screen confirm(\"Go?\", Jump(\"next\"), Call(\"end\"))\nlabel next:\n    narrator \"n\"\nlabel end:\n    pass\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    menu:\n        \"Go?\"\n        \"Yes\":\n            jump next\n        \"No\":\n            call end\nlabel next:\n    narrator \"n\"\nlabel end:\n    pass\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn show_and_hide_screen_statements_are_skipped() {
        let result = imported(
            "label start:\n    show screen ctc()\n    hide screen ctc\n    narrator \"x\"\n",
        );
        assert_eq!(result.script, "label start:\n    narrator \"x\"\n");
        assert_eq!(result.warnings.len(), 2, "{:?}", result.warnings);
    }

    #[test]
    fn a_non_identifier_show_expression_is_dropped_with_a_warning() {
        // Ren'Py sprite expressions that are not plain names — a digit-leading
        // tag (`4p`, `4`), a string literal, or a dynamic expression — have no
        // Fabellum equivalent: the character maps, the expression is dropped.
        let result = imported("label start:\n    show sayori 4p\n    show sayori 4\n");
        assert_eq!(
            result.script,
            "label start:\n    show sayori\n    show sayori\n"
        );
        assert_eq!(result.warnings.len(), 2, "{:?}", result.warnings);
        assert!(
            result.warnings[0].message.contains("4p"),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_string_show_expression_is_dropped_with_a_warning() {
        let result = imported("label start:\n    show console_text \"_\"\n");
        assert_eq!(result.script, "label start:\n    show console_text\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(
            result.warnings[0].message.contains('"'),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn show_expression_is_skipped_with_a_warning() {
        let result = imported(
            "label start:\n    show expression (\"a\" + b) as x at y\n    narrator \"z\"\n",
        );
        assert_eq!(result.script, "label start:\n    narrator \"z\"\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(
            result.warnings[0].message.contains("expression"),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_repeated_transform_property_keeps_the_last_value() {
        // `on show:` / `on hide:` sub-blocks both set `alpha`; Fabellum
        // rejects a duplicated field (E0062), so the last value wins.
        let result = imported(
            "transform cgfade:\n    on show:\n        alpha 0.0\n    on hide:\n        alpha 1.0\n",
        );
        assert_eq!(result.script, "transform cgfade:\n    alpha 1\n");
    }

    #[test]
    fn a_call_from_tag_is_dropped_with_a_warning() {
        let result = imported(
            "label start:\n    call ask from _call_ask\n    narrator \"after\"\n\
             label ask:\n    pass\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    call ask\n    narrator \"after\"\nlabel ask:\n    pass\n"
        );
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(
            result.warnings[0].message.contains("from"),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_call_without_a_from_tag_maps_unchanged() {
        let result = imported("label start:\n    call ask\nlabel ask:\n    pass\n");
        assert_eq!(
            result.script,
            "label start:\n    call ask\nlabel ask:\n    pass\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_backslash_continued_if_maps_to_a_single_line() {
        let result = imported(
            "define a = False\ndefine b = False\n\
             label start:\n    if a and \\\n    b:\n        narrator \"x\"\n",
        );
        assert_eq!(
            result.script,
            "let a = false\nlet b = false\nlabel start:\n    if a and b:\n        narrator \"x\"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn pause_statements_pass_through() {
        let result = imported("label start:\n    pause\n    pause 2.5\n");
        assert_eq!(result.script, "label start:\n    pause\n    pause 2.5\n");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_hard_pause_loses_only_the_hard_modifier() {
        let result = imported("label start:\n    pause 5.0 hard\n");
        assert_eq!(result.script, "label start:\n    pause 5.0\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(
            result.warnings.iter().any(|w| w.message.contains("hard")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_while_without_a_condition_is_an_error() {
        let errors = import("label start:\n    while\n").expect_err("fails");
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].line, 2);
        assert!(errors[0].message.contains("while"), "{}", errors[0]);
    }

    #[test]
    fn voice_statements_pass_through() {
        let result = imported("label start:\n    voice \"hello.ogg\"\n");
        assert_eq!(result.script, "label start:\n    voice \"hello.ogg\"\n");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_voice_without_a_path_is_an_error() {
        let errors = import("label start:\n    voice\n").expect_err("fails");
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].line, 2);
        assert!(errors[0].message.contains("voice"), "{}", errors[0]);
    }

    #[test]
    fn dialogue_with_an_expression_shows_the_sprite() {
        let result = imported("label start:\n    mei happy \"Hi.\"\n");
        assert_eq!(
            result.script,
            "label start:\n    show mei happy\n    mei \"Hi.\"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_speaker_at_attribute_shows_the_sprite_with_the_attribute() {
        // Ren'Py's `speaker @ attribute "text"` syntax: `@` separates the
        // speaker from the sprite attribute; Fabellum `show` takes the
        // attribute directly (spec §4.3a).
        let result = imported("label start:\n    annika @ laugh \"Hi.\"\n");
        assert_eq!(
            result.script,
            "label start:\n    show annika laugh\n    annika \"Hi.\"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_speaker_at_without_an_attribute_says_without_a_show() {
        let result = imported("label start:\n    annika @ \"Hi.\"\n");
        assert_eq!(result.script, "label start:\n    annika \"Hi.\"\n");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_speaker_at_with_several_attributes_keeps_the_first() {
        let result = imported("label start:\n    annika @ laugh serious \"Hi.\"\n");
        assert_eq!(
            result.script,
            "label start:\n    show annika laugh\n    annika \"Hi.\"\n"
        );
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("attributes")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_digit_leading_dialogue_attribute_is_dropped_with_a_warning() {
        // DDLC writes `s 4p "text"`: the attribute `4p` starts with a digit,
        // which the Fabellum lexer cannot read as a sprite name. The dialogue
        // handler must not emit `show s 4p` (it would not compile); instead
        // the attribute is dropped and the sprite is shown without it.
        let result = imported("label start:\n    s 4p \"Haaahhh...\"\n");
        assert_eq!(
            result.script,
            "label start:\n    show s\n    s \"Haaahhh...\"\n"
        );
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(
            result.warnings[0].message.contains("4p"),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn markup_tags_pass_verbatim_into_strings() {
        // Ren'Py markup (`{b}`, `{color=…}`, …) has no Fabellum Script
        // equivalent yet — rendering it is a separate engine feature — so
        // the tags pass through into the fbl string verbatim.
        let result = imported("label start:\n    narrator \"Hi {b}there{/b}.\"\n");
        assert_eq!(
            result.script,
            "label start:\n    narrator \"Hi {b}there{/b}.\"\n"
        );
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.line == 2 && w.message.contains("markup"))
        );
    }

    #[test]
    fn project_config_is_skipped_with_warnings() {
        let source = "\
define e = Character(\"Eileen\")
image bg street = \"bg.png\"
transform blink:
    alpha 0.5
init python:
    trust = 0
label start:
    e \"Hello.\"
";
        let result = imported(source);
        // The `transform` block maps (alpha is a supported property) and is
        // hoisted together with the image definitions.
        assert_eq!(
            result.script,
            "image street = \"bg.png\"\ntransform blink:\n    alpha 0.5\n\
             label start:\n    e \"Hello.\"\n"
        );
        let messages: Vec<&str> = result
            .warnings
            .iter()
            .map(|warning| warning.message.as_str())
            .collect();
        assert!(
            messages.iter().any(|m| m.contains("Character")),
            "{messages:?}"
        );
        assert!(
            messages.iter().any(|m| m.contains("python")),
            "{messages:?}"
        );
    }

    #[test]
    fn translate_string_blocks_map_to_hoisted_tables() {
        let source = "\
label start:
    mei \"Hello.\"
translate english strings:
    # game/script.rpy:3
    old \"Hello.\"
    new \"Privet.\"
    old \"Bye.\"
    new \"Poka.\"
";
        let result = imported(source);
        // The `old`/`new` pairs become a `table` block hoisted to the top;
        // the comment inside the block is ignored.
        assert_eq!(
            result.script,
            "table english:\n    \"Hello.\" = \"Privet.\"\n    \"Bye.\" = \"Poka.\"\n\
             label start:\n    mei \"Hello.\"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn translate_blocks_merge_per_language_keeping_the_last_pair() {
        let source = "\
translate english strings:
    old \"Hi.\"
    new \"Hello.\"
label start:
    narrator \"x\"
translate russian strings:
    old \"Hi.\"
    new \"Привет.\"
translate english strings:
    old \"Hi.\"
    new \"Salut.\"
    old \"Bye.\"
    new \"Пока.\"
";
        let result = imported(source);
        // Blocks of the same language merge into one table; a repeated key
        // keeps the last value at the first position (Fabellum rejects
        // duplicate keys).
        assert_eq!(
            result.script,
            "table english:\n    \"Hi.\" = \"Salut.\"\n    \"Bye.\" = \"Пока.\"\n\
             table russian:\n    \"Hi.\" = \"Привет.\"\n\
             label start:\n    narrator \"x\"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn translate_blocks_with_statement_bodies_are_skipped() {
        let source = "\
translate english start_1b5d8b8d:
    \"Hi there.\"
label start:
    narrator \"x\"
";
        let result = imported(source);
        // A block whose body is statement lines has no Fabellum equivalent:
        // the table needs the original strings, which the block drops.
        assert_eq!(result.script, "label start:\n    narrator \"x\"\n");
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("translate")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn translate_python_blocks_are_skipped() {
        let source = "\
translate simplified_chinese python:
    trust = 0
label start:
    narrator \"x\"
";
        let result = imported(source);
        assert_eq!(result.script, "label start:\n    narrator \"x\"\n");
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("translate")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn language_statements_map_to_quoted_names() {
        let result = imported("label start:\n    language russian\n    narrator \"x\"\n");
        assert_eq!(
            result.script,
            "label start:\n    language \"russian\"\n    narrator \"x\"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_dynamic_language_expression_is_skipped() {
        let result = imported("label start:\n    language gui.language\n    narrator \"x\"\n");
        assert_eq!(result.script, "label start:\n    narrator \"x\"\n");
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("language")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn transform_blocks_are_mapped_and_hoisted() {
        let result = imported(
            "label start:\n    show mei happy at center\n\
             transform center:\n    xalign 0.5\n    yalign 1.0\n",
        );
        assert_eq!(
            result.script,
            // `1.0` normalizes to `1` through f64's Display; Fabellum
            // lexes it back to the same value.
            "transform center:\n    xalign 0.5\n    yalign 1\n\
             label start:\n    show mei happy at center\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_multi_property_transform_line_is_expanded() {
        // Ren'Py packs several properties onto one line; Fabellum Script
        // takes one per line, so the importer expands the list.
        let result = imported(
            "transform twoleft:\n    xpos 0.3 xanchor 0.5 ypos 1.0 yanchor 1.0\n\
             label start:\n    show mei at twoleft\n",
        );
        assert_eq!(
            result.script,
            "transform twoleft:\n    xpos 0.3\n    xanchor 0.5\n    ypos 1\n    yanchor 1\n\
             label start:\n    show mei at twoleft\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn an_expression_transform_value_is_skipped() {
        // An expression is not a clean property list, so the whole line is
        // skipped — never partially emitted as a wrong value.
        let result = imported("transform t:\n    xpos 0.5 + 0.1\n    zoom 2\n");
        assert_eq!(result.script, "transform t:\n    zoom 2\n");
        assert!(
            result.warnings.iter().any(|w| w.message.contains("xpos")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn unsupported_transform_properties_are_skipped() {
        let result = imported(
            "transform fancy:\n    pos (0.5, 1.0)\n    xalign 0.5\n\
             label start:\n    show mei at fancy\n",
        );
        assert_eq!(
            result.script,
            "transform fancy:\n    xalign 0.5\nlabel start:\n    show mei at fancy\n"
        );
        assert!(
            result.warnings.iter().any(|w| w.message.contains("pos")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_non_numeric_transform_value_is_skipped() {
        let result = imported("transform t:\n    xalign left\n    zoom 2\n");
        assert_eq!(result.script, "transform t:\n    zoom 2\n");
        assert!(
            result.warnings.iter().any(|w| w.message.contains("xalign")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_transform_without_supported_properties_is_skipped() {
        let result = imported(
            "transform animated:\n    linear 1.0 xalign 0.8\n\
             label start:\n    show mei at animated\n",
        );
        // The block emits nothing, so `at animated` must not reference it.
        assert_eq!(result.script, "label start:\n    show mei\n");
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("animated")),
            "{:?}",
            result.warnings
        );
        assert!(
            result.warnings.iter().any(|w| w.message.contains("show")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn renpy_builtin_placements_are_hoisted_as_transforms() {
        let result = imported("label start:\n    show mei at left\n    show mei at Move(1, 2)\n");
        assert_eq!(
            result.script,
            "transform left:\n    xalign 0\n    yalign 0.5\n\
             label start:\n    show mei at left\n    show mei at Move(1, 2)\n"
        );
        // A parameterized placement passes through as one opaque string;
        // the builtin name is hoisted. Neither produces a warning.
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_builtin_placement_is_hoisted_once() {
        let result = imported(
            "label start:\n    show mei at left\n    show mei happy at left\n    show mei at right\n",
        );
        assert_eq!(
            result.script,
            "transform left:\n    xalign 0\n    yalign 0.5\n\
             transform right:\n    xalign 1\n    yalign 0.5\n\
             label start:\n    show mei at left\n    show mei happy at left\n    show mei at right\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_user_transform_with_a_builtin_name_wins() {
        let result =
            imported("transform left:\n    xalign 0.25\nlabel start:\n    show mei at left\n");
        assert_eq!(
            result.script,
            "transform left:\n    xalign 0.25\nlabel start:\n    show mei at left\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn every_builtin_placement_maps_to_its_renpy_position() {
        let result = imported(
            "label start:\n    show a at topleft\n    show b at topright\n\
             show c at bottomleft\n    show d at bottomright\n\
             show e at center\n    show f at truecenter\n    show g at right\n",
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        assert_eq!(
            result.script,
            "transform topleft:\n    xalign 0\n    yalign 0\n\
             transform topright:\n    xalign 1\n    yalign 0\n\
             transform bottomleft:\n    xalign 0\n    yalign 1\n\
             transform bottomright:\n    xalign 1\n    yalign 1\n\
             transform center:\n    xalign 0.5\n    yalign 0.5\n\
             transform truecenter:\n    xalign 0.5\n    yalign 0.5\n\
             transform right:\n    xalign 1\n    yalign 0.5\n\
             label start:\n    show a at topleft\n    show b at topright zorder 8\n\
             show c at bottomleft zorder 16\n    show d at bottomright zorder 24\n\
             show e at center zorder 32\n    show f at truecenter zorder 40\n    show g at right zorder 48\n"
        );
    }

    #[test]
    fn a_builtin_placement_on_scene_is_hoisted() {
        let result = imported("label start:\n    scene street at left with dissolve\n");
        assert_eq!(
            result.script,
            "transform left:\n    xalign 0\n    yalign 0.5\n\
             label start:\n    scene street at left with dissolve\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_parameterized_scene_placement_passes_through() {
        // Ren'Py games place scenes with parameterized transforms
        // (`scene bg sky at Fullpan(15.0)`); the call has no static
        // equivalent, so it is kept as one opaque string — the runtime
        // shows the scene at its default placement.
        let result = imported("label start:\n    scene bg sky at Fullpan(15.0) with dissolve\n");
        assert_eq!(
            result.script,
            "label start:\n    scene sky at Fullpan(15.0) with dissolve\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_multi_word_parameterized_placement_is_captured_whole() {
        // The argument list may contain spaces; the whole call is one
        // placement, not a dropped extra.
        let result = imported("label start:\n    show ev rin at n(20.0, dir=\"up\")\n");
        assert_eq!(
            result.script,
            "label start:\n    show ev rin at n(20.0, dir=\"up\")\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn words_after_a_parameterized_placement_are_dropped_extras() {
        let result = imported("label start:\n    show mei at n(20.0) wiggle wiggle\n");
        assert_eq!(result.script, "label start:\n    show mei at n(20.0)\n");
        assert!(
            result.warnings[0]
                .message
                .contains("extra `show` details dropped"),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_dynamic_scene_placement_is_dropped_with_a_warning() {
        // `at foo[1]` computes the placement at runtime; Fabellum Script
        // carries names only, so the clause is dropped — emitting it would
        // produce output the compiler rejects.
        let result = imported("label start:\n    scene sky at foo[1]\n");
        assert_eq!(result.script, "label start:\n    scene sky\n");
        assert!(
            result.warnings[0].message.contains("`at` dropped"),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn flat_label_bodies_move_under_their_label() {
        // A flat Ren'Py script (Katawa Shoujo style): labels are markers
        // with empty blocks and the statements fall through in file order.
        // Fabellum requires every label body to be a non-empty indented
        // block (spec §4.1), so the importer synthesizes the structure.
        let result = imported("label a:\nscene black\nlabel b:\nscene white\n");
        assert_eq!(
            result.script,
            "label a:\n    scene black\nlabel b:\n    scene white\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn an_indented_label_body_is_left_alone() {
        let result = imported("label a:\n    scene black\nlabel b:\n    scene white\n");
        assert_eq!(
            result.script,
            "label a:\n    scene black\nlabel b:\n    scene white\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_menu_inside_a_flat_label_body_shifts_uniformly() {
        let result =
            imported("label a:\nmenu:\n    \"Go.\":\n        jump b\nlabel b:\nscene black\n");
        assert_eq!(
            result.script,
            "label a:\n    menu:\n        \"Go.\":\n            jump b\n\
             label b:\n    scene black\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn an_empty_flat_label_jumps_to_the_next_label() {
        // Two labels back to back: Ren'Py falls through the empty marker
        // into the next label's statements; `jump` is the exact equivalent.
        let result = imported("label a:\nlabel b:\nscene x\n");
        assert_eq!(
            result.script,
            "label a:\n    jump b\nlabel b:\n    scene x\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_flat_label_at_end_of_input_gets_a_pass_body() {
        let result = imported("label a:\nscene x\nlabel b:\n");
        assert_eq!(result.script, "label a:\n    scene x\nlabel b:\n    pass\n");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn statements_before_the_first_label_stay_at_the_top_level() {
        let result = imported("scene black\nlabel a:\nscene white\n");
        assert_eq!(result.script, "scene black\nlabel a:\n    scene white\n");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_transform_inside_init_is_hoisted() {
        let result = imported(
            "init:\n    transform center:\n        xalign 0.5\n\
             label start:\n    show mei at center\n",
        );
        assert_eq!(
            result.script,
            "transform center:\n    xalign 0.5\nlabel start:\n    show mei at center\n"
        );
        assert!(
            !result
                .warnings
                .iter()
                .any(|w| w.message.contains("transform")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_malformed_transform_header_skips_its_block() {
        let result = imported("transform 123:\n    xalign 0.5\nlabel start:\n    narrator \"x\"\n");
        assert_eq!(result.script, "label start:\n    narrator \"x\"\n");
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("transform")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn image_paths_escape_unknown_sequences_once() {
        let result = imported(
            r#"image street = "bg\q.png"
image hero happy = 'арт\\new\q.png'
image room = "art/\u0434\x22.png"
"#,
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        assert_eq!(
            result.script,
            r#"image street = "bg\\q.png"
image hero happy = 'арт\\new\\q.png'
image room = "art/д\".png"
"#
        );
    }

    #[test]
    fn image_definitions_are_hoisted_to_the_top() {
        let source = "\
label start:
    image bg street = \"art/street.png\"
    scene bg street
    image eileen happy = \"art/happy.png\"
    show eileen happy
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "\
image street = \"art/street.png\"
image eileen happy = \"art/happy.png\"
label start:
    scene street
    show eileen happy
"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn hyphenated_display_names_become_underscore_identifiers() {
        // DDLC's ch30 uses glitch-style image tags with hyphens
        // (`splash-glitch2`). Hyphens are not identifier characters in
        // Fabellum, so the definition and every reference map to the
        // underscore name, keeping the lookup keys matching.
        let source = "\
image splash-glitch2 = \"art/splash.png\"
label start:
    scene splash-glitch2
    show splash-glitch2 with Dissolve(0.5)
    hide splash-glitch2
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "\
image splash_glitch2 = \"art/splash.png\"
label start:
    scene splash_glitch2
    show splash_glitch2 with Dissolve(0.5)
    hide splash_glitch2
"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn image_inside_an_init_block_is_mapped() {
        let source = "\
init:
    image street = \"art/street.png\"
label start:
    scene street
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "image street = \"art/street.png\"\nlabel start:\n    scene street\n"
        );
    }

    #[test]
    fn a_define_inside_init_is_hoisted_to_the_top() {
        let result = imported(
            "init:\n    define trust = 0\nlabel start:\n    $ trust += 1\n    narrator \"x\"\n",
        );
        // The definition maps like a top-level one and is hoisted: Fabellum
        // has no init phase, and a top-level `let` runs once at startup.
        assert_eq!(
            result.script,
            "let trust = 0\nlabel start:\n    trust = trust + 1\n    narrator \"x\"\n"
        );
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(
            result.warnings[0].message.contains("init"),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_default_inside_init_is_hoisted_to_the_top() {
        let result =
            imported("init -1:\n    default quick = True\nlabel start:\n    narrator \"x\"\n");
        assert_eq!(
            result.script,
            "let quick = true\nlabel start:\n    narrator \"x\"\n"
        );
    }

    #[test]
    fn a_define_inside_init_after_a_label_is_still_hoisted() {
        let result = imported("label start:\n    narrator \"x\"\ninit:\n    define a = 1\n");
        assert_eq!(
            result.script,
            "let a = 1\nlabel start:\n    narrator \"x\"\n"
        );
    }

    #[test]
    fn an_init_screen_block_reports_as_screen() {
        let result = imported(
            "init -501 screen menu():\n    add \"bg.png\"\nlabel start:\n    narrator \"x\"\n",
        );
        assert_eq!(result.script, "label start:\n    narrator \"x\"\n");
        assert!(
            result.warnings.iter().any(|w| w.message.contains("screen")),
            "{:?}",
            result.warnings
        );
        assert!(
            !result.warnings.iter().any(|w| w.message.contains("init")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn an_init_style_block_reports_as_style() {
        let result =
            imported("init -1 style foo:\n    xalign 0.5\nlabel start:\n    narrator \"x\"\n");
        assert_eq!(result.script, "label start:\n    narrator \"x\"\n");
        assert!(
            result.warnings.iter().any(|w| w.message.contains("style")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn an_init_offset_is_skipped_quietly() {
        let result = imported("init offset = 10\nlabel start:\n    narrator \"x\"\n");
        assert_eq!(result.script, "label start:\n    narrator \"x\"\n");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn image_with_a_non_string_value_is_skipped() {
        let source = "image bg menu = Composite((200, 200), im.FactorScale(\"btn.png\", 0.5))\n\
label start:\n    narrator \"x\"\n";
        let result = imported(source);
        assert_eq!(result.script, "label start:\n    narrator \"x\"\n");
        assert!(
            result.warnings.iter().any(|w| w.message.contains("image")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_broken_image_line_is_skipped_with_a_warning() {
        let result = imported("image bg street\nlabel start:\n    narrator \"x\"\n");
        assert_eq!(result.script, "label start:\n    narrator \"x\"\n");
        assert!(
            result.warnings.iter().any(|w| w.message.contains("image")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn an_image_with_a_digit_leading_name_is_skipped() {
        // Fabellum's lexer cannot lex a name word that starts with a digit
        // (`4p`), so such an image definition is skipped rather than emitted
        // verbatim as output that would not compile.
        let result =
            imported("image sayori 4p = \"art/4p.png\"\nlabel start:\n    narrator \"x\"\n");
        assert_eq!(result.script, "label start:\n    narrator \"x\"\n");
        assert!(
            result.warnings.iter().any(|w| w.message.contains("image")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn composite_images_map_warning_free() {
        let result = imported(
            "image hero idle = Composite((180, 380), (0, 0), \"red.png\", (60, 140), \"badge.png\")\n\
label start:\n    show hero idle\n",
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        assert_eq!(
            result.script,
            "image hero idle = Composite((180, 380), (0, 0), \"red.png\", (60, 140), \"badge.png\")\n\
label start:\n    show hero idle\n"
        );
    }

    #[test]
    fn composite_layers_map_transform_scale_and_nesting() {
        // Ren'Py layers keep their optional positions (a bare layer defaults
        // to the canvas origin), `im.Scale` loses its `im.` prefix (Fabellum
        // has no module syntax), and nested composites recurse.
        let result = imported(
            "image art = Composite((200, 200), Transform(\"a.png\", alpha=0.5), (10, 20), im.Scale(\"b.png\", 30, 40), (5, 5), Composite((20, 20), \"c.png\"))\n\
label start:\n    narrator \"x\"\n",
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        assert_eq!(
            result.script,
            "image art = Composite((200, 200), (0, 0), Transform(\"a.png\", alpha=0.5), (10, 20), Scale(\"b.png\", 30, 40), (5, 5), Composite((20, 20), (0, 0), \"c.png\"))\n\
label start:\n    narrator \"x\"\n"
        );
    }

    #[test]
    fn invalid_composites_are_skipped_with_a_composite_warning() {
        for value in [
            "Composite((0, 10), (0, 0), \"red.png\")",
            "Composite((1, -1), (0, 0), \"red.png\")",
            "Composite((100, 100), (0, 0))",
            "Composite((10, 10), (0,), \"a.png\")",
            "Composite((999999999999999999999, 100), (0, 0), \"a.png\")",
            "Composite((10, 10), im.FactorScale(\"b.png\", 0.5))",
            "Composite(10, 10, \"a.png\")",
            "Composite((10, 10), \"a.png\") junk",
        ] {
            let source = format!("image broken = {value}\nlabel start:\n    narrator \"x\"\n");
            let result = imported(&source);
            assert_eq!(
                result.script, "label start:\n    narrator \"x\"\n",
                "{value}"
            );
            assert!(
                result
                    .warnings
                    .iter()
                    .any(|w| w.message.contains("Composite") && w.message.contains("image")),
                "{value}: {:?}",
                result.warnings
            );
        }
    }

    #[test]
    fn default_and_define_become_top_level_let() {
        let source = "\
default trust = 0
define MAX_LIVES = 3
label start:
    if trust < MAX_LIVES:
        narrator \"You have lives left.\"
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "\
let trust = 0
let MAX_LIVES = 3
label start:
    if trust < MAX_LIVES:
        narrator \"You have lives left.\"
"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn declared_default_makes_later_dollar_assignments_plain() {
        let source = "\
default trust = 0
label start:
    $ trust = 5
    $ trust += 1
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "\
let trust = 0
label start:
    trust = 5
    trust = trust + 1
"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn unknown_statements_are_errors_with_line_numbers() {
        let errors = import("label start:\n    whee\n").expect_err("fails");
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].line, 2);
        assert!(errors[0].message.contains("whee"), "{}", errors[0]);
    }

    #[test]
    fn window_statements_map_to_visibility_toggles() {
        let result = imported("label start:\n    window hide\n    mei \"Hi.\"\n");
        assert_eq!(
            result.script,
            "label start:\n    window hide\n    mei \"Hi.\"\n"
        );
        assert!(
            !result.warnings.iter().any(|w| w.message.contains("window")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn window_hide_drops_a_transition_argument() {
        // `window hide None` / `window hide dissolve`: the transition is
        // accepted and dropped; the statement stays a plain visibility toggle.
        let result = imported("label start:\n    window hide None\n    mei \"Hi.\"\n");
        assert_eq!(
            result.script,
            "label start:\n    window hide\n    mei \"Hi.\"\n"
        );
        assert!(
            result.warnings.iter().any(|w| w.message.contains("window")),
            "{:?}",
            result.warnings
        );
        let result = imported("label start:\n    window show\n");
        assert_eq!(result.script, "label start:\n    window show\n");
    }

    #[test]
    fn window_rejects_other_keywords() {
        // `window auto` is not a visibility toggle: it is dropped (the batch
        // falls back to a no-op `pass`) with a warning, not mapped.
        let result = imported("label start:\n    window auto\n");
        assert!(
            result.warnings.iter().any(|w| w.message.contains("window")),
            "{:?}",
            result.warnings
        );
        assert!(!result.script.contains("window auto"), "{}", result.script);
    }

    #[test]
    fn keyword_argument_continuations_do_not_panic() {
        // A continuation of a multi-line `call screen ...` starts with a
        // keyword argument whose first token runs past the opening quote.
        // The speaker/attribute split must not slice by token length.
        let result = imported("label start:\n    yes_action=ShowMenu('save')\n");
        // The dropped body leaves the label empty; backfill makes it valid.
        assert_eq!(result.script, "label start:\n    pass\n");
        assert!(!result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn python_control_flow_blocks_are_skipped() {
        let source = "\
label start:
    for song in songs:
        play music song
    mei \"After the loop.\"
";
        let result = imported(source);
        // The `for` header and its whole body degrade; the dialogue after it
        // still maps.
        assert_eq!(result.script, "label start:\n    mei \"After the loop.\"\n");
        assert!(
            result.warnings.iter().any(|w| w.message.contains("for")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn menu_choice_conditions_are_kept_and_undeclared_reads_become_phantoms() {
        let result = imported(
            "label start:\n    menu:\n        \"Go\" if trust > 1:\n            jump go\n\
             label go:\n    pass\n",
        );
        // A Fabellum condition is kept (spec §4.5); `trust` is read by the
        // condition but never introduced, so it is hoisted as a phantom
        // `let` with a warning.
        assert_eq!(
            result.script,
            "let trust = 0\nlabel start:\n    menu:\n        \"Go\" if trust > 1:\n            jump go\nlabel go:\n    pass\n"
        );
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("never introduced")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_labeled_menu_keeps_its_label() {
        let result =
            imported("label start:\n    menu again:\n        \"go\":\n            jump again\n");
        assert_eq!(
            result.script,
            "label start:\n    menu again:\n        \"go\":\n            jump again\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_say_menuitem_passes_through_unchanged() {
        let result = imported(
            "label start:\n    menu:\n        mei \"Again?\"\n        \"go\":\n            pass\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    menu:\n        mei \"Again?\"\n        \"go\":\n            pass\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_menu_set_line_is_skipped_with_a_warning() {
        let result = imported(
            "label start:\n    menu:\n        set x = 1\n        \"go\":\n            pass\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    menu:\n        \"go\":\n            pass\n"
        );
        assert!(
            result.warnings.iter().any(|w| w.message.contains("`set`")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_menu_caption_is_mapped() {
        // A bare string inside a menu is the caption (spec §4.5): it maps
        // straight through, like any other menu statement.
        let result = imported(
            "label start:\n    menu:\n        \"Pick one.\"\n        \"go\":\n            pass\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    menu:\n        \"Pick one.\"\n        \"go\":\n            pass\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn an_extra_menu_caption_is_dropped_with_a_warning() {
        // A menu carries at most one caption, like the say menuitem.
        let result = imported(
            "label start:\n    menu:\n        \"One.\"\n        \"Two.\"\n        \"go\":\n            pass\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    menu:\n        \"One.\"\n        \"go\":\n            pass\n"
        );
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("caption")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_bare_string_inside_a_choice_body_is_narration() {
        // AUD-07: a bare string deeper than the menu's child level sits in
        // a choice body — it is narration there, not a second caption.
        let result = imported(
            "label start:\n    menu:\n        \"Pick one.\"\n        \"go\":\n            \"Inside the choice.\"\n            pass\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    menu:\n        \"Pick one.\"\n        \"go\":\n            narrator \"Inside the choice.\"\n            pass\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn several_bare_strings_in_one_choice_body_are_all_narration() {
        // The learntocoderpg shape: a dialogue caption (so the menu never
        // took a caption), then a choice body with two bare strings — both
        // are narration, neither is a caption.
        let result = imported(
            "label start:\n    menu:\n        e \"How did you hear?\"\n        \"Email\":\n            \"First.\"\n            \"Second.\"\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    menu:\n        e \"How did you hear?\"\n        \"Email\":\n            narrator \"First.\"\n            narrator \"Second.\"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_nested_menu_tells_captions_from_choice_narration() {
        // Depth is tracked per menu: the inner caption stays a caption, and
        // the string inside the inner choice body is narration.
        let result = imported(
            "label start:\n    menu:\n        \"Outer.\"\n        \"go\":\n            menu:\n                \"Inner.\"\n                \"yes\":\n                    \"Inner narration.\"\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    menu:\n        \"Outer.\"\n        \"go\":\n            menu:\n                \"Inner.\"\n                \"yes\":\n                    narrator \"Inner narration.\"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn stop_sound_survives_unsupported_audio_extras() {
        let result = imported(
            "label start:\n    play music \"a.ogg\" volume 1\n    stop sound fadeout 0.5\n    stop sound\n    queue music \"b.ogg\"\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    music \"a.ogg\"\n    sound stop fadeout 0.5\n    sound stop\n"
        );
        assert_eq!(result.warnings.len(), 2, "{:?}", result.warnings);
    }

    #[test]
    fn hide_keeps_its_inline_transition() {
        let result = imported("label start:\n    hide mei with dissolve\n");
        assert_eq!(result.script, "label start:\n    hide mei with dissolve\n");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn hide_keeps_reporting_other_extras() {
        let result = imported("label start:\n    hide mei with dissolve behind\n");
        assert_eq!(result.script, "label start:\n    hide mei with dissolve\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(
            result.warnings[0].message.contains("extra"),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn show_keeps_its_inline_transition() {
        let result = imported("label start:\n    show mei happy with dissolve\n");
        assert_eq!(
            result.script,
            "label start:\n    show mei happy with dissolve\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn an_inline_transition_with_arguments_is_kept_whole() {
        let result =
            imported("label start:\n    show mei with Fade(0.5, 0.2, 3.0, color=\"#fff\")\n");
        assert_eq!(
            result.script,
            "label start:\n    show mei with Fade(0.5, 0.2, 3.0, color=\"#fff\")\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_standalone_with_after_show_appends_to_the_show() {
        let result = imported("label start:\n    show mei\n    with dissolve\n");
        assert_eq!(result.script, "label start:\n    show mei with dissolve\n");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_standalone_with_after_scene_appends_to_the_scene() {
        let result = imported("label start:\n    scene bg street\n    with dissolve\n");
        assert_eq!(
            result.script,
            "label start:\n    scene street with dissolve\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_standalone_with_after_hide_appends_to_the_hide() {
        let result = imported("label start:\n    show mei\n    hide mei\n    with charaexit\n");
        assert_eq!(
            result.script,
            "label start:\n    show mei\n    hide mei with charaexit\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_standalone_with_attaches_to_the_last_display() {
        let result = imported("label start:\n    show mei\n    show kenji\n    with dissolve\n");
        assert_eq!(
            result.script,
            "label start:\n    show mei\n    show kenji zorder 8 with dissolve\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_standalone_with_after_dialogue_is_dropped() {
        // Ren'Py's standalone `with` after a say line is a visual no-op:
        // the dialogue line already ended the batch of animated changes.
        let result =
            imported("label start:\n    scene bg street\n    mei \"Hi.\"\n    with dissolve\n");
        assert_eq!(
            result.script,
            "label start:\n    scene street\n    mei \"Hi.\"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn with_none_after_a_display_is_dropped() {
        // Ren'Py's `with None` is an instant switch: there is no transition
        // to carry onto the display statement.
        let result = imported("label start:\n    show mei\n    with None\n");
        assert_eq!(result.script, "label start:\n    show mei\n");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_second_standalone_with_is_dropped() {
        let result = imported("label start:\n    show mei\n    with dissolve\n    with fade\n");
        assert_eq!(result.script, "label start:\n    show mei with dissolve\n");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_standalone_with_with_arguments_is_kept_whole() {
        let result = imported("label start:\n    show mei\n    with Pause(1.5)\n");
        assert_eq!(
            result.script,
            "label start:\n    show mei with Pause(1.5)\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_standalone_with_without_a_transition_is_an_error() {
        let result = import("label start:\n    with\n");
        assert!(result.is_err());
        let errors = result.unwrap_err();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].message.contains("transition"), "{errors:?}");
    }

    #[test]
    fn a_dynamic_standalone_with_is_dropped_with_a_warning() {
        // `with config.game_main_transition` names a transition computed at
        // runtime; Fabellum transitions are static names, so the display
        // change happens instantly instead. The batch was still consumed, so
        // a later `with` stays a no-op.
        let result = imported(
            "label start:\n    scene black\n    with config.game_main_transition\n    with dissolve\n",
        );
        assert_eq!(result.script, "label start:\n    scene black\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(result.warnings[0].message.contains("dynamic"));
    }

    #[test]
    fn a_label_between_a_display_and_its_with_keeps_the_pair() {
        // Labels, jumps, and assignments do not end the animated batch.
        let result = imported(
            "label start:\n    $ trust = 0\n    show mei\n    label later:\n    with dissolve\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    let trust = 0\n    show mei with dissolve\n    label later:\n        pass\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_scene_with_none_maps_to_the_standard_name() {
        // Ren'Py's `with None` is an instant switch; Fabellum's standard
        // name is lowercase `none`, and the transition parser is
        // case-sensitive, so the name must be lowercased.
        let result = imported("label start:\n    scene black with None\n");
        assert_eq!(result.script, "label start:\n    scene black with none\n");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn tabs_become_spaces_and_comments_disappear() {
        let result = imported("label start:\n\t# a comment\n\tmei \"Hi.\"\n");
        assert_eq!(result.script, "label start:\n    mei \"Hi.\"\n");
    }

    #[test]
    fn the_first_dollar_assignment_declares_the_variable() {
        let result = imported("label start:\n    $ trust = 0\n    $ trust = 5\n    $ trust += 1\n");
        assert_eq!(
            result.script,
            "label start:\n    let trust = 0\n    trust = 5\n    trust = trust + 1\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn dollar_calls_and_undeclared_expressions_are_skipped_with_warnings() {
        let result = imported(
            "label start:\n    $ random()\n    $ score = base + 1\n    narrator \"done\"\n",
        );
        assert_eq!(result.script, "label start:\n    narrator \"done\"\n");
        assert_eq!(result.warnings.len(), 2, "{:?}", result.warnings);
        assert!(
            result.warnings.iter().all(|w| w.message.starts_with('`')),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn dollar_booleans_map_to_fbl_literals() {
        let result = imported(
            "label start:\n    $ flag = True\n    $ other = False\n    narrator \"done\"\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    let flag = true\n    let other = false\n    narrator \"done\"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn dollar_expressions_over_declared_variables_map() {
        let source = "\
default base = 1
label start:
    $ score = base + 1
    $ doubled = score * 2
    narrator \"done\"
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "\
let base = 1
label start:
    let score = base + 1
    let doubled = score * 2
    narrator \"done\"
"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn dollar_compound_operators_desugar_to_full_assignments() {
        let source = "\
default n = 0
label start:
    $ n += 1
    $ n -= 2
    $ n *= 3
    $ n /= 2
    narrator \"done\"
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "\
let n = 0
label start:
    n = n + 1
    n = n - 2
    n = n * 3
    n = n / 2
    narrator \"done\"
"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn dollar_compound_on_an_undeclared_variable_is_skipped() {
        let result = imported("label start:\n    $ n += 1\n    narrator \"done\"\n");
        assert_eq!(result.script, "label start:\n    narrator \"done\"\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    }

    #[test]
    fn dollar_dotted_names_are_skipped_with_a_warning() {
        let result =
            imported("label start:\n    $ persistent.seen = True\n    narrator \"done\"\n");
        assert_eq!(result.script, "label start:\n    narrator \"done\"\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    }

    #[test]
    fn dollar_list_values_are_skipped_with_a_warning() {
        let result = imported("label start:\n    $ items = [1, 2]\n    narrator \"done\"\n");
        assert_eq!(result.script, "label start:\n    narrator \"done\"\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    }

    #[test]
    fn dollar_boolean_and_parenthesized_expressions_map() {
        let source = "\
default ready = true
default power = 1
label start:
    $ go = ready and (power > 0)
    $ stop = not go
    narrator \"done\"
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "\
let ready = true
let power = 1
label start:
    let go = ready and (power > 0)
    let stop = not go
    narrator \"done\"
"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn dollar_booleans_inside_expressions_lowercase() {
        let source = "\
default ready = true
label start:
    $ go = ready and True
    narrator \"done\"
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "\
let ready = true
label start:
    let go = ready and true
    narrator \"done\"
"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_multiline_dollar_call_is_skipped_whole_with_a_warning() {
        let result = imported(
            "label start:\n    $ add_achievement(\n        name=\"x\",\n        )\n    \"done\"\n",
        );
        assert_eq!(result.script, "label start:\n    narrator \"done\"\n");
        assert!(
            result.warnings.iter().any(|w| w.message.contains("`$`")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn an_image_block_is_skipped_with_a_warning() {
        let result = imported(
            "label start:\n    image _finale:\n        \"_finaleimage\"\n        yalign 0.3\n        repeat\n    \"done\"\n",
        );
        assert_eq!(result.script, "label start:\n    narrator \"done\"\n");
        assert!(
            result.warnings.iter().any(|w| w.message.contains("image")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_define_with_a_non_literal_value_is_skipped_with_a_warning() {
        let source = "\
define items = [1, 2, 3]
define called = some_fn(1, 2)
define nothing = None
label start:
    narrator \"done\"
";
        let result = imported(source);
        // A value Fabellum cannot put in a `let` is skipped with a warning:
        // emitting `let items = [1, 2, 3]` verbatim would not compile.
        assert_eq!(result.script, "label start:\n    narrator \"done\"\n");
        assert_eq!(result.warnings.len(), 3, "{:?}", result.warnings);
        assert!(
            result
                .warnings
                .iter()
                .all(|w| w.message.contains("literal")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn python_booleans_map_to_fbl_literals() {
        let result = imported("define yes = True\ndefine no = False\n");
        assert_eq!(result.script, "let yes = true\nlet no = false\n");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn an_init_priority_is_dropped_from_defines_and_defaults() {
        let result = imported("define -2 text_size = 24\ndefault -1 quick_menu = True\n");
        assert_eq!(result.script, "let text_size = 24\nlet quick_menu = true\n");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_string_with_an_escape_fbl_does_not_know_is_skipped() {
        let result =
            imported("define greeting = \"tab\\qhere\"\nlabel start:\n    narrator \"done\"\n");
        assert_eq!(result.script, "label start:\n    narrator \"done\"\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(
            result.warnings[0].message.contains("literal"),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn known_string_escapes_pass_through() {
        let result = imported("define s = \"a\\nb\"\nlabel start:\n    narrator \"done\"\n");
        assert_eq!(
            result.script,
            "let s = \"a\\nb\"\nlabel start:\n    narrator \"done\"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn number_literals_pass_through_and_odd_ones_are_skipped() {
        let result = imported("define big = 1_000\ndefine frac = 1.5e3\ndefine odd = .5\n");
        assert_eq!(result.script, "let big = 1_000\nlet frac = 1.5e3\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    }

    #[test]
    fn a_multiline_default_expression_is_skipped_with_a_warning() {
        let result =
            imported("default scores = {\n    \"a\": (0, 0)\n}\nlabel start:\n    \"done\"\n");
        assert_eq!(result.script, "label start:\n    narrator \"done\"\n");
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("`default`")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_show_block_is_skipped_with_a_warning() {
        let result = imported(
            "label start:\n    show eileen happy:\n        alpha 0\n        linear 1.0 alpha 1\n        repeat\n    show eileen sad\n    \"done\"\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    show eileen sad\n    narrator \"done\"\n"
        );
        assert!(
            result.warnings.iter().any(|w| w.message.contains("show")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_parallel_block_is_skipped_with_a_warning() {
        let result = imported(
            "label start:\n    parallel:\n        alpha 0.2\n        linear 1.0 alpha 1\n    \"done\"\n",
        );
        assert_eq!(result.script, "label start:\n    narrator \"done\"\n");
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("parallel")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_dynamic_play_maps_as_a_computed_name() {
        let result = imported(
            "label start:\n    play music t6 fadeout 1\n    play sound click\n    \"done\"\n",
        );
        assert_eq!(
            result.script,
            "let click = \"\"\nlet t6 = \"\"\nlabel start:\n    music t6 fadeout 1\n    sound click\n    narrator \"done\"\n"
        );
        assert_eq!(
            result
                .warnings
                .iter()
                .filter(|w| w.message.contains("never introduced"))
                .count(),
            2,
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_call_with_arguments_maps_the_label_and_drops_them() {
        let result = imported(
            "label start:\n    call updateconsole (history)\n    \"done\"\n\
             label updateconsole:\n    pass\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    call updateconsole\n    narrator \"done\"\n\
             label updateconsole:\n    pass\n"
        );
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("arguments")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn label_parameters_and_call_arguments_map() {
        let result = imported(
            "label start:\n    call endgame(2.5)\n    \"done\"\n\
             label endgame(pause_length = 4.0):\n    pass\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    call endgame(2.5)\n    narrator \"done\"\n\
             label endgame(pause_length=4.0):\n    pass\n"
        );
        assert!(
            result
                .warnings
                .iter()
                .all(|w| !w.message.contains("dropped")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn python_booleans_in_parameters_and_arguments_map() {
        let result =
            imported("label start:\n    call poem(False)\nlabel poem(goto=False):\n    pass\n");
        assert_eq!(
            result.script,
            "label start:\n    call poem(false)\nlabel poem(goto=false):\n    pass\n"
        );
    }

    #[test]
    fn a_required_parameter_maps_when_the_call_passes_it() {
        let result =
            imported("label start:\n    call greet(\"mei\")\nlabel greet(name):\n    pass\n");
        assert_eq!(
            result.script,
            "label start:\n    call greet(\"mei\")\nlabel greet(name):\n    pass\n"
        );
    }

    #[test]
    fn an_unmappable_argument_drops_the_whole_parameter_list() {
        let result =
            imported("label start:\n    call greet(user_input)\nlabel greet(name):\n    pass\n");
        // A call that cannot carry its argument would leave the required
        // parameter unfilled, so the label drops its parameter list too.
        assert_eq!(
            result.script,
            "label start:\n    call greet\nlabel greet:\n    pass\n"
        );
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("dropped")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_mixed_type_argument_drops_the_parameter_list() {
        let result = imported(
            "label start:\n    call f(1)\n    call f(\"two\")\n\
             label f(value):\n    pass\n",
        );
        // The two calls disagree on the parameter's type; Fabellum's label
        // function takes one type, so neither the parameter nor the
        // arguments survive.
        assert_eq!(
            result.script,
            "label start:\n    call f\n    call f\nlabel f:\n    pass\n"
        );
    }

    #[test]
    fn a_parameter_name_is_not_fabricated_as_a_phantom_let() {
        let result = imported(
            "label start:\n    call tag(\"x\")\n\
             label tag(text = \"y\"):\n    if text:\n        \"tagged\"\n    pass\n",
        );
        // The parameter declares `text`; a phantom `let text = false` would
        // collide with it on type.
        assert!(!result.script.contains("let text"), "{}", result.script);
    }

    #[test]
    fn a_keyword_call_argument_carries_its_value_when_the_name_matches() {
        let result = imported(
            "label start:\n    call run(mode=\"fast\")\n\
             label run(mode=\"slow\"):\n    pass\n",
        );
        // Ren'Py keyword arguments bind by name; Fabellum calls are
        // positional, so a keyword whose name is the parameter at its
        // position carries its value.
        assert_eq!(
            result.script,
            "label start:\n    call run(\"fast\")\n\
             label run(mode=\"slow\"):\n    pass\n"
        );
        assert!(
            !result
                .warnings
                .iter()
                .any(|w| w.message.contains("arguments")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_keyword_call_argument_drops_when_the_name_mismatches() {
        let result = imported(
            "label start:\n    call run(mode=\"fast\")\n\
             label run(speed=\"slow\"):\n    pass\n",
        );
        // The keyword name is not the parameter at its position: the call
        // cannot carry it positionally, so the arguments drop and the
        // defaulted parameter list survives.
        assert_eq!(
            result.script,
            "label start:\n    call run\nlabel run(speed=\"slow\"):\n    pass\n"
        );
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("arguments")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_multiline_call_drops_arguments_and_skips_the_continuation() {
        let result = imported(
            "label start:\n    call run(1,\n        2)\n\
             label run(a=1, b=2):\n    pass\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    call run\nlabel run(a=1, b=2):\n    pass\n"
        );
    }

    #[test]
    fn a_jump_with_arguments_keeps_the_target_and_drops_them() {
        let result = imported("label start:\n    jump route(1)\nlabel route:\n    pass\n");
        // The transfer itself is the control flow that matters: it maps,
        // the arguments drop with a warning.
        assert_eq!(
            result.script,
            "label start:\n    jump route\nlabel route:\n    pass\n"
        );
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("arguments")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_dynamic_transfer_target_is_skipped_with_a_warning() {
        let result = imported(
            "label start:\n    jump expression persistent.autoload\n    call expression menu_choice\n    \"done\"\n",
        );
        assert_eq!(result.script, "label start:\n    narrator \"done\"\n");
        assert_eq!(
            result
                .warnings
                .iter()
                .filter(|w| w.message.contains("skipped"))
                .count(),
            2,
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_defaulted_parameter_list_maps_without_a_call() {
        let result = imported("label endgame(pause_length=4.0):\n    \"done\"\n");
        // A defaulted list needs no call site: Fabellum passes the default
        // at dispatch, and the default gives the parameter its type.
        assert_eq!(
            result.script,
            "label endgame(pause_length=4.0):\n    narrator \"done\"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_variable_pause_is_skipped_with_a_warning() {
        let result = imported("label start:\n    pause pause_length\n    \"done\"\n");
        assert_eq!(result.script, "label start:\n    narrator \"done\"\n");
        assert!(
            result.warnings.iter().any(|w| w.message.contains("pause")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_multiline_image_definition_is_skipped_with_a_warning() {
        let result = imported(
            "image y_kill = ConditionSwitch(\n    \"True\", \"images/a.png\",\n)\nlabel start:\n    \"done\"\n",
        );
        assert_eq!(result.script, "label start:\n    narrator \"done\"\n");
        assert!(
            result.warnings.iter().any(|w| w.message.contains("image")),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_multiline_dialogue_string_is_joined_with_a_space() {
        let result = imported(
            "label start:\n    \"We walked to school together and\n    I waited for her.\"\n    mei \"Hello\n    there\"\n    \"done\"\n",
        );
        assert_eq!(
            result.script,
            "label start:\n    narrator \"We walked to school together and I waited for her.\"\n    mei \"Hello there\"\n    narrator \"done\"\n"
        );
    }

    #[test]
    fn jump_out_maps_to_jump() {
        // Ren'Py's `jump_out` is used to jump to a label from within a
        // subroutine; it maps directly to Fabellum's `jump`.
        let result = imported("label start:\n    jump_out restart\nlabel restart:\n    pass\n");
        assert_eq!(
            result.script,
            "label start:\n    jump restart\nlabel restart:\n    pass\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn nvl_statements_are_skipped_with_a_warning() {
        // NVL mode is a Ren'Py feature for novel-style text display; it has
        // no Fabellum equivalent, so the statements are skipped.
        let result = imported(
            "label start:\n    nvl clear\n    nvl show dissolve\n    nvl hide dissolve\n    narrator \"after\"\n",
        );
        assert_eq!(result.script, "label start:\n    narrator \"after\"\n");
        assert_eq!(result.warnings.len(), 3, "{:?}", result.warnings);
        assert!(
            result.warnings[0].message.contains("nvl"),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_scene_block_maps_to_a_hoisted_transform() {
        // `scene X:` opens a block of transform properties; the static
        // properties (xalign, zoom, …) are collected into a hoisted
        // `transform` and the scene references it with `at`.
        let result = imported(
            "label start:\n    scene bg track:\n        xalign 0.5\n        zoom 1.0\n    narrator \"after\"\n",
        );
        assert_eq!(
            result.script,
            "transform scene_transform_0:\n    xalign 0.5\n    zoom 1.0\nlabel start:\n    scene track at scene_transform_0\n    narrator \"after\"\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn a_scene_block_with_animation_commands_keeps_the_static_properties() {
        // Animation commands (`linear`, `easein`, …) are not in Fabellum
        // Script v0.1; the static properties around them still map, and the
        // animation commands are warned about, not silently dropped.
        let result = imported(
            "label start:\n    scene bg track:\n        xalign 0.5\n        linear 0.1 rotate -6\n",
        );
        assert_eq!(
            result.script,
            "transform scene_transform_0:\n    xalign 0.5\nlabel start:\n    scene track at scene_transform_0\n"
        );
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(
            result.warnings[0].message.contains("linear"),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn a_scene_block_without_supported_properties_maps_without_a_transform() {
        // A block whose properties are all unsupported (animation only)
        // still emits the scene, just without `at`.
        let result = imported("label start:\n    scene bg track:\n        linear 0.1 rotate -6\n");
        assert_eq!(result.script, "label start:\n    scene track\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    }

    #[test]
    fn a_quoted_speaker_maps_to_dialogue() {
        // Ren'Py allows `"character" "dialogue"` syntax where the character
        // name is quoted; this maps to the same `character "dialogue"` as
        // the unquoted form.
        let result = imported("label start:\n    \"sayori\" \"Hi!\"\n");
        assert_eq!(result.script, "label start:\n    sayori \"Hi!\"\n");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn skips_an_if_whose_condition_is_not_a_fabellum_expression() {
        // A Ren'Py condition the compiler cannot parse (member access here)
        // is skipped with a warning, along with its whole `elif`/`else`
        // chain: no branch of an unmappable condition can run.
        let source = "\
label start:
    if renpy.ios:
        narrator \"mobile\"
    elif persistent.hdisabled:
        narrator \"disabled\"
    else:
        narrator \"desktop\"
    return
";
        let result = imported(source);
        assert_eq!(result.script, "label start:\n    return\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(
            result.warnings[0]
                .message
                .contains("not a Fabellum expression"),
            "{:?}",
            result.warnings
        );
    }

    #[test]
    fn skips_a_while_whose_condition_is_not_a_fabellum_expression() {
        // The same rule covers `while`: a call condition has no Fabellum
        // equivalent and is skipped with its body.
        let source = "\
label start:
    while renpy.loadable(\"extra.rpy\"):
        narrator \"tick\"
    return
";
        let result = imported(source);
        assert_eq!(result.script, "label start:\n    return\n");
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    }

    #[test]
    fn a_jump_to_an_undefined_label_gets_an_empty_stub() {
        // Decompiled games can jump to labels their sources never define
        // (Katawa Shoujo's UI labels are such); the import declares an
        // empty stub instead of leaving the build a dangling reference.
        let result = imported("label start:\n    jump nowhere\n    return\n");
        assert_eq!(
            result.script,
            "label nowhere:\n    return\nlabel start:\n    jump nowhere\n    return\n"
        );
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(result.warnings[0].message.contains("nowhere"));
    }

    #[test]
    fn an_undefined_call_target_gets_one_stub_for_every_site() {
        // Two calls to the same missing label: one stub, one warning per
        // site (the warning points at the transfer, the stub at the name).
        let result = imported("label start:\n    call ghost\n    call ghost\n    return\n");
        assert_eq!(
            result.script,
            "label ghost:\n    return\nlabel start:\n    call ghost\n    call ghost\n    return\n"
        );
        assert_eq!(result.warnings.len(), 2, "{:?}", result.warnings);
        assert!(result.warnings.iter().all(|w| w.message.contains("ghost")));
    }

    #[test]
    fn keeps_a_condition_whose_special_characters_are_inside_string_literals() {
        // Only characters outside string literals matter: `a.b` inside a
        // quoted comparison is a plain string value and maps unchanged.
        let source = "\
define choice = \"x\"
label start:
    if choice == \"a.b\":
        narrator \"matched\"
    return
";
        let result = imported(source);
        assert_eq!(
            result.script,
            "let choice = \"x\"\nlabel start:\n    if choice == \"a.b\":\n        narrator \"matched\"\n    return\n"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }
}

#[cfg(test)]
mod unfinished_tests;
