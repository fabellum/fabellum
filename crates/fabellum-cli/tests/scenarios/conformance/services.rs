// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

branch!(
    audio_channels,
    "",
    "",
    "renpy.music.channel_defined('music') and renpy.music.channel_defined('sound') and not renpy.music.channel_defined('missing_channel')"
);
branch!(
    silent_music,
    "",
    "",
    "renpy.music.get_playing() is None and not renpy.music.is_playing()"
);
branch!(
    channel_pause,
    "",
    r"    $ renpy.music.set_pause(True, channel='music')
    $ paused = renpy.music.get_pause(channel='music')
    $ other = renpy.music.get_pause(channel='sound')
    $ renpy.music.set_pause(False)
",
    "paused and not other and not renpy.music.get_pause()"
);
branch!(
    registered_channel,
    "init python:\n    renpy.music.register_channel('rainfall', mixer='sfx', loop=True)\n",
    "",
    "renpy.music.channel_defined('rainfall')"
);
branch!(
    mark_audio,
    "",
    r"    $ renpy.mark_audio_unseen('sample.ogg')
    $ first = renpy.seen_audio('sample.ogg')
    $ renpy.mark_audio_seen('sample.ogg')
    $ second = renpy.seen_audio('sample.ogg')
    $ renpy.mark_audio_unseen('sample.ogg')
",
    "not first and second and not renpy.seen_audio('sample.ogg')"
);
branch!(
    mark_label,
    "label elsewhere:\n    return\n",
    r"    $ renpy.mark_label_seen('elsewhere')
    $ seen_before = renpy.seen_label('elsewhere')
    $ renpy.mark_label_unseen('elsewhere')
",
    "seen_before and not renpy.seen_label('elsewhere')"
);
branch!(
    mark_image,
    "image ruby happy = Solid('#f00')\n",
    r"    $ renpy.mark_image_seen('ruby happy')
    $ was_seen = renpy.seen_image('ruby happy')
    $ renpy.mark_image_unseen('ruby happy')
",
    "was_seen and not renpy.seen_image('ruby happy')"
);
branch!(
    image_registry,
    "image ruby happy = Solid('#f00')\n",
    "",
    "renpy.has_image('ruby happy', exact=True) and not renpy.has_image('ruby sad', exact=True)"
);
branch!(
    showing_attributes,
    "image ruby happy = Solid('#f00')\nimage ruby sad = Solid('#0f0')\n",
    r"    $ renpy.show('ruby happy')
    $ first = renpy.showing('ruby happy')
    $ renpy.show('ruby sad')
",
    "first and renpy.showing('ruby sad') and not renpy.showing('ruby happy')"
);
branch!(
    hide_tag,
    "image ruby happy = Solid('#f00')\n",
    r"    $ renpy.show('ruby happy')
    $ shown = 'ruby' in renpy.get_showing_tags()
    $ renpy.hide('ruby')
",
    "shown and 'ruby' not in renpy.get_showing_tags()"
);
branch!(
    scene_layers,
    "image ruby = Solid('#f00')\nimage jade = Solid('#0f0')\n",
    r"    $ renpy.show('ruby', layer='master')
    $ renpy.show('jade', layer='screens')
    $ renpy.scene(layer='master')
",
    "not renpy.showing('ruby', layer='master') and renpy.showing('jade', layer='screens')"
);
branch!(
    show_alias,
    "image ruby = Solid('#f00')\n",
    r"    $ renpy.show('ruby', tag='actor')
",
    "'actor' in renpy.get_showing_tags() and 'ruby' not in renpy.get_showing_tags()"
);
branch!(
    screen_registry,
    "screen panel():\n    text \"Hello\"\n",
    "",
    "renpy.has_screen('panel') and not renpy.has_screen('absent_panel')"
);
branch!(
    screen_lifetime,
    "screen panel():\n    text \"Hello\"\n",
    r"    $ renpy.show_screen('panel')
    $ exists = renpy.get_screen('panel') is not None
    $ renpy.hide_screen('panel', immediately=True)
",
    "exists and renpy.get_screen('panel') is None"
);
branch!(
    call_screen_return,
    "screen offer(cost):\n    timer 0.05 action Return(cost + 1)\n",
    "    $ price = renpy.call_screen('offer', 7)\n",
    "price == 8 and renpy.get_screen('offer') is None"
);
branch!(
    screen_callback,
    "default points = 1\nscreen award():\n    timer 0.05 action [SetVariable('points', 4), Return(8)]\n",
    "    $ prize = renpy.call_screen('award')\n",
    "points == 4 and prize == 8"
);
branch!(
    nested_screen,
    "screen subcard(n):\n    timer 0.05 action Return(n * 2)\nscreen card(n):\n    use subcard(n + 1)\n",
    "    $ answer = renpy.call_screen('card', 5)\n",
    "answer == 12"
);
branch!(
    screen_local_state,
    "screen counter_panel():\n    default n = 1\n    timer 0.05 action SetScreenVariable('n', 7)\n    timer 0.2 action Return(n)\n",
    "    $ answer = renpy.call_screen('counter_panel')\n",
    "answer == 7"
);
branch!(
    screen_action_function,
    "init python:\n    def score_for(n):\n        return n * 3\nscreen score_card():\n    timer 0.05 action Function(score_for, 4)\n",
    "    $ answer = renpy.call_screen('score_card')\n",
    "answer == 12"
);
branch!(
    random_choice,
    "",
    "    $ selected = renpy.random.choice(['only'])\n",
    "selected == 'only' and renpy.random.randint(4,4) == 4"
);
