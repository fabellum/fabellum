// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

checkpoint!(
    screen_scope,
    r#"label start:
    "boot"
    play sound "once.wav"
    "before"
    call screen select_value(7)
    if _return == 7:
        "A"
    elif _return == 9:
        "B"
    if n == 3 and _return == 7:
        "done A"
    elif n == 3 and _return == 9:
        "done B"
    return
"#,
    r#"default n = 3
screen select_value(n):
    if n == 7:
        textbutton "Left" action Return(n)
    if n == 3:
        textbutton "Hidden" action Return(3)
    textbutton "Right" action Return(9)
"#
);

checkpoint!(
    mixed_screen_values,
    r#"label start:
    "boot"
    play sound "once.wav"
    "before"
    call screen select_kind()
    if _return == "exit":
        "A"
    elif _return == 42:
        "B"
    if _return == "exit":
        "done A"
    elif _return == 42:
        "done B"
    return
"#,
    r#"screen select_kind():
    textbutton "Left" action Return("exit")
    textbutton "Right" action Return(42)
"#
);

checkpoint!(
    screen_jumps,
    r#"label start:
    "boot"
    play sound "once.wav"
    "before"
    call screen routes("east")
    "wrong"
    return
label west:
    "A"
    "done A"
    return
label east:
    "B"
    "done B"
    return
"#,
    r#"screen routes(target):
    textbutton "Left" action Jump("west")
    textbutton "Right" action Jump(target)
"#
);

checkpoint!(
    #[ignore = "ordered action list with side effects"]
    ordered_screen_actions,
    r#"label start:
    "boot"
    play sound "once.wav"
    "before"
    call screen choose_route()
    if _return == "left":
        "A"
    elif _return == "right":
        "B"
    if points == 1:
        "done A"
    elif points == 2:
        "done B"
    return
"#,
    r#"default points = 0
screen choose_route():
    textbutton "Left" action [SetVariable("points", 1), Return("left")]
    textbutton "Right" action [SetVariable("points", 2), Return("right")]
"#
);
