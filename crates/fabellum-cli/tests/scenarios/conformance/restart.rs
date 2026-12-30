// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

// Each launch uses a new process but keeps the same isolated game directory.
use super::{Scratch, Target, build_files, sdk, stdout_text, target};

fn restart(name: &str, defs: &str, story: &str, expected: &[&str]) {
    let work = Scratch::new(name);
    let files = [("definitions.rpy", defs), ("script.rpy", story)];
    let mode = target();
    if mode != Target::Candidate {
        for (index, line) in expected.iter().enumerate() {
            let trace = sdk::record(work.path(), &files, "", false);
            assert_eq!(trace, *line, "SDK launch {}", index + 1);
        }
    }
    if mode != Target::Reference {
        let game = build_files(&format!("native-{name}"), &files);
        for (index, line) in expected.iter().enumerate() {
            assert_eq!(
                stdout_text(&game.play("")),
                *line,
                "Fabellum launch {}",
                index + 1
            );
        }
    }
}

macro_rules! replay {
    ($name:ident,$defs:literal,$story:literal,$outputs:expr) => {
        #[test]
        #[ignore = "differential restart with a shared profile"]
        fn $name() {
            restart(stringify!($name), $defs, $story, $outputs);
        }
    };
}
replay!(
    persistent_counter,
    "default persistent.fbl_count = 0\ndefault count = 0\n",
    r#"label start:
    $ count += 1
    $ persistent.fbl_count += 1
    $ renpy.save_persistent()
    if count != 1:
        "leaked"
    elif persistent.fbl_count == 1:
        "first"
    elif persistent.fbl_count == 2:
        "second"
    elif persistent.fbl_count == 3:
        "third"
    return
"#,
    &["first\n", "second\n", "third\n"]
);
replay!(
    persistent_list,
    "default persistent.fbl_bag = []\n",
    r#"label start:
    if persistent.fbl_bag == ["key"]:
        "found"
    else:
        $ persistent.fbl_bag.append("key")
        $ renpy.save_persistent()
        "saved"
    return
"#,
    &["saved\n", "found\n"]
);
replay!(
    seen_across_runs,
    "label secret_room:\n    return\n",
    r#"label start:
    if renpy.seen_label("secret_room"):
        $ renpy.mark_label_unseen("secret_room")
        "seen"
    else:
        $ renpy.mark_label_seen("secret_room")
        "new"
    $ renpy.save_persistent()
    return
"#,
    &["new\n", "seen\n", "new\n"]
);
replay!(
    slot_across_runs,
    "",
    r#"label start:
    if renpy.can_load("shared"):
        if renpy.slot_json("shared")["_save_name"] == "checkpoint":
            "found"
        $ renpy.unlink_save("shared")
    else:
        $ renpy.save("shared", "checkpoint", include_screenshot=False)
        "created"
    return
"#,
    &["created\n", "found\n", "created\n"]
);
replay!(
    load_across_runs,
    "default amount = 0\n",
    r#"label start:
    if not renpy.can_load("slot"):
        $ amount = 8
        $ renpy.checkpoint()
        $ renpy.save("slot", include_screenshot=False)
    elif not persistent.fbl_loaded:
        $ persistent.fbl_loaded = True
        $ renpy.load("slot")
    if amount == 8 and persistent.fbl_loaded:
        "restored"
    elif amount == 8:
        "saved"
    return
"#,
    &["saved\n", "restored\n"]
);
