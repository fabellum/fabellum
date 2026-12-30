// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

branch!(
    phase,
    "init python:\n    early = renpy.is_init_phase()\n",
    "",
    "early and not renpy.is_init_phase()"
);
branch!(
    context_depth,
    "init python:\n    def level():\n        return renpy.context_nesting_level()\n",
    r"    $ before = level()
    $ inside = renpy.invoke_in_new_context(level)
",
    "inside == before + 1 and level() == before"
);
branch!(
    relative_filename,
    "",
    "    $ location = renpy.get_filename_line()\n",
    "location[0].endswith('script.rpy') and location[1] == 2"
);
branch!(
    dynamic_binding,
    "default score = 9\nlabel scoped:\n    $ renpy.dynamic('score')\n    $ score = 2\n    return score\n",
    "    call scoped\n",
    "score == 9 and _return == 2"
);
branch!(
    dynamic_keyword,
    "default score = 9\nlabel scoped:\n    $ renpy.dynamic(score=3)\n    return score\n",
    "    call scoped\n",
    "score == 9 and _return == 3"
);
branch!(
    named_dynamic,
    "default vault.gold = 9\nlabel scoped:\n    $ renpy.dynamic('vault.gold')\n    $ vault.gold = 5\n    return vault.gold\n",
    "    call scoped\n",
    "vault.gold == 9 and _return == 5"
);
branch!(
    return_stack,
    "label inner:\n    return len(renpy.get_return_stack())\n",
    "    $ depth = len(renpy.get_return_stack())\n    call inner\n",
    "_return == depth + 1 and len(renpy.get_return_stack()) == depth"
);
branch!(
    nested_return,
    "label outer:\n    call inner\n    return _return * 3\nlabel inner:\n    return 7\n",
    "    call outer\n",
    "_return == 21"
);
branch!(
    new_context_return,
    "label sub:\n    return 17\n",
    "    $ answer = renpy.call_in_new_context('sub')\n",
    "answer == 17"
);
branch!(
    nested_dynamic,
    "default n = 1\nlabel outer:\n    $ renpy.dynamic(n=2)\n    call inner\n    return n * 10 + _return\nlabel inner:\n    $ renpy.dynamic(n=3)\n    return n\n",
    "    call outer\n",
    "n == 1 and _return == 23"
);
