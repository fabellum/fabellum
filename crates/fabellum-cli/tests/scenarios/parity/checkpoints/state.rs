// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

checkpoint!(
    #[ignore = "shared list identity across save and rollback"]
    aliased_list,
    r#"label start:
    "boot"
    play sound "once.wav"
    $ alias = bag
    "before"
    menu:
        "Left":
            $ alias.append("left")
            "A"
        "Right":
            $ alias.append("right")
            "B"
    $ bag.append("end")
    if alias == ["left", "end"]:
        "done A"
    elif alias == ["right", "end"]:
        "done B"
    return
"#,
    "default bag = []\n"
);

checkpoint!(
    #[ignore = "dictionary mutations during rollback"]
    dictionary_rollback,
    r#"label start:
    "boot"
    play sound "once.wav"
    "before"
    menu:
        "Left":
            $ flags["a"] = True
            "A"
        "Right":
            $ flags["b"] = True
            "B"
    if "a" in flags and "b" not in flags:
        "done A"
    elif "b" in flags and "a" not in flags:
        "done B"
    return
"#,
    "default flags = {}\n"
);

checkpoint!(
    #[ignore = "named store isolation across save and rollback"]
    named_store,
    r#"label start:
    "boot"
    play sound "once.wav"
    "before"
    menu:
        "Left":
            $ stats.points += 3
            "A"
        "Right":
            $ stats.points += 7
            "B"
    if stats.points == 4 and points == 2:
        "done A"
    elif stats.points == 8 and points == 2:
        "done B"
    return
"#,
    "default stats.points = 1\ndefault points = 2\n"
);

// The first menu slot predates the unlock. A fresh game also resets the
// flag before its menu. Both loading that slot and rewinding from A must
// preserve the unlock, while the ordinary route variable must roll back.
checkpoint!(
    #[ignore = "persistent variables independent of the slot"]
    persistent_unlock,
    r#"label start:
    "boot"
    play sound "once.wav"
    $ persistent.unlocked = False
    "before"
    menu:
        "Left":
            $ route += 1
            $ persistent.unlocked = True
            $ renpy.save_persistent()
            "A"
        "Right":
            $ route += 2
            "B"
    if persistent.unlocked and route == 1:
        "done A"
    elif persistent.unlocked and route == 2:
        "done B"
    return
"#,
    "default persistent.unlocked = False\ndefault route = 0\n"
);

checkpoint!(
    float_balance,
    r#"label start:
    "boot"
    play sound "once.wav"
    $ balance += 0.25
    "before"
    menu:
        "Left":
            $ balance -= 0.5
            "A"
        "Right":
            $ balance += 0.5
            "B"
    if balance == -0.25:
        "done A"
    elif balance == 0.75:
        "done B"
    return
"#,
    "default balance = 0.0\n"
);

checkpoint!(
    #[ignore = "None in a menu condition"]
    nullable_choice,
    r#"label start:
    "boot"
    play sound "once.wav"
    "before"
    menu:
        "Left" if token == None:
            $ token = 0
            "A"
        "Right" if token == None:
            $ token = 1
            "B"
    if token == 0:
        "done A"
    elif token == 1:
        "done B"
    return
"#,
    "default token = None\n"
);
