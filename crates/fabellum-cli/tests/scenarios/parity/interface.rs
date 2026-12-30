// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

example!(quoted_hash,r#"label start:
    "Blue #3" # ignored
    "夜"
    return
"#,"",""=>"Blue #3\n夜\n");

example!(#[ignore="interpolation after mutation"] interpolation,r#"label start:
    "Score [points]"
    $ points += 2
    "Score [points]"
    return
"#,"default points = 3\n",""=>"Score 3\nScore 5\n");

example!(#[ignore="embedded expressions and formatting"] formatted_text,r#"label start:
    "Total [points + 1:04d]"
    return
"#,"default points = 8\n",""=>"Total 0009\n");

example!(literal_brackets,r#"label start:
    "[[name] {{b}"
    return
"#,"",""=>"[name] {b}\n");

example!(#[ignore="character display name"] speaker_name,r#"label start:
    m "Hi"
    return
"#,"define m = Character(\"Mira\")\n",""=>"Mira: Hi\n");

example!(#[ignore="explicit translation unit and language switch"] translated_block,r#"label start:
    $ renpy.change_language("test")
    "Hello" id greeting
    "Fallback"
    return
"#,r#"translate test greeting:
    "Привет"
    "Мир"
"#,""=>"Привет\nМир\nFallback\n");

example!(#[ignore="translated option retains its target"] translated_choice,r#"label start:
    $ renpy.change_language("test")
    menu:
        "Open":
            "ok"
        "Close":
            "cancel"
    return
"#,r#"translate test strings:
    old "Open"
    new "Открыть"
    old "Close"
    new "Закрыть"
"#,"1\n"=>"1. Открыть\n2. Закрыть\n> ok\n","2\n"=>"1. Открыть\n2. Закрыть\n> cancel\n");

example!(screen_parameter_collision,r#"label start:
    call screen select_value(20)
    if x == 70 and _return == 20:
        "preserved"
    return
"#,r#"default x = 70
screen select_value(x):
    textbutton "Choose" action Return(x)
"#,"1\n"=>"1. Choose\n> preserved\n");

example!(#[ignore="screen use and parameter forwarding"] screen_use,r#"label start:
    call screen outer(8)
    if _return == 8:
        "nested"
    return
"#,r#"screen inner(n):
    textbutton "Pick" action Return(n)
screen outer(n):
    use inner(n)
"#,"1\n"=>"1. Pick\n> nested\n");

example!(#[ignore="ordered action list"] action_list,r#"label start:
    call screen pick()
    if points == 4 and _return == "ok":
        "committed"
    return
"#,r#"default points = 1
screen pick():
    textbutton "Pick" action [SetVariable("points", 4), Return("ok")]
"#,"1\n"=>"1. Pick\n> committed\n");

example!(#[ignore="screen for loop and captured choice"] screen_iteration,r#"label start:
    call screen pick()
    if _return == "Blue":
        "blue"
    return
"#,r#"screen pick():
    for item in ["Red", "Blue"]:
        textbutton item action Return(item)
"#,"2\n"=>"1. Red\n2. Blue\n> blue\n");
