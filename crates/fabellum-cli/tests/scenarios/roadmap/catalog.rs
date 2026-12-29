// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Case {
    Control,
    Composite,
    Tags,
    Depth,
    Transforms,
    Screens,
    Atl,
}

use Case::{Atl, Composite, Control, Depth, Screens, Tags, Transforms};

pub(crate) const CASES: [Case; 7] = [Control, Composite, Tags, Depth, Transforms, Screens, Atl];

impl Case {
    // Change the entry to &[] to promote the entire case, including pixels.
    pub(crate) fn gaps(self) -> &'static [(usize, &'static str)] {
        match self {
            Control => &[],
            Composite => &[(1, "Composite"), (2, "Composite")],
            Tags => &[(5, "`show`"), (6, "`show`"), (8, "`show`")],
            Depth => &[(6, "`zorder`"), (10, "`zorder`")],
            Transforms => &[
                (2, "`transform`"),
                (4, "`transform`"),
                (8, "`show`"),
                (10, "`show`"),
            ],
            Screens => &[
                (1, "`screen`"),
                (3, "`screen`"),
                (9, "`show screen`"),
                (11, "`hide screen`"),
                (13, "`call screen`"),
                (16, "`call screen`"),
                (1, "`_return`"),
            ],
            Atl => &[
                (3, "`subpixel`"),
                (5, "`linear`"),
                (6, "`ease`"),
                (7, "`repeat`"),
            ],
        }
    }
}
