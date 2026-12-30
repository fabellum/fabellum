// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

branch!(
    literal_defaults,
    "default count = 0\ndefault open_gate = False\n",
    "    $ count += 3\n    $ open_gate = True\n",
    "open_gate and count == 3"
);

branch!(
    constant_and_state,
    "define reward = 4\ndefault score = 2\n",
    "    $ score += reward\n",
    "score == 6 and reward == 4"
);

branch!(
    #[ignore = "Ren'Py initialization: computed default"]
    computed_default,
    "define base_cost = 7\ndefault cost = base_cost * 2\n",
    "    $ cost -= 1\n",
    "cost == 13 and base_cost == 7"
);

branch!(
    #[ignore = "Ren'Py initialization: default order"]
    default_order,
    "default -10 seed_value = 3\ndefault 10 total = seed_value + 4\n",
    "",
    "total == 7"
);

branch!(
    #[ignore = "Ren'Py initialization: priorities reverse source"]
    priorities_reverse_source,
    "init 10 python:\n    marker += 7\ninit -10 python:\n    marker = 2\n",
    "",
    "marker == 9"
);

branch!(
    #[ignore = "Ren'Py initialization: init source order"]
    init_source_order,
    r"init python:
    trace_value = 2
init python:
    trace_value *= 3
init python:
    trace_value += 4
",
    "",
    "trace_value == 10"
);

example!(#[ignore = "Ren'Py initialization: file order"]
    file_order, r#"init python:
    trace_value = trace_value * 10 + 3
label start:
    if trace_value == 123:
        "ordered"
    else:
        "wrong"
    return
"#,r"init -5 python:
    trace_value = 1
init python:
    trace_value = trace_value * 10 + 2
",""=>"ordered\n");

example!(#[ignore = "Ren'Py initialization: offset is file local"]
    offset_is_file_local, r#"init python:
    trace_value = trace_value * 10 + 2
label start:
    if trace_value == 123:
        "ordered"
    else:
        "wrong"
    return
"#,r"init -20 python:
    trace_value = 1
init offset = 10
init python:
    trace_value = trace_value * 10 + 3
",""=>"ordered\n");

example!(defaults_once_per_game, r#"label start:
    call add_one
    call add_one
    if counter == 2:
        "fresh"
    else:
        "wrong"
    return
label add_one:
    $ counter += 1
    return
"#,"default counter = 0\n",""=>"fresh\n",""=>"fresh\n");

branch!(
    #[ignore = "Ren'Py initialization: named defaults"]
    named_defaults,
    "default red.points = 3\ndefault blue.points = 5\n",
    "    $ red.points += 2\n    $ blue.points -= 1\n",
    "red.points == 5 and blue.points == 4"
);

branch!(
    #[ignore = "Ren'Py initialization: named init"]
    named_init,
    r"init python in ledger:
    balance = 12
    def debit(price):
        global balance
        balance -= price
default balance = 99
",
    "    $ ledger.debit(5)\n",
    "balance == 99 and ledger.balance == 7"
);

branch!(
    #[ignore = "Ren'Py initialization: runtime store block"]
    runtime_store_block,
    "default stats.level = 2\ndefault level = 9\n",
    "    python in stats:\n        level += 3\n",
    "stats.level == 5 and level == 9"
);
