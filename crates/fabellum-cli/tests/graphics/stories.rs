// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Shared inputs for GPU tests and display-free compilation.

use super::{Scratch, layers, overlay_story, stderr_text};
use fabellum_compiler::codegen::{Flavor, machine};

macro_rules! stories {
    ($($name:ident = $source:literal;)*) => {
        $(pub(super) const $name: &str = $source;)*
        const SHARED: &[(&str, &str)] = &[$((stringify!($name), $name)),*];
    };
}

stories! {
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
    sound "assets/audio/click.wav"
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
    let check = |name: &str, source: &str, native: bool| {
        if native {
            machine::compile_for(source, Flavor::Graphics)
                .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        } else {
            fabellum_cli::build::transpile(source, Flavor::Graphics)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        if std::env::var_os("FBL_E2E_LINK_GRAPHICS").is_some() {
            std::fs::write(game.join("story.fbl"), source).unwrap();
            let mut command = super::super::fabellum();
            command
                .current_dir(scratch.path())
                .args(["build", "demo", "--graphics"]);
            if native {
                command.arg("--fsm");
            }
            let out = command.output().unwrap();
            assert!(out.status.success(), "{name}: {}", stderr_text(&out));
            assert!(game.join(".fabellum/build/target/debug/demo").is_file());
            eprintln!("linked {name} native={native}");
        }
    };
    for native in [false, true] {
        for &(name, source) in SHARED {
            check(name, source, native);
        }
        check("layers", layers::STORY, native);
        for wait in ["overlay", r#"narrator "One.""#] {
            check(wait, &overlay_story(wait), native);
        }
    }
    check("machine", layers::MACHINE, true);
    check("restore", layers::RESTORE, true);
    check("timer", layers::TIMER, true);
}
