// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use fabellum_import::import;

#[test]
fn static_screen_becomes_a_menu_with_the_original_actions() {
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
        r#"label start:
    menu:
        "Where?"
        "Go":
            jump road
        'Ask':
            call ask
        "Back":
            pass
    narrator "After"
label road:
    return
label ask:
    return
"#
    );
}

#[test]
fn unsupported_actions_or_conditions_never_produce_a_partial_menu() {
    for extra in [
        "if enabled:",
        "textbutton \"Lose\" action Return(42)",
        "textbutton \"Quit\" action Quit()",
    ] {
        let source = format!(
            "screen routes():\n    textbutton \"Go\" action Return()\n    {extra}\nlabel start:\n    call screen routes()\n    pass\n"
        );
        let result = import(&source).unwrap();
        assert_eq!(result.script, "label start:\n    pass\n");
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.message.contains("call screen"))
        );
    }
}

#[test]
fn button_text_can_contain_action_and_tabs_can_separate_arguments() {
    let source = "screen route():\n    textbutton \"Take action now\"\taction\tReturn()\nlabel start:\n    call screen route()\n";
    let result = import(source).unwrap();
    assert_eq!(
        result.script,
        "label start:\n    menu:\n        \"Take action now\":\n            pass\n"
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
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
            .any(|w| w.message.contains("call screen"))
    );
}
