// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

branch!(
    set_and_select,
    "default points = 2\n",
    r"    $ edit = SetVariable('points', 8)
    $ before = renpy.is_selected(edit)
    $ renpy.run(edit)
",
    "not before and points == 8 and renpy.is_selected(edit)"
);
branch!(
    ordered_actions,
    "default score = 0\n",
    "    $ renpy.run([SetVariable('score', 5), IncrementVariable('score', -2)])\n",
    "score == 3"
);
branch!(
    toggle_twice,
    "default flag = False\n",
    r"    $ switch = ToggleVariable('flag')
    $ renpy.run(switch)
    $ first = flag
    $ renpy.run(switch)
",
    "first and not flag"
);
branch!(
    toggle_values,
    "default mode_name = 'day'\n",
    "    $ renpy.run(ToggleVariable('mode_name', 'night', 'day'))\n",
    "mode_name == 'night'"
);
branch!(
    cycle_wrap,
    "default index_value = 3\n",
    "    $ renpy.run(CycleVariable('index_value', [1,2,3]))\n",
    "index_value == 1"
);
branch!(
    reverse_cycle,
    "default index_value = 1\n",
    "    $ renpy.run(CycleVariable('index_value', [1,2,3], reverse=True))\n",
    "index_value == 3"
);
branch!(
    cycle_disabled,
    "default index_value = 3\n",
    "",
    "not renpy.is_sensitive(CycleVariable('index_value',[1,2,3],loop=False))"
);
branch!(
    dict_set,
    "default items_map = {'n':2}\n",
    "    $ renpy.run(SetDict(items_map, 'm', 9))\n",
    "items_map == {'n':2,'m':9}"
);
branch!(
    dict_increment,
    "default items_map = {'n':2}\n",
    "    $ renpy.run(IncrementDict(items_map, 'n', 4))\n",
    "items_map['n'] == 6"
);
branch!(
    dict_toggle,
    "default flags = {'gate':True}\n",
    "    $ renpy.run(ToggleDict(flags, 'gate'))\n",
    "not flags['gate']"
);
branch!(
    membership,
    "default bag = set()\n",
    r"    $ renpy.run(AddToSet(bag, 'key'))
    $ has_key = 'key' in bag
    $ renpy.run(RemoveFromSet(bag, 'key'))
",
    "has_key and not bag"
);
branch!(
    toggle_membership,
    "default bag = set()\n",
    r"    $ flip = ToggleSetMembership(bag, 4)
    $ renpy.run(flip)
    $ added = 4 in bag
    $ renpy.run(flip)
",
    "added and not bag"
);
branch!(
    function_arguments,
    "init python:\n    def cost(n, fee=1):\n        return n + fee\n",
    "    $ total = renpy.run(Function(cost, 3, fee=7))\n",
    "total == 10"
);
branch!(
    mixed_selection,
    "default points = 5\n",
    "",
    "renpy.is_selected([SetVariable('points',3),SetVariable('points',5)]) and not renpy.is_selected(SetVariable('points',2))"
);
