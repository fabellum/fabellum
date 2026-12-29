// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>
//! Language fixtures retained independently of the generated Rust spelling.
use super::machine::compile;

#[test]
fn generates_minimal_program() {
    compile("label start:\n    narrator \"Hi.\"\n").unwrap();
}

#[test]
fn generates_label_parameters_and_call_arguments() {
    compile("label start:\n    call endgame(2.5)\n\nlabel endgame(pause_length = 4.0):\n    narrator \"waited\"\n").unwrap();
}

#[test]
fn infers_a_defaultless_parameter_from_its_call_sites() {
    compile("label start:\n    call greet(\"mei\")\n\nlabel greet(name):\n    pass\n").unwrap();
}

#[test]
fn resets_nested_label_parameters_on_reentry() {
    compile("label start:\n    label cycle(n = 3):\n        pass\n").unwrap();
}

#[test]
fn shares_a_parameter_and_a_let_of_the_same_name_and_type() {
    compile(
        "label start:\n    let text = 1\n    call show(text)\n\nlabel show(text = 2):\n    pass\n",
    )
    .unwrap();
}

#[test]
fn rejects_a_parameter_let_colliding_on_type() {
    assert!(
        compile("label start:\n    let text = 1\n\nlabel show(text = \"x\"):\n    pass\n").is_err()
    );
}

#[test]
fn rejects_a_defaultless_parameter_that_no_call_passes() {
    assert!(compile("label start:\n    pass\n\nlabel greet(name):\n    pass\n").is_err());
}

#[test]
fn a_parameter_named_game_does_not_collide_with_the_game_binding() {
    compile("label start:\n    call greet(\"mei\")\n\nlabel greet(game):\n    narrator \"hi\"\n")
        .unwrap();
}

#[test]
fn a_parameter_named_story_does_not_collide_with_the_story_binding() {
    compile("label start:\n    call greet(1)\n\nlabel greet(story):\n    pass\n").unwrap();
}

#[test]
fn a_parameter_named_underscore_game_does_not_collide_with_the_underscored_binding() {
    compile("label start:\n    call greet(1)\n\nlabel greet(_game):\n    pass\n").unwrap();
}

#[test]
fn treats_a_non_bool_condition_as_truthiness() {
    compile("label start:\n    let text = \"hi\"\n    let n = 0\n    let x = 1.5\n    if text:\n        pass\n    while n:\n        pass\n    if x:\n        pass\n").unwrap();
}

#[test]
fn not_of_a_non_bool_is_its_falsy_test() {
    compile("label start:\n    let text = \"hi\"\n    if not text:\n        pass\n").unwrap();
}

#[test]
fn and_and_or_accept_non_bool_operands() {
    compile("label start:\n    let text = \"hi\"\n    let flag = true\n    if text and flag:\n        pass\n").unwrap();
}

#[test]
fn generates_overlay_statement() {
    compile("label start:\n    overlay\n").unwrap();
}

#[test]
fn generates_gallery_statement() {
    compile("label start:\n    gallery\n").unwrap();
}

#[test]
fn generates_main_menu_statement() {
    compile("label start:\n    main_menu on\n").unwrap();
}

#[test]
fn generates_window_statement() {
    compile("label start:\n    window hide\n").unwrap();
}

#[test]
fn generates_audio_commands() {
    compile("label start:\n    music \"theme.ogg\"\n    sound \"click.ogg\"\n    voice \"hello.ogg\"\n    music stop\n").unwrap();
}

#[test]
fn generates_music_fadeout_commands() {
    compile("label start:\n    music \"theme.ogg\" fadeout 2.5\n    music stop fadeout 1.0\n")
        .unwrap();
}

#[test]
fn generates_ambient_fadeout_commands() {
    compile("label start:\n    ambient \"crowd.ogg\" fadeout 2.5\n    ambient stop fadeout 1.0\n")
        .unwrap();
}

#[test]
fn a_literal_audio_path_stays_a_static_cue() {
    let code = compile("label start:\n    music \"theme.ogg\"\n").unwrap();
    assert!(code.contains("Track::Static(\"theme.ogg\")"), "{code}");
}

