// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::super::{build_files, stdout_text};

macro_rules! localized {
    ($(#[$attr:meta])* $name:ident, $story:expr, [$($path:literal => $source:expr),+ $(,)?],
     $($input:literal => $expected:literal),+ $(,)?) => {
        $(#[$attr])*
        #[test]
        fn $name() {
            let game = build_files(concat!("translation-", stringify!($name)),
                &[("script.rpy", $story), $(($path, $source)),+]);
            $(assert_eq!(stdout_text(&game.play($input)), $expected, "input {:?}", $input);)+
        }
    };
}

localized!(inactive_catalog,r#"label start:
    menu:
        "Open":
            "ok"
        "Close":
            "cancel"
    return
"#,["tl/ru/choices.rpy"=>r#"translate ru strings:
    old "Open"
    new "Открыть"
"#,"tl/fr/choices.rpy"=>r#"translate fr strings:
    old "Open"
    new "Ouvrir"
"#],"1\n"=>"1. Open\n2. Close\n> ok\n","2\n"=>"1. Open\n2. Close\n> cancel\n");

localized!(#[ignore = "default language translations"] default_catalog,r#"label start:
    menu:
        "Yes":
            "agreed"
        "No":
            "refused"
    return
"#,["tl/None/choices.rpy"=>r#"translate None strings:
    old "Yes"
    new "Да"
    old "No"
    new "Нет"
"#],"1\n"=>"1. Да\n2. Нет\n> agreed\n","2\n"=>"1. Да\n2. Нет\n> refused\n");

localized!(#[ignore = "switch languages and restore default"] language_round_trip,r#"label start:
    $ renpy.change_language("ru")
    call ask
    $ renpy.change_language("fr")
    call ask
    $ renpy.change_language(None)
    call ask
    return
label ask:
    menu:
        "Next":
            "ok"
    return
"#,["tl/fr/menu.rpy"=>r#"translate fr strings:
    old "Next"
    new "Suite"
"#,"tl/ru/menu.rpy"=>r#"translate ru strings:
    old "Next"
    new "Дальше"
"#],"1\n1\n1\n"=>"1. Дальше\n> ok\n1. Suite\n> ok\n1. Next\n> ok\n");

localized!(#[ignore = "merge partial menus across files"] partial_menu,r#"label start:
    $ renpy.change_language("ru")
    menu:
        "Save":
            "a"
        "Read":
            "b"
        "Leave":
            "c"
    return
"#,["tl/ru/a.rpy"=>r#"translate ru strings:
    old "Save"
    new "Сохранить"
"#,"tl/ru/ui/b.rpy"=>r#"translate ru strings:
    old "Leave"
    new "Уйти"
"#],"2\n"=>"1. Сохранить\n2. Read\n3. Уйти\n> b\n","3\n"=>"1. Сохранить\n2. Read\n3. Уйти\n> c\n");

localized!(#[ignore = "disambiguate menu translations"] context_keys,r#"label start:
    $ renpy.change_language("ru")
    menu:
        "Light{#weight}":
            "weight"
        "Light{#lamp}":
            "lamp"
    return
"#,["tl/ru/strings.rpy"=>r#"translate ru strings:
    old "Light{#lamp}"
    new "Свет"
    old "Light{#weight}"
    new "Лёгкий"
"#],"1\n"=>"1. Лёгкий\n2. Свет\n> weight\n","2\n"=>"1. Лёгкий\n2. Свет\n> lamp\n");

localized!(#[ignore = "translate before substitution"] menu_before_interpolation,r#"default coins = 4
label start:
    $ renpy.change_language("ru")
    menu:
        "Pay [coins]":
            "ok"
    return
"#,["tl/ru/prices.rpy"=>r#"translate ru strings:
    old "Pay [coins]"
    new "Оплатить [coins]"
"#],"1\n"=>"1. Оплатить 4\n> ok\n");

localized!(#[ignore = "translate an interpolated value"] translated_variable,r#"default weather = "rain"
label start:
    $ renpy.change_language("ru")
    "[weather] / [weather!t]"
    return
"#,["tl/ru/strings.rpy"=>r#"translate ru strings:
    old "rain"
    new "дождь"
"#],""=>"rain / дождь\n");

localized!(#[ignore = "distinguish dialogue IDs"] distinct_ids,r#"label start:
    $ renpy.change_language("ru")
    "Again" id retry
    "Again" id echo
    "Again" id missing
    return
"#,["tl/ru/lines.rpy"=>r#"translate ru echo:
    "Эхо"
translate ru retry:
    "Повторить"
"#],""=>"Повторить\nЭхо\nAgain\n");

localized!(#[ignore = "omit translated dialogue"] omit_unit,r#"label start:
    $ renpy.change_language("ru")
    "First"
    "Remove" id omitted
    "Last"
    return
"#,["tl/ru/cut.rpy"=>"translate ru omitted:\n    pass\n"],""=>"First\nLast\n");

localized!(#[ignore = "execute translated statements"] unit_branch,r#"default awake = False
label start:
    $ renpy.change_language("ru")
    "Time" id clock
    if awake:
        "awake"
    else:
        "asleep"
    return
"#,["tl/ru/clock.rpy"=>r#"translate ru clock:
    $ awake = True
    "Утро"
"#],""=>"Утро\nawake\n");

localized!(#[ignore = "localize character names"] translated_name,r#"define doc = Character(_("Doctor"))
label start:
    $ renpy.change_language("ru")
    doc "Hello"
    $ renpy.change_language(None)
    doc "Bye"
    return
"#,["tl/ru/names.rpy"=>r#"translate ru strings:
    old "Doctor"
    new "Доктор"
"#],""=>"Доктор: Hello\nDoctor: Bye\n");
