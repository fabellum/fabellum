// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

checkpoint!(
    conditional_rollback,
    r#"label start:
    "boot"
    play sound "once.wav"
    $ score += 1
    "before"
    menu:
        "Left" if score == 1:
            $ score += 10
            "A"
        "Hidden" if score > 1:
            "wrong"
        "Right" if score == 1:
            $ score += 20
            "B"
    if score == 11:
        "done A"
    elif score == 21:
        "done B"
    return
"#,
    "default score = 0\n"
);

checkpoint!(
    nested_frames,
    r#"label start:
    "boot"
    play sound "once.wav"
    call outer(7)
    if n == 1 and score == 17:
        "done A"
    elif n == 1 and score == 27:
        "done B"
    return
"#,
    r#"default n = 1
default score = 0
label outer(n):
    call inner(5)
    $ score += n
    return
label inner(n):
    "before"
    menu:
        "Left":
            $ score += n * 2
            "A"
        "Right":
            $ score += n * 4
            "B"
    return
"#
);

checkpoint!(
    jump_from_call,
    r#"label start:
    "boot"
    play sound "once.wav"
    call routes
    if destination == "west":
        "done A"
    elif destination == "east":
        "done B"
    return
"#,
    r#"default destination = ""
label routes:
    "before"
    menu:
        "Left":
            jump west
        "Right":
            jump east
label west:
    $ destination = "west"
    "A"
    return
label east:
    $ destination = "east"
    "B"
    return
"#
);

checkpoint!(
    loop_exit,
    r#"label start:
    "boot"
    play sound "once.wav"
    while running:
        $ visits += 1
        "before"
        menu:
            "Left":
                $ visits += 3
                "A"
            "Right":
                $ visits += 7
                "B"
        $ running = False
    if visits == 4:
        "done A"
    elif visits == 8:
        "done B"
    return
"#,
    "default running = True\ndefault visits = 0\n"
);

checkpoint!(
    #[ignore = "return value from a label after loading its dialogue"]
    result_in_caller,
    r#"label start:
    "boot"
    play sound "once.wav"
    call select_route
    if _return == 1:
        "done A"
    elif _return == 2:
        "done B"
    return
"#,
    r#"label select_route:
    "before"
    menu:
        "Left":
            "A"
            return 1
        "Right":
            "B"
            return 2
"#
);

checkpoint!(
    #[ignore = "recursive label call with a computed argument"]
    recursive_unwind,
    r#"label start:
    "boot"
    play sound "once.wav"
    call descend(3)
    if path == "A123":
        "done A"
    elif path == "B123":
        "done B"
    return
"#,
    r#"default path = ""
label descend(depth):
    if depth > 1:
        call descend(depth - 1)
    else:
        "before"
        menu:
            "Left":
                $ path = "A"
                "A"
            "Right":
                $ path = "B"
                "B"
    $ path += str(depth)
    return
"#
);
