// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

example!(jump_inside_call,r#"label start:
    call choose
    "home"
    return
"#,r#"label choose:
    menu:
        "Go":
            jump destination
        "Stay":
            return
    "wrong"
label destination:
    "arrived"
    return
"#,"1\n"=>"1. Go\n2. Stay\n> arrived\nhome\n","2\n"=>"1. Go\n2. Stay\n> home\n");

example!(#[ignore="expression arguments in nested calls"] nested_argument_restore,r#"label start:
    call visit(2)
    if n == 1:
        "global"
    return
"#,r#"default n = 1
label visit(n):
    call adjust(n + 1)
    if n == 2:
        "outer"
    return
label adjust(n):
    $ n += 1
    if n == 4:
        "inner"
    return
"#,""=>"inner\nouter\nglobal\n");

example!(#[ignore="keyword binding and omitted default"] keyword_order,r"label start:
    call pair(b=2, a=1)
    call pair(3)
    return
",r#"label pair(a, b=4):
    if a == 1 and b == 2:
        "named"
    elif a == 3 and b == 4:
        "default"
    return
"#,""=>"named\ndefault\n");

example!(early_return,r#"label start:
    call visit(False)
    "between"
    call visit(True)
    "end"
    return
"#,r#"label visit(allowed):
    if not allowed:
        return
    "allowed"
    return
"#,""=>"between\nallowed\nend\n");

example!(#[ignore="implicit transfer to next label"] fallthrough,r#"label start:
    call first
    "home"
    return
"#,r#"label first:
    "first"
label second:
    "second"
    return
"#,""=>"first\nsecond\nhome\n");

example!(duplicate_captions,r#"label start:
    menu:
        "Same":
            "first"
        "Same":
            "second"
    return
"#,"","1\n"=>"1. Same\n2. Same\n> first\n","2\n"=>"1. Same\n2. Same\n> second\n");

example!(empty_then_visible,r#"label start:
    menu:
        "Missing" if active:
            "wrong"
    menu:
        "First":
            "first"
        "Second":
            "second"
    return
"#,"default active = False\n","2\n"=>"1. First\n2. Second\n> second\n");

example!(#[ignore="jump to named menu"] named_menu,r#"label start:
    jump crossroads
    "wrong"
    menu crossroads:
        "North":
            "north"
        "South":
            "south"
    return
"#,"","1\n"=>"1. North\n2. South\n> north\n","2\n"=>"1. North\n2. South\n> south\n");

example!(global_mutation,r#"label start:
    call spend
    call spend
    if coins == 0:
        "empty"
    return
"#,r"default coins = 2
label spend:
    $ coins -= 1
    return
",""=>"empty\n");
