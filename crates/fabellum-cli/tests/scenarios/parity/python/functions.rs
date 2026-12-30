// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

branch!(
    #[ignore = "Ren'Py functions: local scope"]
    local_scope,
    r"init python:
    def adjust(score):
        score += 1
        return score
default score = 10
",
    "    $ updated = adjust(score)\n",
    "updated == 11 and score == 10"
);

branch!(
    #[ignore = "Ren'Py functions: keyword binding"]
    keyword_binding,
    r"init python:
    def quote_cost(n, unit=3, bonus=1):
        return n * unit - bonus
",
    "    $ low = quote_cost(3)\n    $ high = quote_cost(3, bonus=2, unit=5)\n",
    "low == 8 and high == 13"
);

branch!(
    #[ignore = "Ren'Py functions: global mutation"]
    global_mutation,
    r"init python:
    def grant(amount):
        global balance
        balance += amount
default balance = 2
",
    "    $ grant(3)\n    $ grant(4)\n",
    "balance == 9"
);

branch!(
    #[ignore = "Ren'Py functions: closed over value"]
    closed_over_value,
    r"init python:
    def grant(amount):
        def apply(points):
            return points + amount
        return apply
    small = grant(1)
    large = grant(8)
",
    "    $ total = small(large(2))\n",
    "total == 11"
);

branch!(
    #[ignore = "Ren'Py functions: recursive function"]
    recursive_function,
    r"init python:
    def triangular(n):
        if n <= 0:
            return 0
        return n + triangular(n - 1)
",
    "    $ total = triangular(4)\n",
    "total == 10"
);

branch!(
    #[ignore = "Ren'Py functions: short circuit calls"]
    short_circuit_calls,
    r"init python:
    def mark():
        global calls
        calls += 1
        return True
default calls = 0
",
    r"    $ first = False and mark()
    $ second = True or mark()
    $ third = True and mark()
",
    "calls == 1 and not first and second and third"
);

branch!(
    #[ignore = "Ren'Py functions: exception and cleanup"]
    exception_and_cleanup,
    "default counter = 0\n",
    r"    python:
        try:
            counter = 1 // 0
        except ZeroDivisionError:
            counter = 4
        finally:
            counter += 1
",
    "counter == 5"
);

branch!(
    #[ignore = "Ren'Py functions: stdlib alias"]
    stdlib_alias,
    "init python:\n    import math as numbers\n",
    "    $ root = numbers.isqrt(81)\n",
    "root == 9"
);

branch!(
    #[ignore = "Ren'Py functions: loop controls"]
    loop_controls,
    "default total = 0\n",
    r"    python:
        for i in range(1, 10):
            if i == 2:
                continue
            if i == 5:
                break
            total += i
",
    "total == 8"
);

example!(#[ignore = "Ren'Py functions: function menu guard"]
    function_menu_guard,r#"label start:
    menu:
        "Expensive" if affordable(8):
            "wrong"
        "Cheap" if affordable(3):
            $ coins -= 3
        "Skip":
            pass
    if coins == 1:
        "bought"
    elif coins == 4:
        "kept"
    return
"#,r"init python:
    def affordable(price):
        return coins >= price
default coins = 4
","1\n"=>"1. Cheap\n2. Skip\n> bought\n","2\n"=>"1. Cheap\n2. Skip\n> kept\n");
