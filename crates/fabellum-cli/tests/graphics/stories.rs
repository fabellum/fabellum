// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Shared inputs for GPU tests and display-free compilation.

use super::{Scratch, layers, overlay_story, stderr_text};
use crate::scenarios::roadmap::{CASES, matrix};
use fabellum_compiler::codegen::Flavor;

macro_rules! stories {
    ($($name:ident = $source:literal;)*) => {
        $(pub(super) const $name: &str = $source;)*
        const SHARED: &[(&str, &str)] = &[$((stringify!($name), $name)),*];
    };
}

stories! {
    GLYPH_WIDTHS = r#"label start:
    scene studio
    narrator "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW"
    narrator "iiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiii"
"#;

    EVICTION = r#"image cg_wide = "assets/wide.png"
image cg_damaged = "assets/damaged.png"
label start:
    scene studio
    pause
    scene beach
    pause
    scene studio
    pause
    gallery
    return
"#;

    NEW_GLYPHS = r#"label start:
    scene studio
    narrator "AAAA"
    narrator "WWWW"
    narrator "AAAA"
"#;

    CENTERED = r##"label start:
    scene studio
    style centered:
        color "#808080"
        background "#000000"
        alpha 1.0
        yalign 0.5
    narrator "Question"
    menu:
        "First":
            return
        "Second":
            return
"##;

    STYLE = r#"label start:
    style cozy:
        size 30
        alpha 0.6
        yalign 0.5
    narrator "A softer textbox."
"#;

    STREET = r#"label start:
    scene street
    narrator "Hello, night."
"#;

    PRELOAD = r#"label start:
    preload scene street
    preload character mei happy
    scene street
    show mei happy
    narrator "Hello, night."
    narrator "One more line."
"#;

    AUDIO = r#"label start:
    music "assets/audio/theme.wav"
    ambient "assets/audio/theme.wav" fadein 0.1
    music stop fadeout 0.1
    sound "assets/audio/empty.wav"
    sound "assets/audio/click.wav"
    voice "assets/audio/voice.wav"
    sound stop fadeout 0.1
    music "assets/audio/long.wav" fadein 0.2
    music stop fadeout 0.1
    ambient stop
    narrator "Hello, night."
"#;

    TRANSITIONS = r#"label start:
    scene street
    narrator "One."
    scene office with wipe
    narrator "Two."
    scene rooftop with dissolve
    narrator "Three."
"#;

    WORKING_DIRECTORY = r#"label start:
    scene street
    narrator "Hi."
"#;

    IMAGES = r#"image street = "art/street.png"
image mei happy = "art/mei_happy.png"
label start:
    scene street
    show mei happy
    narrator "Hello."
"#;

    TRANSFORMS = r#"image mei happy = "art/mei_happy.png"
transform tilted:
    xalign 0.0
    yalign 1.0
    zoom 1.2
    rotate 5
    alpha 0.8
label start:
    show mei happy at tilted
    show eileen sad
    narrator "Hello."
"#;

    GALLERY = r#"image cg_street = "assets/scenes/street.png"
image cg_cafe = "assets/scenes/cafe.png"
label start:
    gallery
    sound "assets/audio/click.wav"
    narrator "Done."
"#;

    SAVE = r#"label start:
    let trust = 0
    narrator "One."
    return
"#;

    THUMBNAIL = r#"label start:
    scene street
    narrator "Hello."
"#;

    EXPLICIT = r#"label start:
    narrator "One."
    save "auto"
    narrator "Two."
    return
"#;

    ONE = r#"label start:
    narrator "One."
    return
"#;

    MAIN_MENU = r#"label start:
    main_menu on
    narrator "One."
    return
"#;

    ROLLBACK = r#"label start:
    let trust = 0
    narrator "One."
    mei "Two."
    pause
    menu:
        "Go.":
            narrator "Three."
        "Stay.":
            narrator "Four."
    trust += 1
    narrator "Five."
    return
"#;

    CHOICE_ROLLBACK = r#"label start:
    let trust = 0
    menu:
        "Go.":
            trust += 1
        "Stay.":
            trust += 2
    return
"#;

}

#[test]
fn graphics_stories_compile_without_display() {
    let scratch = Scratch::new("graphics-compile");
    let game = scratch.path().join("demo");
    std::fs::create_dir(&game).unwrap();
    let check = |name: &str, source: &str| {
        fabellum_cli::build::transpile(source, Flavor::Graphics)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        if cfg!(all(feature = "e2e", not(target_os = "linux"))) {
            std::fs::write(game.join("story.fbl"), source).unwrap();
            let mut command = super::super::fabellum();
            command
                .current_dir(scratch.path())
                .args(["build", "demo", "--graphics"]);
            let out = command.output().unwrap();
            assert!(out.status.success(), "{name}: {}", stderr_text(&out));
            assert!(game.join(".fabellum/build/target/debug/demo").is_file());
            eprintln!("linked {name}");
        }
    };

    for &(name, source) in SHARED {
        check(name, source);
    }
    check("layers", layers::STORY);
    for wait in ["overlay", r#"narrator "One.""#] {
        check(wait, &overlay_story(wait));
    }
    check("machine", layers::MACHINE);
    check("restore", layers::RESTORE);
    check("timer", layers::TIMER);
    for case in CASES {
        if case.gaps().is_empty() {
            check(&format!("{case:?}"), &case.script());
            for batch in matrix::batches(case) {
                check(batch.name, &batch.script());
            }
        }
    }
    if matrix::mixed_ready() {
        check("interactions", &matrix::combined().script());
    }
}
