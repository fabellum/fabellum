// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

example!(computed_path,r#"label start:
    play music theme + ".ogg"
    play sound "tap.wav"
    stop music
    return
"#,"default theme = \"night\"\n",""=>"[music: night.ogg]\n[sound: tap.wav]\n[music: stop]\n");

example!(#[ignore="dictionary track lookup at play time"] track_mapping,r#"label start:
    play music tracks[period]
    $ period = "night"
    play music tracks[period]
    return
"#,r#"define tracks = {"day":"sun.ogg", "night":"moon.ogg"}
default period = "day"
"#,""=>"[music: sun.ogg]\n[music: moon.ogg]\n");

example!(#[ignore="conditional track expression"] conditional_sound,r#"label start:
    play sound ("win.wav" if won else "lose.wav")
    $ won = True
    play sound ("win.wav" if won else "lose.wav")
    return
"#,"default won = False\n",""=>"[sound: lose.wav]\n[sound: win.wav]\n");

example!(#[ignore="init python audio constant"] init_audio,r"label start:
    play music intro
    return
","init python:\n    intro = \"intro.ogg\"\n",""=>"[music: intro.ogg]\n");

example!(#[ignore="voice expression"] voice_name,r#"label start:
    voice ("lines/" + take + ".ogg")
    "Ready"
    return
"#,"default take = \"one\"\n",""=>"[voice: lines/one.ogg]\nReady\n");

example!(#[ignore="keep active music when if_changed matches"] music_if_changed,r#"label start:
    play music "a.ogg"
    play music "a.ogg" if_changed
    play music "b.ogg" if_changed
    return
"#,"",""=>"[music: a.ogg]\n[music: b.ogg]\n");
