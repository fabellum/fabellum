// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

branch!(
    screen_doc,
    r#"screen info():
    """Panel help"""
    text "Info"
"#,
    "",
    "renpy.get_screen_docstring('info').strip() == 'Panel help' and renpy.get_screen_docstring('missing_panel') is None"
);
branch!(
    keyword_parameter,
    "screen compute(n=1):\n    timer 0.05 action Return(n)\n",
    "    $ value = renpy.call_screen('compute', n=7)\n",
    "value == 7"
);
branch!(
    default_parameter,
    "screen compute(n=3):\n    timer 0.05 action Return(n)\n",
    "    $ value = renpy.call_screen('compute')\n",
    "value == 3"
);
branch!(
    conditional_timer,
    "screen path(flag):\n    if flag:\n        timer 0.05 action Return(1)\n    else:\n        timer 0.05 action Return(2)\n",
    "    $ a = renpy.call_screen('path', True)\n    $ b = renpy.call_screen('path', False)\n",
    "a == 1 and b == 2"
);
branch!(
    parameter_shadow,
    "default price = 3\nscreen offer(price):\n    timer 0.05 action Return(price)\n",
    "    $ selected = renpy.call_screen('offer', 9)\n",
    "selected == 9 and price == 3"
);
branch!(
    action_list,
    "default count = 0\nscreen offer():\n    timer 0.05 action [SetVariable('count', 5), IncrementVariable('count', 3), Return(1)]\n",
    "    $ chosen = renpy.call_screen('offer')\n",
    "chosen == 1 and count == 8"
);
branch!(
    show_hide,
    "screen panel():\n    text 'Here'\n",
    r"    $ renpy.run(Show('panel'))
    $ visible = renpy.get_screen('panel') is not None
    $ renpy.run(Hide('panel', immediately=True))
",
    "visible and renpy.get_screen('panel') is None"
);
branch!(
    screen_tag,
    "screen first_panel():\n    tag card\n    text 'A'\nscreen second_panel():\n    tag card\n    text 'B'\n",
    r"    $ renpy.show_screen('first_panel')
    $ first = renpy.get_screen('card')
    $ renpy.show_screen('second_panel')
    $ second = renpy.get_screen('card')
",
    "first is not None and second is not None and first is not second"
);
