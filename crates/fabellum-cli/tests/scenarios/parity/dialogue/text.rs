// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

example!(#[ignore = "collapsed and escaped spaces"] adjacent_spaces,r#"label start:
    "two   words"
    "two\ \ words"
    return
"#,"",""=>"two words\ntwo  words\n");

example!(escaped_newline,r#"label start:
    "First\nSecond"
    "Literal \\n"
    return
"#,"",""=>"First\nSecond\nLiteral \\n\n");

example!(escaped_quotes,r##"label start:
    'It\'s "late".'
    "A \"#\" marker." # not displayed
    return
"##,"",""=>"It's \"late\".\nA \"#\" marker.\n");

example!(unicode_forms,r#"label start:
    "\u00e9"
    "e\u0301"
    "\U0001F680"
    return
"#,"",""=>"é\ne\u{301}\n🚀\n");

example!(multilingual_lines,r#"label start:
    "旅の始まり"
    "الليل"
    "Привет, мир!"
    "👩‍🚀"
    return
"#,"",""=>"旅の始まり\nالليل\nПривет, мир!\n👩‍🚀\n");

example!(quoted_literals,r#"label start:
    "{{color=#ff0000}red{{/color}"
    "[[2 + 3] [[name]"
    return
"#,"",""=>"{color=#ff0000}red{/color}\n[2 + 3] [name]\n");

example!(folded_line,r#"label start:
    "One
        two
        three"
    return
"#,"",""=>"One two three\n");

example!(#[ignore = "nested emphasis tags"] nested_formatting,r#"label start:
    "A{b}B{i}C{/i}D{/b}E"
    "Plain"
    return
"#,"",""=>"ABCDE\nPlain\n");

example!(#[ignore = "colour and size tags"] colour_and_size,r#"label start:
    "a{color=#00ff00}b{size=+8}c{/size}d{/color}e"
    return
"#,"",""=>"abcde\n");

example!(#[ignore = "visible text around pacing tags"] pacing_tags,r#"label start:
    "Start{w=0.01}end"
    "{cps=20}Slow{/cps} fast"
    return
"#,"",""=>"Startend\nSlow fast\n");

example!(#[ignore = "invisible menu context"] hidden_context,r#"label start:
    menu:
        "Open{#door}":
            "door"
        "Open{#file}":
            "file"
    return
"#,"","1\n"=>"1. Open\n2. Open\n> door\n","2\n"=>"1. Open\n2. Open\n> file\n");

example!(#[ignore = "formatted choices"] menu_markup,r#"label start:
    menu:
        "{b}Go{/b}":
            "go"
        "Stay":
            "stay"
    return
"#,"","1\n"=>"1. Go\n2. Stay\n> go\n","2\n"=>"1. Go\n2. Stay\n> stay\n");
