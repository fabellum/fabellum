// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

branch!(
    custom_metadata,
    "",
    "    $ renpy.save('a', extra_json={'chapter':3}, include_screenshot=False)\n",
    "renpy.slot_json('a')['chapter'] == 3"
);
branch!(
    json_callback,
    "init python:\n    def stamp(info):\n        info['chapter'] = 7\n    config.save_json_callbacks.append(stamp)\n",
    "    $ renpy.save('a', include_screenshot=False)\n",
    "renpy.slot_json('a')['chapter'] == 7"
);
branch!(
    metadata_override,
    "init python:\n    def stamp(info):\n        info['chapter'] = 7\n    config.save_json_callbacks.append(stamp)\n",
    "    $ renpy.save('a', extra_json={'chapter':8}, include_screenshot=False)\n",
    "renpy.slot_json('a')['chapter'] == 8"
);
branch!(
    copy_independent,
    "",
    r"    $ renpy.save('src', 'first', include_screenshot=False)
    $ renpy.copy_save('src','dst')
    $ renpy.save('src','second',include_screenshot=False)
",
    "renpy.slot_json('dst')['_save_name'] == 'first' and renpy.slot_json('src')['_save_name'] == 'second'"
);
branch!(
    rename,
    "",
    r"    $ renpy.save('src','original',include_screenshot=False)
    $ renpy.rename_save('src','dst')
",
    "not renpy.can_load('src') and renpy.slot_json('dst')['_save_name'] == 'original'"
);
branch!(
    copy_missing,
    "",
    "    $ renpy.copy_save('ghost','dst')\n",
    "not renpy.can_load('dst')"
);
branch!(
    rename_missing,
    "",
    "    $ renpy.rename_save('ghost','dst')\n",
    "not renpy.can_load('dst')"
);
branch!(
    slot_order,
    "",
    r"    $ renpy.save('slot-2',include_screenshot=False)
    $ renpy.save('slot-10',include_screenshot=False)
    $ renpy.save('unrelated',include_screenshot=False)
",
    "renpy.list_slots('slot-') == ['slot-10','slot-2']"
);
branch!(
    timestamp,
    "",
    r"    $ renpy.save('slot-a',include_screenshot=False)
    $ stamp = renpy.slot_mtime('slot-a')
    $ renpy.unlink_save('slot-a')
",
    "stamp > 0 and renpy.slot_mtime('slot-a') is None"
);
branch!(
    read_without_load,
    "default tokens = 2\n",
    r"    $ tokens = 7
    $ renpy.save('slot-a',include_screenshot=False)
    $ tokens = 11
    $ data = renpy.get_save_data('slot-a')
",
    "data['tokens'] == 7 and tokens == 11"
);
