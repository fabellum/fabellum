// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Terminal transcripts check visible words and routing. They cannot
//! establish font styling, placement, timing or the number of input waits.
use super::play;

mod interpolation;
mod speakers;
mod text;
mod translation;

#[cfg(feature = "e2e")]
mod visual {
    macro_rules! probe {
        ($(#[$attr:meta])* $name:ident) => {
            mod $name {
                $(#[$attr])*
                #[test]
                fn generation() {
                    let source = crate::graphics::dialogue::script(stringify!($name));
                    fabellum_cli::build::transpile(&source, fabellum_compiler::codegen::Flavor::Graphics).unwrap();
                }

                #[cfg(target_os = "linux")]
                #[test]
                #[ignore = "strict dialogue pixels under Xvfb"]
                fn pixels() {
                    crate::graphics::runner::strict(concat!("dialogue/", stringify!($name)));
                }
            }
        };
    }

    probe!(width);
    probe!(
        #[ignore = "nested colour tags"]
        colours
    );
    probe!(
        #[ignore = "relative size tag"]
        size
    );
}
