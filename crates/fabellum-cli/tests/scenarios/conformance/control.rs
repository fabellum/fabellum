// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

example!(reference_dialogue,r#"label start:
    "Una" "First"
    "Narration"
    "李" "第二"
    return
"#,"",""=>"Una: First\nNarration\n李: 第二\n");

example!(reference_routes,r#"label start:
    menu:
        "Left":
            $ points += 2
        "Right":
            $ points += 5
    call gate
    "After"
    return
label gate:
    if points == 2:
        "Two"
    elif points == 5:
        "Five"
    else:
        "Broken"
    return
"#,"default points = 0\n",
"1\n"=>"1. Left\n2. Right\n> Two\nAfter\n",
"2\n"=>"1. Left\n2. Right\n> Five\nAfter\n");

example!(reference_filtered_menu,r#"label start:
    menu:
        "Locked" if unlocked:
            "wrong"
        "Open":
            "ok"
    return
"#,"default unlocked = False\n","1\n"=>"1. Open\n> ok\n");
