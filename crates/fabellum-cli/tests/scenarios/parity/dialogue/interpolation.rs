// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>
example!(#[ignore = "escaped and live brackets"] escaped_and_live,r#"label start:
    "[[hero] / [hero]"
    $ hero = "Ren"
    "[hero] / [[hero]"
    return
"#,"default hero = \"Kai\"\n",""=>"[hero] / Kai\nRen / [hero]\n");

example!(#[ignore = "recompute expression after return"] expression_after_call,r#"label start:
    "Total [score * 2]"
    call earn
    "Total [score * 2]"
    return
"#,"default score = 1\nlabel earn:\n    $ score += 2\n    return\n",""=>"Total 2\nTotal 6\n");

example!(#[ignore = "label parameter interpolation"] parameter_scope,r#"label start:
    call name_card("Mika")
    "Home [who]"
    return
"#,r#"default who = "Sora"
label name_card(who):
    "Away [who]"
    return
"#,""=>"Away Mika\nHome Sora\n");

example!(#[ignore = "Unicode indexing"] index_expression,r#"label start:
    "First [word[0]], last [word[-1]]"
    return
"#,"default word = \"Луна\"\n",""=>"First Л, last а\n");

example!(#[ignore = "case conversion flags"] case_flags,r#"label start:
    "[word!u] [word!l] [word!c]"
    "[word!cl] [word!lc]"
    return
"#,"default word = \"mIxEd\"\n",""=>"MIXED mixed MIxEd\nMixed Mixed\n");

example!(#[ignore = "quote formatting tags"] quoted_markup,r#"label start:
    "Raw [value!q]"
    "Styled [value]"
    return
"#,"default value = \"{b}B{/b}\"\n",""=>"Raw {b}B{/b}\nStyled B\n");

example!(#[ignore = "explicit recursive interpolation"] recursive_expansion,r#"label start:
    "[template]"
    "[template!i]"
    $ count = 4
    "[template!i]"
    return
"#,r#"default count = 3
default template = "Items: [count]"
"#,""=>"Items: [count]\nItems: 3\nItems: 4\n");

example!(#[ignore = "decimal and integer formatting"] fixed_precision,r#"label start:
    "[price:.2f] / [coins:04d]"
    return
"#,"default price = 3.5\ndefault coins = 9\n",""=>"3.50 / 0009\n");

example!(#[ignore = "interpolated menu price"] menu_values,r#"label start:
    menu:
        "Pay [cost]":
            $ cash -= cost
        "Skip":
            pass
    "Left [cash]"
    return
"#,"default cash = 10\ndefault cost = 4\n","1\n"=>"1. Pay 4\n2. Skip\n> Left 6\n","2\n"=>"1. Pay 4\n2. Skip\n> Left 10\n");

example!(#[ignore = "interpolate selected route"] branch_updates,r#"label start:
    menu:
        "Sea":
            $ city = "Nice"
        "Hill":
            $ city = "Bern"
    "To [city]!"
    return
"#,"default city = \"home\"\n","1\n"=>"1. Sea\n2. Hill\n> To Nice!\n","2\n"=>"1. Sea\n2. Hill\n> To Bern!\n");

example!(#[ignore = "screen parameter substitution"] screen_textbuttons,r#"label start:
    call screen pay(5)
    if _return == 5:
        "Paid"
    else:
        "Kept"
    return
"#,r#"screen pay(cost):
    textbutton "Pay [cost]" action Return(cost)
    textbutton "Skip" action Return(0)
"#,"1\n"=>"1. Pay 5\n2. Skip\n> Paid\n","2\n"=>"1. Pay 5\n2. Skip\n> Kept\n");
