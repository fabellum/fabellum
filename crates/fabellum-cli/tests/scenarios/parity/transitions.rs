// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

example!(inline_transitions,r#"label start:
    scene studio with fade
    show ruby with dissolve
    "Seen"
    hide ruby with dissolve
    "Gone"
    return
"#,"",""=>"[scene: studio with fade]\n[show ruby with dissolve]\nSeen\n[hide ruby with dissolve]\nGone\n");

example!(standalone_hide,r#"label start:
    show ruby
    "Before"
    hide ruby
    with dissolve
    "After"
    return
"#,"",""=>"[show ruby]\nBefore\n[hide ruby with dissolve]\nAfter\n");

example!(instant_boundary,r#"label start:
    scene hall
    with None
    show ruby
    with dissolve
    "Ready"
    return
"#,"",""=>"[scene: hall]\n[show ruby with dissolve]\nReady\n");

example!(dissolve_duration,r#"label start:
    scene plaza with Dissolve(0.75)
    "Arrived"
    return
"#,"",""=>"[scene: plaza with Dissolve(0.75)]\nArrived\n");

// The terminal may print 1.0 as 1. Compare the three durations in order.
#[test]
fn fade_stages() {
    let game = super::build(
        "fade_stages",
        r#"label start:
    scene hall with Fade(0.25, 0.5, 1.0)
    "Hall"
    return
"#,
        "",
    );
    let text = super::stdout_text(&game.play(""));
    let params = text
        .strip_prefix("[scene: hall with Fade(")
        .and_then(|line| line.strip_suffix(")]\nHall\n"))
        .unwrap_or_else(|| panic!("unexpected transition {text:?}"));
    let durations: Vec<_> = params
        .split(',')
        .map(|value| std::time::Duration::from_secs_f64(value.trim().parse().unwrap()))
        .collect();
    assert_eq!(
        durations,
        [250, 500, 1000].map(std::time::Duration::from_millis)
    );
}

example!(tagged_exit,r#"label start:
    show ruby as ghost at left with dissolve
    show ruby as twin at right
    hide ghost with fade
    "Alone"
    return
"#,"",""=>"[show ruby as ghost at left with dissolve]\n[show ruby as twin at right]\n[hide ghost with fade]\nAlone\n");

example!(transition_in_branch,r#"label start:
    menu:
        "Enter":
            scene hall with fade
        "Wait":
            pass
    show ruby
    "Here"
    return
"#,"","1\n"=>"1. Enter\n2. Wait\n> [scene: hall with fade]\n[show ruby]\nHere\n","2\n"=>"1. Enter\n2. Wait\n> [show ruby]\nHere\n");

example!(#[ignore = "named Dissolve instance"] transition_alias,r#"label start:
    scene hall with slow
    "Hall"
    return
"#,"define slow = Dissolve(2.0)\n",""=>"[scene: hall with Dissolve(2.0)]\nHall\n");
