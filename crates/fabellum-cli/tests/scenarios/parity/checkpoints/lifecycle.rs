// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

checkpoint!(
    #[ignore = "after_load is skipped when restoring the menu"]
    after_load_hook,
    r#"label start:
    "boot"
    play sound "once.wav"
    "before"
    menu:
        "Left":
            $ side = 1
            "A"
        "Right":
            $ side = 2
            "B"
    if side == 1:
        if loads == 0:
            "done A"
        elif loads == 1:
            "loaded A"
        elif loads == 2:
            "twice A"
    elif side == 2:
        if loads == 0:
            "done B"
        elif loads == 1:
            "loaded B"
        elif loads == 2:
            "twice B"
    return
"#,
    "default side = 0\ndefault loads = 0\nlabel after_load:\n    $ loads += 1\n    return\n",
    "after_load"
);

checkpoint!(
    music_path_snapshot,
    r#"label start:
    "boot"
    play music theme + ".ogg"
    $ theme = "changed"
    play sound "once.wav"
    "before"
    menu:
        "Left":
            "A"
            if theme == "changed":
                "done A"
        "Right":
            "B"
            if theme == "changed":
                "done B"
    return
"#,
    "default theme = \"opening\"\n",
    "music"
);

checkpoint!(
    #[ignore = "explicit return site is discarded"]
    stable_return_site,
    r#"label start:
    "boot"
    play sound "once.wav"
    call route from return_point
    if left:
        "done A"
    else:
        "done B"
    return
"#,
    r#"default left = False
label route:
    "before"
    menu:
        "Left":
            $ left = True
            "A"
        "Right":
            "B"
    return
"#
);

checkpoint!(
    #[ignore = "menu set and membership after rollback"]
    visited_captions,
    r#"label start:
    "boot"
    play sound "once.wav"
    "before"
    menu:
        set visited
        "Left":
            "A"
        "Right":
            "B"
    if "Left" in visited and "Right" not in visited:
        "done A"
    elif "Right" in visited and "Left" not in visited:
        "done B"
    return
"#,
    "default visited = set()\n"
);
