// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{Scratch, Target, build_files, sdk, stdout_text, target};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;

type Surface = BTreeMap<String, Value>;

fn differences(reference: &Surface, candidate: &Surface) -> Vec<String> {
    reference
        .iter()
        .filter_map(|(name, shape)| match candidate.get(name) {
            None => Some(format!("missing {name}")),
            Some(actual) if actual != shape => {
                Some(format!("{name}: expected {shape}, got {actual}"))
            }
            _ => None,
        })
        .collect()
}

fn script(namespace: &str, path: &str) -> String {
    use std::fmt::Write as _;
    let mut code = String::new();
    for line in include_str!("surface.py").lines() {
        writeln!(code, "            {line}").unwrap();
    }
    let quoted = serde_json::to_string(path).unwrap();
    format!(
        "label start:\n    python hide:\n        def fbl_capture(namespace, path):\n{code}            save_surface(namespace, path)\n        fbl_capture({namespace}, {quoted})\n    \"recorded\"\n    return\n"
    )
}

fn audit(namespace: &str, required: &[&str]) {
    let mode = target();
    let work = Scratch::new(&format!("signature-{namespace}"));
    let file = work.path().join("surface.json");
    let story = script(namespace, file.to_str().unwrap());
    let files = [("script.rpy", story.as_str())];
    let take = || {
        let map: Surface =
            serde_json::from_slice(&fs::read(&file).expect("API probe did not run")).unwrap();
        fs::remove_file(&file).unwrap();
        for key in required {
            assert!(map.contains_key(*key), "missing {namespace}.{key}");
        }
        eprintln!("{namespace}: {} entries", map.len());
        map
    };
    let reference = (mode != Target::Candidate).then(|| {
        assert_eq!(sdk::record(work.path(), &files, "", false), "recorded\n");
        let map = take();
        eprintln!("{}", json!({"module":namespace,"reference":map}));
        map
    });
    if mode != Target::Reference {
        let built = build_files(&format!("surface-{namespace}"), &files);
        assert_eq!(stdout_text(&built.play("")), "recorded\n");
        let actual = take();
        if let Some(expected) = reference {
            let gaps = differences(&expected, &actual);
            assert!(
                gaps.is_empty(),
                "{namespace}: {} differences\n{}",
                gaps.len(),
                gaps.join("\n")
            );
        }
    }
}

#[test]
#[ignore = "live Ren'Py API"]
fn exports() {
    audit("renpy", &["jump", "show", "has_label", "say", "pause"]);
}
#[test]
#[ignore = "live Ren'Py API"]
fn music() {
    audit("renpy.music", &["play", "stop", "queue"]);
}
#[test]
#[ignore = "live Ren'Py API"]
fn sound() {
    audit("renpy.sound", &["play", "stop"]);
}

#[test]
fn detects_missing_symbols_and_changed_signatures() {
    let expected = Surface::from([
        (
            "show".into(),
            json!({"function":[{"name":"tag","default":null}]}),
        ),
        ("say".into(), json!({"function":null})),
    ]);
    let mut actual = expected.clone();
    actual.insert("extra".into(), json!({}));
    assert_eq!(differences(&expected, &actual), [] as [String; 0]);
    actual.remove("say");
    actual.get_mut("show").unwrap()["function"][0]
        .as_object_mut()
        .unwrap()
        .remove("default");
    let gaps = differences(&expected, &actual);
    assert_eq!(gaps.len(), 2);
    assert_eq!(gaps[0], "missing say");
    assert!(gaps[1].starts_with("show:"));
}
