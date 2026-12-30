// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use fabellum_import::import;

#[test]
fn a_screen_definition_is_hoisted_and_call_screen_stays_native() {
    let source = r#"
label start:
    call screen routes
    "After"
screen routes():
    vbox:
        text _("Where?")
        textbutton _("Go") action Jump("road")
        textbutton 'Ask' action Call("ask")
        textbutton "Back" action Return()
label road:
    return
label ask:
    return
"#;
    let result = import(source).unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        r#"screen routes():
    vbox:
        text "Where?"
        textbutton "Go" action Jump("road")
        textbutton 'Ask' action Call("ask")
        textbutton "Back" action Return()
label start:
    call screen routes
    narrator "After"
label road:
    return
label ask:
    return
"#
    );
}

#[test]
fn an_unsupported_body_element_skips_the_definition_and_its_calls() {
    for extra in ["if enabled:", "textbutton \"Quit\" action Quit()"] {
        let source = format!(
            "screen routes():\n    textbutton \"Go\" action Return()\n    {extra}\nlabel start:\n    call screen routes()\n    pass\n"
        );
        let result = import(&source).unwrap();
        assert_eq!(result.script, "label start:\n    pass\n");
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("call screen")),
            "{:?}",
            result.warnings
        );
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("screen routes")),
            "{:?}",
            result.warnings
        );
    }
}

#[test]
fn a_return_with_an_argument_maps_to_a_native_call() {
    let source = "screen routes():\n    textbutton \"Go\" action Return()\n    textbutton \"Lose\" action Return(42)\nlabel start:\n    call screen routes()\n    pass\n";
    let result = import(source).unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        "screen routes():\n    textbutton \"Go\" action Return()\n    textbutton \"Lose\" action Return(42)\nlabel start:\n    call screen routes\n    pass\n"
    );
}

#[test]
fn button_text_can_contain_action_and_tabs_can_separate_arguments() {
    let source = "screen route():\n    textbutton \"Take action now\"\taction\tReturn()\nlabel start:\n    call screen route()\n";
    let result = import(source).unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        "screen route():\n    textbutton \"Take action now\" action Return()\nlabel start:\n    call screen route\n"
    );
}

#[test]
fn duplicate_screen_names_do_not_silently_select_a_definition() {
    let source = r#"screen route():
    textbutton "First" action Return()
screen route():
    textbutton "Last" action Return()
label start:
    call screen route()
    pass
"#;
    let result = import(source).unwrap();
    assert_eq!(result.script, "label start:\n    pass\n");
    assert!(
        result
            .warnings
            .iter()
            .any(|w| w.message.contains("call screen")),
        "{:?}",
        result.warnings
    );
    assert!(
        result
            .warnings
            .iter()
            .filter(|w| w.message.contains("more than once"))
            .count()
            >= 2,
        "{:?}",
        result.warnings
    );
}

#[test]
fn show_and_hide_screen_map_to_native_statements() {
    let source = r#"screen ctc():
    text "..."
label start:
    show screen ctc
    "Visible"
    hide screen ctc
    "Hidden"
"#;
    let result = import(source).unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        r#"screen ctc():
    text "..."
label start:
    show screen ctc
    narrator "Visible"
    hide screen ctc
    narrator "Hidden"
"#
    );
}

#[test]
fn keyword_arguments_are_reordered_to_positional() {
    let source = r#"screen stamp(x, y=40):
    add "badge.png" xpos x ypos y
label start:
    show screen stamp(y=160, x=80)
    narrator "x"
"#;
    let result = import(source).unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        r#"screen stamp(x, y=40):
    add "badge.png" xpos x ypos y
label start:
    show screen stamp(80, 160)
    narrator "x"
"#
    );
}

#[test]
fn a_fractional_xpos_is_an_unsupported_body_element() {
    let source =
        "screen badge():\n    add \"badge.png\" xpos 0.5\nlabel start:\n    show screen badge\n";
    let result = import(source).unwrap();
    assert_eq!(result.script, "label start:\n    pass\n");
    assert_eq!(result.warnings.len(), 2, "{:?}", result.warnings);
}

#[test]
fn _return_reads_are_builtin_and_never_become_phantoms() {
    let source = r#"screen routes():
    textbutton "Go" action Return("garden")
label start:
    call screen routes
    if _return == "garden":
        narrator "g"
    return
"#;
    let result = import(source).unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        r#"screen routes():
    textbutton "Go" action Return("garden")
label start:
    call screen routes
    if _return == "garden":
        narrator "g"
    return
"#
    );
}

#[test]
fn a_screen_statement_with_a_transition_is_rejected() {
    let source = r#"screen ctc():
    text "..."
label start:
    show screen ctc with dissolve
    narrator "x"
"#;
    let result = import(source).unwrap();
    assert_eq!(
        result.script,
        "screen ctc():\n    text \"...\"\nlabel start:\n    narrator \"x\"\n"
    );
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    assert!(result.warnings[0].message.contains("show screen"));
}

#[test]
fn a_call_with_the_wrong_number_of_arguments_is_skipped() {
    let cases = [
        ("screen routes():", "call screen routes(1)"),
        ("screen routes(a, b):", "call screen routes(1)"),
        ("screen routes(a):", "call screen routes(zzz=1)"),
    ];
    for (definition, call) in cases {
        let source = format!(
            "{definition}\n    textbutton \"Go\" action Return()\nlabel start:\n    {call}\n    pass\n"
        );
        let result = import(&source).unwrap();
        assert_eq!(
            result.script,
            format!(
                "{definition}\n    textbutton \"Go\" action Return()\nlabel start:\n    pass\n"
            ),
            "case: {definition} / {call}"
        );
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("call screen")),
            "case: {definition} / {call}: {:?}",
            result.warnings
        );
    }
}

#[test]
fn python_booleans_in_call_arguments_become_fbl_literals() {
    let source = r#"screen routes(enabled, destination):
    if enabled:
        textbutton "Go" action Return(destination)
label start:
    call screen routes(True, "garden")
    pass
"#;
    let result = import(source).unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(
        result.script,
        r#"screen routes(enabled, destination):
    if enabled:
        textbutton "Go" action Return(destination)
label start:
    call screen routes(true, "garden")
    pass
"#
    );
}

#[test]
fn an_unknown_screen_element_skips_the_definition_and_its_calls() {
    let source = "screen route():\n    button \"Click\"\nlabel start:\n    call screen route\n";
    let result = import(source).unwrap();
    assert_eq!(result.script, "label start:\n    pass\n");
    assert!(result.warnings.len() >= 2, "{:?}", result.warnings);
}

#[test]
fn a_dynamic_screen_target_never_borrows_a_following_quoted_label() {
    // `Call(target)` names no literal to stub: the quoted button label of
    // the next line must not be mistaken for its target.
    let source = r#"
label start:
    call screen nav("visit")
screen nav(target):
    textbutton "Visit" action Call(target)
    textbutton "Leave" action Jump("leave")
    textbutton "Stay" action Return()
label leave:
    return
"#;
    let result = import(source).unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn an_undefined_literal_screen_target_gets_an_empty_stub() {
    let source = r#"
label start:
    call screen nav
screen nav():
    textbutton "Ghost" action Jump("ghost")
"#;
    let result = import(source).unwrap();
    assert!(result.script.contains("label ghost:"), "{}", result.script);
    assert!(
        result.warnings.iter().any(|w| w.message.contains("ghost")),
        "{:?}",
        result.warnings
    );
}