#[test]
fn a_computed_audio_name_becomes_a_runtime_track() {
    let code = compile("label start:\n    let theme = \"a.ogg\"\n    music theme\n").unwrap();
    assert!(code.contains("Track::Dynamic"), "{code}");
    assert!(code.contains("self.v0.clone()"), "{code}");
}

#[test]
fn a_computed_sound_concatenates_its_path() {
    let code =
        compile("label start:\n    let rank = \"gold\"\n    sound \"hits/\" + rank + \".ogg\"\n")
            .unwrap();
    assert!(code.contains("Track::Dynamic"), "{code}");
}

#[test]
fn a_computed_ambient_name_is_a_runtime_track() {
    let code =
        compile("label start:\n    let mood = \"rain\"\n    ambient mood + \".ogg\"\n").unwrap();
    assert!(code.contains("Ambient(Some(Track::Dynamic"), "{code}");
}

#[test]
fn rejects_a_non_string_computed_audio_name() {
    assert!(compile("label start:\n    let n = 1\n    music n\n").is_err());
    assert!(compile("label start:\n    let n = 1\n    sound n\n").is_err());
}

#[test]
fn achievement_statement_and_query() {
    compile("label start:\n    $ unlock(\"gallery_art\")\n    if is_unlocked(\"gallery_art\"):\n        narrator \"seen\"\n    else:\n        narrator \"hidden\"\n").unwrap();
}

#[test]
fn generates_save_and_load() {
    compile("label start:\n    let trust = 0\n    save \"s1\"\n    trust += 5\n    load \"s1\"\n")
        .unwrap();
}

#[test]
fn string_in_a_saved_story() {
    compile("label start:\n    let name = \"mei\"\n    save \"s1\"\n    load \"s1\"\n").unwrap();
}

#[test]
fn save_and_load_with_no_variables() {
    compile("label start:\n    save \"auto\"\n    load \"auto\"\n").unwrap();
}

#[test]
fn generates_save_inside_a_menu_choice() {
    compile("label start:\n    let trust = 0\n    menu:\n        \"save me\":\n            save \"s2\"\n").unwrap();
}

#[test]
fn save_after_a_mutation() {
    compile("let score = 0\nlabel start:\n    score += 1\n    save \"s1\"\nlabel quiet:\n    narrator \"hi\"\n").unwrap();
}

#[test]
fn standalone_save() {
    compile("label start:\n    save \"s1\"\n").unwrap();
}

#[test]
fn save_in_condition() {
    compile("let x = 0\nlabel start:\n    if x == 0:\n        save \"s1\"\n").unwrap();
}

#[test]
fn save_in_nested_label() {
    compile("let x = 0\nlabel start:\n    label inner:\n        save \"s1\"\n").unwrap();
}

#[test]
fn narrator_before_return() {
    compile("label start:\n    narrator \"Hi.\"\n    return\n").unwrap();
}

#[test]
fn character_dialogue() {
    compile("label start:\n    mei \"Hi.\"\n").unwrap();
}

#[test]
fn untimed_pause() {
    compile("label start:\n    pause\n").unwrap();
}

#[test]
fn timed_pause() {
    compile("label start:\n    pause 2.5\n").unwrap();
}

#[test]
fn mixed_narrator_and_timed_pause() {
    compile("label start:\n    narrator \"Question.\"\n    pause 0.1\n").unwrap();
}

#[test]
fn narrator_and_untimed_pause() {
    compile("label start:\n    narrator \"a\"\n    pause\n").unwrap();
}

#[test]
fn dialogue_with_state() {
    compile("label start:\n    let trust = 0\n    narrator \"Hi.\"\n").unwrap();
}

#[test]
fn menu_with_jump_and_fallthrough() {
    compile("label start:\n    menu:\n        \"Open.\":\n            jump door\n        \"Wait.\":\n            narrator \"You wait.\"\nlabel door:\n    return\n").unwrap();
}

#[test]
fn generates_a_labeled_menu_as_a_loop() {
    compile("label start:\n    menu again:\n        \"go\":\n            jump again\n        \"stop\":\n            return\n").unwrap();
}

#[test]
fn a_jump_to_another_label_inside_a_menu_stays_a_jump() {
    compile("label start:\n    menu again:\n        \"go\":\n            jump elsewhere\nlabel elsewhere:\n    return\n").unwrap();
}

