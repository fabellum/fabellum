// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Explicit SDK gate. Keep it outside both child process filter prefixes.
use std::process::Command;

fn cases() -> Command {
    let mut child = Command::new(std::env::current_exe().unwrap());
    child.args(["scenarios::conformance::", "--ignored", "--test-threads=1"]);
    child
}

fn discover() -> Vec<String> {
    let out = cases().arg("--list").output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| {
            line.strip_prefix("scenarios::conformance::")?
                .strip_suffix(": test")
        })
        .map(str::to_owned)
        .collect()
}

#[test]
fn contracts_are_discoverable() {
    let all = discover();
    for (group, minimum) in [
        ("initialization", 12),
        ("functions", 10),
        ("collections", 11),
        ("objects", 8),
        ("control", 3),
        ("api", 27),
        ("lifecycle", 10),
        ("services", 20),
        ("pixels", 14),
        ("signatures", 3),
        ("actions", 14),
        ("language", 15),
        ("images", 12),
        ("storage", 10),
        ("contexts", 10),
        ("restart", 5),
        ("widgets", 8),
    ] {
        let prefix = format!("{group}::");
        let count = all.iter().filter(|name| name.starts_with(&prefix)).count();
        assert!(
            count >= minimum,
            "{group}: expected at least {minimum}, got {count}"
        );
    }
}

#[test]
#[ignore = "explicit SDK comparison on Linux with Xvfb"]
fn compare_with_renpy() {
    assert_eq!(
        super::conformance::target(),
        super::conformance::Target::Both,
        "the full gate requires both engines"
    );
    let sdk = std::env::var_os("FBL_RENPY").expect("set FBL_RENPY to an absolute path to renpy.sh");
    let sdk = std::path::Path::new(&sdk);
    assert!(
        sdk.is_absolute() && sdk.is_file(),
        "missing launcher {}",
        sdk.display()
    );
    contracts_are_discoverable();
    crate::graphics::runner::run_virtual(&cases(), discover().len(), "");
}
