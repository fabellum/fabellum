// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

example!(#[ignore="python block must affect the branch"] python_branch,r#"label start:
    python:
        score = 2 + 3
    if score == 5:
        "Win"
    else:
        "Lose"
    return
"#,"",""=>"Win\n");

example!(#[ignore="init priorities across files"] init_order,r#"init 20 python:
    total *= 2
label start:
    if total == 10:
        "ordered"
    return
"#,"init -10 python:\n    total = 5\n",""=>"ordered\n");

example!(#[ignore="named store isolation"] named_store,r#"label start:
    $ stats.points += 1
    if stats.points == 6 and points == 1:
        "separate"
    return
"#,"default stats.points = 5\ndefault points = 1\n",""=>"separate\n");

example!(#[ignore="python hide scope"] hidden_block,r#"label start:
    python hide:
        x = 7
        store.answer = x + 1
    if x == 3 and answer == 8:
        "local"
    return
"#,"default x = 3\ndefault answer = 0\n",""=>"local\n");

example!(#[ignore="lists and dictionaries"] collection_alias,r#"label start:
    $ alias = facts["items"]
    $ alias.append(7)
    if facts["items"][-1] == 7 and len(alias) == 3:
        "shared"
    return
"#,"default facts = {\"items\": [2, 4]}\n",""=>"shared\n");

example!(#[ignore="Python floor and remainder"] negative_division,r#"label start:
    if -7 // 3 == -3 and -7 % 3 == 2:
        "floor"
    return
"#,"",""=>"floor\n");

example!(#[ignore="runtime type changes"] variable_rebinding,r#"label start:
    $ reward = "gold"
    if reward == "gold":
        "changed"
    $ reward = None
    if reward is None:
        "empty"
    return
"#,"default reward = 1\n",""=>"changed\nempty\n");

example!(#[ignore="chained comparisons"] comparisons,r#"label start:
    if 1 < x <= 3 and not (8 < x < 10):
        "inside"
    return
"#,"default x = 3\n",""=>"inside\n");

example!(#[ignore="short circuit must skip invalid lookup"] lazy_and,r#"label start:
    if enabled and missing["bad"]:
        "wrong"
    else:
        "safe"
    return
"#,"default enabled = False\ndefault missing = {}\n",""=>"safe\n");

example!(#[ignore="persistent store across separate processes"] persistent_counter,r#"label start:
    if persistent.visited:
        "again"
    else:
        "first"
    $ persistent.visited = True
    $ renpy.save_persistent()
    return
"#,"default persistent.visited = False\n",""=>"first\n",""=>"again\n");
