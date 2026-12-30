// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

example!(literal_speakers,r#"label start:
    "Una" "First"
    "Narration"
    "李" "第二"
    return
"#,"",""=>"Una: First\nNarration\n李: 第二\n");

example!(#[ignore = "omit unnamed character"] anonymous_character,r#"label start:
    thought "Inside"
    "Outside"
    return
"#,"define thought = Character(None)\n",""=>"Inside\nOutside\n");

example!(#[ignore = "string-valued speaker expression"] string_speaker,r#"label start:
    pilot "Landing"
    $ pilot = "Ren"
    pilot "Landed"
    return
"#,"default pilot = \"Kai\"\n",""=>"Kai: Landing\nRen: Landed\n");

example!(#[ignore = "dynamic character name"] dynamic_name,r#"label start:
    guide "Hello"
    $ identity = "Ира"
    guide "Again"
    return
"#,r#"default identity = "???"
define guide = Character("identity", dynamic=True)
"#,""=>"???: Hello\nИра: Again\n");

example!(#[ignore = "interpolated name"] interpolated_name,r#"label start:
    radio "One"
    $ station = 2
    radio "Two"
    return
"#,r#"default station = 1
define radio = Character("Base [station]")
"#,""=>"Base 1: One\nBase 2: Two\n");

example!(#[ignore = "conditional character"] speaker_condition,r#"label start:
    gate "Invisible"
    $ audible = True
    gate "Visible"
    $ audible = False
    gate "Hidden"
    "End"
    return
"#,r#"default audible = False
define gate = Character("gate", condition="audible")
"#,""=>"gate: Visible\nEnd\n");

example!(#[ignore = "who prefix and suffix"] name_affixes,r#"label start:
    pilot "Ready"
    return
"#,r#"define pilot = Character("pilot", who_prefix="<", who_suffix=">")
"#,""=>"<pilot>: Ready\n");

example!(#[ignore = "what prefix and suffix"] speech_affixes,r#"label start:
    pilot "Ready"
    "Outside"
    return
"#,r#"define pilot = Character("pilot", what_prefix="«", what_suffix="»")
"#,""=>"pilot: «Ready»\nOutside\n");

example!(#[ignore = "character kind inheritance"] inherited_voice_style,r#"label start:
    echo "First"
    base "Second"
    return
"#,r#"define base = Character("base", what_prefix="(", what_suffix=")")
define echo = Character("echo", kind=base, what_suffix="!)")
"#,""=>"echo: (First!)\nbase: (Second)\n");

example!(#[ignore = "character-aware extend"] alternating_extensions,r#"label start:
    a "North"
    extend "!"
    b "South"
    extend "?"
    "Quiet"
    extend "..."
    return
"#,r#"define a = Character("a")
define b = Character("b")
"#,""=>"a: North!\nb: South?\nQuiet...\n");

example!(#[ignore = "narrator override"] custom_narrator,r#"label start:
    "Once"
    p "Hello"
    "End"
    return
"#,r#"define narrator = Character(None, what_prefix="(", what_suffix=")")
define p = Character("p")
"#,""=>"(Once)\np: Hello\n(End)\n");
