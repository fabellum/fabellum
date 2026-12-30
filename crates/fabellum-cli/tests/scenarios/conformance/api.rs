// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

branch!(
    label_lookup,
    "",
    "",
    "renpy.has_label('start') and not renpy.has_label('missing_label')"
);
branch!(
    module_lookup,
    "",
    "    $ import renpy.exports as engine_api\n",
    "engine_api.has_label('start')"
);
branch!(
    function_import,
    "",
    "    $ from renpy.exports import has_label as exists\n",
    "exists('start') and not exists('unknown')"
);
branch!(
    indirect_lookup,
    "",
    "    $ exists = getattr(renpy, 'has_' + 'label')\n",
    "exists('start')"
);
branch!(
    lookup_from_function,
    r"init python:
    def available(route):
        return renpy.has_label(route)
",
    "",
    "available('start') and not available('lost')"
);
branch!(
    label_set,
    "label secret_room:\n    return\n",
    "",
    "'secret_room' in renpy.get_all_labels() and 'start' in renpy.get_all_labels()"
);
branch!(
    store_shared,
    "default amount = 5\n",
    "    $ renpy.store.amount += 1\n",
    "amount == 6"
);
branch!(
    store_import,
    "default amount = 5\n",
    "    $ import store as state\n    $ state.amount += 1\n",
    "amount == 6"
);
branch!(
    store_from_function,
    r"init python:
    def spend(n):
        import store
        store.amount -= n
default amount = 10
",
    "    $ spend(4)\n",
    "amount == 6"
);
branch!(
    missing_member,
    "",
    "",
    "getattr(renpy, 'fbl_absent_member', 7) == 7"
);
branch!(
    unknown_attribute_error,
    "",
    r"    python:
        try:
            renpy.fbl_absent_member()
        except AttributeError:
            caught = True
        else:
            caught = False
",
    "caught"
);
branch!(
    missing_argument,
    "",
    r"    python:
        try:
            renpy.has_label()
        except TypeError:
            caught = True
        else:
            caught = False
",
    "caught"
);

example!(ordered_say,r#"label start:
    "Before"
    $ renpy.say(None, "Middle")
    "After"
    return
"#,"",""=>"Before\nMiddle\nAfter\n");
example!(dynamic_say,r#"label start:
    $ speak = getattr(renpy, "say")
    $ speak("Ada", "Hello")
    return
"#,"",""=>"Ada: Hello\n");
example!(callable_speaker,r#"label start:
    $ guide("Hello")
    return
"#,"define guide = Character(\"Ada\")\n",""=>"Ada: Hello\n");
example!(say_loop,r#"label start:
    python:
        for i in range(3):
            renpy.say(None, "Step " + str(i))
    "Done"
    return
"#,"",""=>"Step 0\nStep 1\nStep 2\nDone\n");
example!(pause_resume,r#"label start:
    $ n += 1
    $ renpy.pause(0.01)
    $ n += 2
    if n == 3:
        "once"
    return
"#,"default n = 0\n",""=>"once\n");
example!(jump_ends_block,r#"label start:
    python:
        renpy.jump("destination")
        renpy.say(None, "unreachable")
    "wrong"
    return
label destination:
    "arrived"
    return
"#,"",""=>"arrived\n");
example!(jump_finally,r#"label start:
    python:
        try:
            renpy.jump("destination")
        finally:
            total += 4
    "wrong"
    return
label destination:
    if total == 4:
        "clean"
    return
"#,"default total = 0\n",""=>"clean\n");
example!(dynamic_jump,r#"label start:
    $ route = "dest" + "ination"
    $ getattr(renpy, "jump")(route)
    "wrong"
    return
label destination:
    "arrived"
    return
"#,"",""=>"arrived\n");
example!(call_resumes_after_statement,r#"label start:
    python:
        renpy.call("sub")
        renpy.say(None, "unreachable")
    "back"
    return
label sub:
    "inside"
    return
"#,"",""=>"inside\nback\n");
example!(call_keyword_result,r#"label start:
    $ renpy.call("sum_cost", price=3)
    if _return == 6:
        "six"
    return
label sum_cost(price=1):
    return price * 2
"#,"",""=>"six\n");
example!(call_stack,r#"label start:
    $ depth = renpy.call_stack_depth()
    call child
    if renpy.call_stack_depth() == depth:
        "back"
    return
label child:
    if renpy.call_stack_depth() == depth + 1:
        "inside"
    return
"#,"",""=>"inside\nback\n");
example!(python_menu,r#"label start:
    $ route = renpy.display_menu([("Door", 11), ("Window", 22)])
    if route == 11:
        "opened"
    elif route == 22:
        "escaped"
    return
"#,"","1\n"=>"1. Door\n2. Window\n> opened\n","2\n"=>"1. Door\n2. Window\n> escaped\n");
example!(route_with_label_guard,r#"label start:
    menu:
        "Hidden" if renpy.has_label("absent"):
            "wrong"
        "Enter" if renpy.has_label("inside"):
            $ renpy.jump("inside")
    return
label inside:
    "ok"
    return
"#,"","1\n"=>"1. Enter\n> ok\n");
branch!(
    package_exports,
    "",
    "    $ import renpy as package\n",
    "package.exports.has_label('start')"
);
branch!(
    store_namespace,
    "",
    "    $ from store import renpy as sdk_api\n",
    "sdk_api.has_label('start')"
);
