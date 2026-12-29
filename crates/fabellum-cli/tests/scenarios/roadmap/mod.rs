// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! A pending example must report every known loss. When implementing one,
//! clear its gaps and run the same contract in CI, including Xvfb on Linux.

pub(crate) mod matrix;
use super::{Story, stdout_text};
use fabellum_compiler::codegen::Flavor;

mod catalog;
use Case::{Atl, Composite, Control, Depth, Screens, Tags, Transforms};
pub(crate) use catalog::{CASES, Case};

impl Case {
    fn source(self) -> &'static str {
        match self {
            Control => include_str!("control.rpy"),
            Composite => include_str!("composite.rpy"),
            Tags => include_str!("tags.rpy"),
            Depth => include_str!("depth.rpy"),
            Transforms => include_str!("transforms.rpy"),
            Screens => include_str!("screens.rpy"),
            Atl => include_str!("atl.rpy"),
        }
    }

    pub(crate) fn script(self) -> String {
        let imported = fabellum_import::import(self.source()).unwrap();
        assert!(
            imported.warnings.is_empty(),
            "{self:?}: {:#?}",
            imported.warnings
        );
        imported.script
    }

    fn verify(self) {
        matrix::verify(self);
        let script = self.script();
        fabellum_cli::build::transpile(&script, Flavor::Graphics).unwrap();
        let story = Story::build(&format!("accept-{self:?}"), &script);
        if self == Screens {
            for (input, chosen, other) in [
                ("1\n1\n", "Garden selected", "Exit selected"),
                ("1\n2\n", "Exit selected", "Garden selected"),
            ] {
                let text = stdout_text(&story.play(input));
                assert_eq!(text.matches("First exit").count(), 1, "{text}");
                let (before, after) = text
                    .split_once("First exit")
                    .expect("disabled route must be absent");
                assert!(
                    before.contains("Exit") && !before.contains("Secret"),
                    "{text}"
                );
                assert!(
                    after
                        .split_once(chosen)
                        .is_some_and(|(menu, _)| menu.contains("Exit") && menu.contains("Secret"))
                        && !after.contains(other),
                    "{text}"
                );
            }
        } else {
            let text = stdout_text(&story.play(""));
            let mut rest = text.as_str();
            for line in self
                .source()
                .lines()
                .map(str::trim)
                .filter(|l| l.starts_with('"'))
            {
                rest = rest
                    .split_once(line.trim_matches('"'))
                    .unwrap_or_else(|| panic!("missing {line} in {text}"))
                    .1;
            }
        }
    }
}

impl Case {
    fn check(self) {
        if self.gaps().is_empty() {
            self.verify();
            return;
        }
        let mut warnings = fabellum_import::import(self.source()).unwrap().warnings;
        for &(line, key) in self.gaps() {
            let index = warnings.iter().position(|w| w.line == line && w.message.contains(key))
                .unwrap_or_else(|| panic!("{self:?}: missing warning for {key} on line {line}. If implemented, clear gaps() to enable acceptance and pixels. Remaining: {warnings:?}"));
            warnings.swap_remove(index);
        }
        assert!(
            warnings.is_empty(),
            "{self:?}: unexpected warnings {warnings:?}"
        );
    }
}

#[test]
fn control() {
    Control.verify();
}

macro_rules! contract {
    ($name:ident, $case:ident) => {
        mod $name {
            #[test]
            fn coverage() {
                super::$case.check();
            }

            #[test]
            #[ignore = "diagnostics for malformed Ren'Py inputs"]
            fn invalid_input() {
                super::matrix::reject(super::$case);
            }

            #[test]
            #[ignore = "strict Ren'Py acceptance, including pending features"]
            fn acceptance() {
                super::$case.verify();
                #[cfg(feature = "e2e")]
                crate::graphics::runner::strict(stringify!($case));
            }
        }
    };
}

contract!(composite, Composite);
contract!(tags, Tags);
contract!(depth, Depth);
contract!(transforms, Transforms);
contract!(screens, Screens);
contract!(atl, Atl);
