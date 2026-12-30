// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

example!(sound_interrupt,r#"label start:
    play music "loop.ogg"
    play sound "tap.wav"
    stop sound
    play sound "bell.wav"
    stop music
    "End"
    return
"#,"",""=>"[music: loop.ogg]\n[sound: tap.wav]\n[sound: stop]\n[sound: bell.wav]\n[music: stop]\nEnd\n");

example!(music_per_route,r#"label start:
    menu:
        "A":
            $ theme = "red.ogg"
        "B":
            $ theme = "blue.ogg"
    play music theme
    "Listen"
    stop music
    return
"#,"default theme = \"unused.ogg\"\n",
"1\n"=>"1. A\n2. B\n> [music: red.ogg]\nListen\n[music: stop]\n",
"2\n"=>"1. A\n2. B\n> [music: blue.ogg]\nListen\n[music: stop]\n");

example!(voice_per_line,r#"label start:
    voice "first.ogg"
    "First"
    "Quiet"
    voice "last.ogg"
    "Last"
    return
"#,"",""=>"[voice: first.ogg]\nFirst\nQuiet\n[voice: last.ogg]\nLast\n");

example!(#[ignore = "named assets in the audio store"] audio_namespace,r#"label start:
    play music theme
    play sound alert
    "Played"
    return
"#,r#"define audio.theme = "music/theme.ogg"
define audio.alert = "sounds/alert.wav"
"#,""=>"[music: music/theme.ogg]\n[sound: sounds/alert.wav]\nPlayed\n");

example!(repeated_effect,r#"label start:
    play sound "tap.wav"
    "First"
    play sound "tap.wav"
    "Second"
    return
"#,"",""=>"[sound: tap.wav]\nFirst\n[sound: tap.wav]\nSecond\n");

example!(#[ignore = "if_changed after stopping playback"] stop_then_restart,r#"label start:
    play music "a.ogg"
    "One"
    stop music
    play music "a.ogg" if_changed
    "Two"
    return
"#,"",""=>"[music: a.ogg]\nOne\n[music: stop]\n[music: a.ogg]\nTwo\n");

example!(unicode_audio_paths,r#"label start:
    play music "夜 #1.ogg" # title
    play sound "звук 2.wav"
    "End"
    return
"#,"",""=>"[music: 夜 #1.ogg]\n[sound: звук 2.wav]\nEnd\n");

example!(#[ignore = "renpy.music channel controls"] python_playback,r#"label start:
    $ renpy.music.play("day.ogg", channel="music")
    $ renpy.music.play("rain.wav", channel="sound")
    $ renpy.music.stop(channel="sound")
    "Still playing"
    $ renpy.music.stop(channel="music")
    return
"#,"",""=>"[music: day.ogg]\n[sound: rain.wav]\n[sound: stop]\nStill playing\n[music: stop]\n");

example!(#[ignore = "conditional voice path"] conditional_voice,r#"label start:
    voice ("a.ogg" if night else "b.ogg")
    "Day"
    $ night = True
    voice ("a.ogg" if night else "b.ogg")
    "Night"
    return
"#,"default night = False\n",""=>"[voice: b.ogg]\nDay\n[voice: a.ogg]\nNight\n");

example!(track_from_label,r#"label start:
    call listen("intro.ogg")
    play music track
    "Home"
    return
"#,r#"default track = "home.ogg"
label listen(track):
    play music track
    "Away"
    return
"#,""=>"[music: intro.ogg]\nAway\n[music: home.ogg]\nHome\n");

#[test]
fn fade_durations_reach_the_game() {
    let game = super::build(
        "fade-events",
        r#"label start:
    play music "a.ogg" fadein 0.25
    play music "b.ogg" fadeout 0.5 fadein 1.25
    play sound "tap.wav"
    stop sound fadeout 0.125
    stop music fadeout 2.5
    play music "c.ogg"
    return
"#,
        "",
    );
    crate::scenarios::machine::check_protocol(game.0.path(), include_str!("fades.rs.txt"));
}