#[test]
fn emits_the_menu_caption() {
    compile("label start:\n    menu:\n        \"What now?\"\n        \"Open.\":\n            jump door\nlabel door:\n    return\n").unwrap();
}

#[test]
fn generates_the_say_menuitem_inside_the_loop() {
    compile("label start:\n    menu again:\n        mei \"Again?\"\n        \"go\":\n            return\n").unwrap();
}

#[test]
fn dialogue_with_global_variable() {
    compile("let trust = 0\nlabel start:\n    narrator \"Hi.\"\n").unwrap();
}

#[test]
fn scene_with_global_variable() {
    compile("let trust = 0\nlabel start:\n    scene room\n").unwrap();
}

#[test]
fn unused_local_after_jump() {
    compile("label start:\n    narrator \"Hi.\"\n    jump quiet\nlabel quiet:\n    let x = 1\nlabel idle:\n    return\n").unwrap();
}

#[test]
fn escapes_string_content() {
    compile("label start:\n    mei \"He said \\\"hi\\\".\"\n").unwrap();
}

#[test]
fn emits_bare_scene_and_show_without_expression() {
    compile("label start:\n    scene room\n    show mei\n").unwrap();
}

#[test]
fn emits_tagged_show_cue() {
    let code = compile(
        "transform left:\n    xalign 0.0\nlabel start:\n    show ruby happy as first at left\n",
    )
    .unwrap();
    assert!(
        code.contains(
            "Show(\"ruby\", Some(\"first\"), Some(\"happy\"), Some(\"left\"), None, None)"
        ),
        "{code}"
    );
}

#[test]
fn emits_untagged_show_cue_without_a_tag() {
    let code = compile("label start:\n    show mei happy\n").unwrap();
    assert!(
        code.contains("Show(\"mei\", None, Some(\"happy\"), None, None, None)"),
        "{code}"
    );
}

#[test]
fn emits_multi_word_scene_names_as_one_key() {
    compile("label start:\n    scene kitchen night\n").unwrap();
}

#[test]
fn emits_keyword_names_as_plain_strings() {
    compile("label start:\n    scene menu\n    show pause happy\n    hide menu\n").unwrap();
}

#[test]
fn jump_to_another_label() {
    compile("label start:\n    jump end\nlabel end:\n    narrator \"x\"\n").unwrap();
}

#[test]
fn emits_annotated_int_literal_as_float_field() {
    compile("label start:\n    let x: float = 5\n").unwrap();
}

#[test]
fn casts_int_expressions_written_to_float_fields() {
    compile("label start:\n    let x: float = 5 + 2\n").unwrap();
}

#[test]
fn coerces_mixed_float_literals() {
    compile("label start:\n    let x: float = 5 + 2.5\n").unwrap();
}

#[test]
fn coerces_int_assignments_to_float_fields() {
    compile("label start:\n    let x: float = 0\n    x += 1\n    x = x + 2\n").unwrap();
}

#[test]
fn coerces_string_literals_into_string_fields() {
    compile(
        "let s_name = \"Sayori\"\nlabel start:\n    let name = \"mei\"\n    name = \"other\"\n",
    )
    .unwrap();
}

#[test]
fn casts_int_variables_in_mixed_arithmetic() {
    compile("label start:\n    let n = 3\n    let x: float = n + 0.5\n").unwrap();
}

#[test]
fn coerces_int_operands_in_comparisons() {
    compile("label start:\n    let rate = 2.5\n    if rate > 2:\n        narrator \"high\"\n")
        .unwrap();
}

#[test]
fn emits_annotated_top_level_float_literal_as_promoted_init() {
    compile("let rate: float = 2\nlabel start:\n    narrator \"hi\"\n").unwrap();
}

#[test]
fn emits_top_level_let_as_initialization() {
    compile("let trust = 5\nlabel start:\n    narrator \"hi\"\n").unwrap();
}

#[test]
fn emits_if_without_else() {
    compile("label start:\n    let ok = true\n    if ok:\n        narrator \"yes\"\n").unwrap();
}

