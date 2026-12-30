// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Behavioural contracts for source projects. See docs/renpy-compatibility.md.
//! Every case has a distinct libtest name, even when import fails immediately.
use super::{Story, stdout_text};
use fabellum_compiler::codegen::Flavor;
use fabellum_import::{ProjectFile, import_project};

fn play(name: &str, story: &str, definitions: &str, runs: &[(&str, &str)]) {
    let game = build(name, story, definitions);
    for &(input, expected) in runs {
        let out = game.play(input);
        assert_eq!(stdout_text(&out), expected, "{name} with input {input:?}");
    }
}

fn build(name: &str, story: &str, definitions: &str) -> Story {
    let other = if definitions.starts_with("translate ") {
        "tl/test/script.rpy"
    } else {
        "definitions.rpy"
    };
    build_files(name, &[("script.rpy", story), (other, definitions)])
}

pub(super) fn build_files(name: &str, sources: &[(&str, &str)]) -> Story {
    let files: Vec<_> = sources
        .iter()
        .map(|&(name, source)| ProjectFile {
            name: name.into(),
            source: source.into(),
            translations_only: name.starts_with("tl/"),
        })
        .collect();
    let project =
        import_project(&files).unwrap_or_else(|errors| panic!("{name} import: {errors:?}"));
    assert!(
        project.warnings.is_empty(),
        "{name} lost input: {:?}",
        project.warnings
    );
    fabellum_cli::build::transpile(&project.script, Flavor::Graphics)
        .unwrap_or_else(|error| panic!("{name} graphics generation: {error}"));
    Story::build(&format!("parity-{name}"), &project.script)
}

macro_rules! example {
    ($(#[$attr:meta])* $name:ident, $story:expr, $defs:expr, $($input:expr => $expected:expr),+ $(,)?) => {
        #[test]
        $(#[$attr])*
        fn $name() {
            super::play(stringify!($name),$story,$defs,&[$(($input,$expected)),+]);
        }
    };
}

mod comparison_controls {
    include!("../conformance/control.rs");
}
mod channels;
mod checkpoints;
mod data;
mod dialogue;
mod flow;
mod interface;
mod media;
mod python;
mod routes;
mod transitions;
mod values;

#[cfg(feature = "e2e")]
mod visual {
    use crate::scenarios::roadmap::matrix::reference;

    macro_rules! contract {
        ($(#[$attr:meta])* $name:ident) => {
            mod $name {
                #[test]
                $(#[$attr])*
                fn generation() {
                    super::reference::check_generation(stringify!($name));
                }

                #[cfg(target_os = "linux")]
                #[test]
                #[ignore = "strict pixel contract under Xvfb"]
                fn pixels() {
                    crate::graphics::runner::strict(concat!("reference/",stringify!($name)));
                }
            }
        };
    }

    mod stage {
        use super::reference;
        macro_rules! stage_cases {
            ($($(#[$attr:meta])* $name:ident),+ $(,)?) => {
                $(contract!($(#[$attr])* $name);)+

                #[test]
                fn all_waits_have_pixel_samples() {
                    let names = [$(stringify!($name)),+];
                    let count: usize = names.into_iter().map(reference::validate_samples).sum();
                    assert_eq!(count, 39);
                }
            };
        }

        stage_cases! {
            scene_reset,
            same_tag,
            keep_position,
            depth_reveal,
            overlay_survives_scene,
            #[ignore = "same tag on two layers"] layer_isolation,
            transition_end,
            grouped_transition,
            #[ignore = "uniform scaling"] zoom_bounds,
            #[ignore = "quarter turn"] rotated_bounds,
            #[ignore = "crop rectangle"] crop_bounds,
            #[ignore = "signed screen offsets"] offset_bounds,
            #[ignore = "animated opacity"] linear_alpha,
            #[ignore = "ATL pause before interpolation"] delayed_motion,
            #[ignore = "ATL time interrupts motion"] interrupted_motion,
            #[ignore = "finite ATL block repetition"] finite_repeat,
        }
    }

    contract!(alignment);
    contract!(behind);
    contract!(screen_refresh);
    contract!(
        #[ignore = "layeredimage"]
        layered
    );
    contract!(
        #[ignore = "show expression"]
        expression
    );
    contract!(
        #[ignore = "attribute retention"]
        attributes
    );
    contract!(
        #[ignore = "screen zorder"]
        screen_order
    );
}
