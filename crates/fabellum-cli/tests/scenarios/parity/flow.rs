// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

example!(cross_file_choice, r#"label start:
    menu:
        "Left":
            call west
        "Hidden" if False:
            "wrong"
        "Right":
            jump east
    "back"
    return
"#,r#"label west:
    "west"
    return
label east:
    "east"
    return
"#,"1\n"=>"1. Left\n2. Right\n> west\nback\n","2\n"=>"1. Left\n2. Right\n> east\n");

example!(loop_and_branch,r#"label start:
    while count < 3:
        $ count += 1
        if count == 1:
            "one"
        elif count == 2:
            "two"
        else:
            "three"
    return
"#,"default count = 0\n",""=>"one\ntwo\nthree\n");

example!(#[ignore="dynamic jump"] jump_expression,r#"label start:
    jump expression "route_" + side
    "wrong"
label route_b:
    "B"
    return
"#,"default side = \"b\"\n",""=>"B\n");

example!(#[ignore="computed call and keyword arguments"] call_expression,r#"label start:
    call expression target pass (n=7)
    "back"
    return
"#, r#"default target = "visit"
label visit(n=2):
    if n == 7:
        "seven"
    return
"#,""=>"seven\nback\n");

example!(#[ignore="return value from a label"] label_result,r#"label start:
    call answer
    if _return == 42:
        "answer"
    call empty
    if _return is None:
        "reset"
    return
"#,r"label answer:
    return 6 * 7
label empty:
    return
",""=>"answer\nreset\n");

example!(#[ignore="local label namespace"] local_labels,r#"label start:
    call alpha
    call beta
    return
label alpha:
    jump .end
label .end:
    "alpha"
    return
label beta:
    jump .end
label .end:
    "beta"
    return
"#,"",""=>"alpha\nbeta\n");

example!(dynamic_scope,r#"label start:
    call outer(9)
    if n == 1:
        "restored"
    return
"#,r#"default n = 1
label outer(n):
    call inner
    return
label inner:
    if n == 9:
        "inherited"
    return
"#,""=>"inherited\nrestored\n");

example!(#[ignore="menu set hides an earlier choice"] menu_set,r#"label start:
    menu:
        set seen
        "First":
            "first"
        "Second":
            "second"
    menu:
        set seen
        "First":
            "first"
        "Second":
            "second"
    return
"#,"default seen = set()\n","1\n1\n"=>"1. First\n2. Second\n> first\n1. Second\n> second\n","2\n1\n"=>"1. First\n2. Second\n> second\n1. First\n> first\n");

example!(#[ignore="call from stable return site"] call_from,r#"label start:
    call helper from after_helper
    "resumed"
    return
"#,"label helper:\n    \"called\"\n    return\n",""=>"called\nresumed\n");