#[test]
fn emits_break_and_continue_in_loops() {
    compile("label start:\n    while true:\n        narrator \"loop\"\n        break\n").unwrap();
}

#[test]
fn label_named_self() {
    compile("label self:\n    narrator \"x\"\nlabel start:\n    jump self\n").unwrap();
}

#[test]
fn escapes_a_label_named_main_away_from_the_entry_point() {
    compile("label main:\n    narrator \"hi\"\nlabel start:\n    jump main\n").unwrap();
}

#[test]
fn gives_self_and_self_underscore_distinct_story_fields() {
    compile("let self = 0\nlet self_ = 0\nlabel start:\n    narrator \"hi\"\n").unwrap();
}

#[test]
fn makes_a_label_named_game_callable() {
    compile("label game:\n    narrator \"hi\"\nlabel start:\n    call game\n").unwrap();
}

#[test]
fn variable_named_gen() {
    compile("let gen = 0\nlabel start:\n    narrator \"hi\"\n").unwrap();
}

#[test]
fn nested_label_named_gen() {
    compile("label start:\n    label gen:\n        pass\n").unwrap();
}

#[test]
fn negates_the_whole_comparison_not_just_its_left_operand() {
    compile("let a = \"x\"\nlet b = \"y\"\nlabel start:\n    if not a == b:\n        pass\n")
        .unwrap();
}

#[test]
fn rejects_a_string_written_into_an_int_variable() {
    assert!(compile("label start:\n    let x = 1\n    x = \"s\"\n").is_err());
}

#[test]
fn rejects_an_argument_of_the_wrong_type_for_a_parameter() {
    assert!(
        compile("label start:\n    call greet(\"s\")\nlabel greet(a = 0):\n    pass\n").is_err()
    );
}

#[test]
fn accepts_an_int_written_into_a_float_variable() {
    compile("label start:\n    let x = 1.5\n    x = 2\n").unwrap();
}

#[test]
fn emits_rust_infinity_for_an_overflowing_float_literal() {
    compile("label start:\n    let x = 1e999\n").unwrap();
}

#[test]
fn emits_negated_infinity_for_a_negative_overflowing_float() {
    compile("label start:\n    let x = -1e999\n").unwrap();
}

#[test]
fn menu_label_named_gen() {
    compile("label start:\n    menu gen:\n        \"A\":\n            jump gen\n").unwrap();
}

#[test]
fn former_reset_helper_name_is_available() {
    compile("label start:\n    jump fbl_reset_story\nlabel fbl_reset_story:\n    return\n")
        .unwrap();
}

#[test]
fn nested_labels_inside_menu() {
    compile("label start:\n    menu:\n        \"Go\":\n            label inside:\n                pass\n").unwrap();
}

#[test]
fn emits_preload_calls() {
    compile("label start:\n    preload scene street at night\n    preload character mei happy\n")
        .unwrap();
}

#[test]
fn emits_preload_calls_without_details() {
    compile("label start:\n    preload scene street\n    preload character mei\n").unwrap();
}

#[test]
fn emits_define_image_calls() {
    compile(
        "image street = \"art/street.png\"\n\
             image eileen happy = \"art/happy.png\"\n\
             label start:\n    narrator \"Hi.\"\n",
    )
    .unwrap();
}

#[test]
fn emits_define_composite_calls() {
    let rust = compile(
        "image badge idle = Composite((180, 380), (0, 0), \"red.png\", (60, 140), \"badge.png\")\n\
             label start:\n    narrator \"Hi.\"\n",
    )
    .unwrap();
    assert!(
        rust.contains("game.define_composite(\"badge idle\", Composite { width: 180, height: 380, layers: vec![Layer { x: 0, y: 0, image: LayerImage::Path(\"red.png\".to_string()) }, Layer { x: 60, y: 140, image: LayerImage::Path(\"badge.png\".to_string()) }] });"),
        "{rust}"
    );
}

#[test]
fn emits_composite_layer_variants() {
    let rust = compile(
        "image art = Composite((200, 200), Transform(\"a.png\", alpha=0.5), Scale(\"b.png\", 30, 40), Composite((20, 20), \"c.png\"))\n\
             label start:\n    narrator \"Hi.\"\n",
    )
    .unwrap();
    for fragment in [
        "LayerImage::Faded { path: \"a.png\".to_string(), alpha: 0.5 }",
        "LayerImage::Scaled { path: \"b.png\".to_string(), width: 30, height: 40 }",
        "LayerImage::Composite(Box::new(Composite { width: 20, height: 20, layers: vec![Layer { x: 0, y: 0, image: LayerImage::Path(\"c.png\".to_string()) }] }))",
    ] {
        assert!(rust.contains(fragment), "{fragment} missing from:\n{rust}");
    }
}

#[test]
fn emits_path_and_composite_definitions_together() {
    let rust = compile(
        "image plain = \"a.png\"\nimage art = Composite((10, 10), \"b.png\")\nlabel start:\n    narrator \"Hi.\"\n",
    )
    .unwrap();
    assert!(
        rust.contains("game.define_images(&[\n(\"plain\", \"a.png\"),\n]);"),
        "{rust}"
    );
    assert!(
        rust.contains("game.define_composite(\"art\", Composite { width: 10, height: 10, layers: vec![Layer { x: 0, y: 0, image: LayerImage::Path(\"b.png\".to_string()) }] });"),
        "{rust}"
    );
}

#[test]
fn emits_define_transform_calls() {
    compile(
        "transform center:\n    xalign 0.5\n    yalign 1.0\n\
             label start:\n    show mei happy at center\n",
    )
    .unwrap();
}

#[test]
fn emits_position_transform_props() {
    compile(
        "transform twoleft:\n    xpos 0.3\n    xanchor 0.5\n    ypos 1.0\n    yanchor 1.0\n\
             label start:\n    show mei at twoleft\n",
    )
    .unwrap();
}

#[test]
fn emits_parameterized_placements_unchanged() {
    compile("label start:\n    scene sky at Fullpan(15.0) with locationchange\n    show mei at n(20.0, dir=\"up\")\n").unwrap();
}

#[test]
fn emits_set_style_calls() {
    compile("label start:\n    style dark:\n        size 28\n        color \"#ff0000\"\n    narrator \"hi\"\n").unwrap();
}

#[test]
fn emits_define_table_calls() {
    compile("table ru:\n    \"Hi.\" = \"Привет.\"\nlabel start:\n    language \"ru\"\n    narrator \"Hi.\"\n").unwrap();
}

#[test]
fn rejects_local_asset_and_translation_declarations() {
    for declaration in [
        "image street = \"art/street.png\"",
        "transform center:\n        xalign 0.5",
        "table ru:\n        \"a\" = \"b\"",
    ] {
        let error = compile(&format!("label start:\n    {declaration}\n")).unwrap_err();
        assert!(error.message.contains("top level"), "{error}");
    }
}

#[test]
fn rejects_unknown_transform() {
    let error = compile("label start:\n    show mei happy at nowhere\n").unwrap_err();
    assert!(error.message.contains("nowhere"), "{error}");
}

#[test]
fn accepts_null_initializers_and_parameters() {
    compile("label start:\n    let x = null\n    let y: null = x\n    call check()\nlabel check(arg = null):\n    pass\n").unwrap();
}

#[test]
fn rejects_invalid_null_operations_before_rustc() {
    for statement in [
        "let x: int = null",
        "let x: null = 1",
        "let x = null < null",
        "let x = null + null",
        "let x = -null",
        "let x = null\n    x = 1",
    ] {
        let err = compile(&format!("label start:\n    {statement}\n")).unwrap_err();
        assert!(!err.message.contains("unsupported FSM"), "{err}");
    }
}

#[test]
fn conditional_menu_code_is_bounded_for_long_and_wide_stories() {
    let choice = "        \"x\" if false:\n            pass\n";
    for body in [
        format!("    menu:\n{choice}").repeat(300),
        format!("    menu:\n{}", choice.repeat(300)),
        format!("    menu:\n{}", choice.repeat(10)).repeat(40),
    ] {
        let rust = compile(&format!("label start:\n{body}")).unwrap();
        for function in rust.split("fn ").skip(1) {
            assert!(function.matches("avail.push(").count() <= 128);
            assert!(function.matches("Action::Menu(").count() <= 128);
        }
    }
}
