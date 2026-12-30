// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! One two-file Ren'Py project per batch. A row is independent of every
//! other row. GPU playback visits all checkpoints with one native build.
mod diagnostics;
mod motion;
#[cfg(feature = "e2e")]
pub(crate) mod reference;
mod screens;
mod sprites;
#[cfg(feature = "e2e")]
mod stage;

use super::{Case, Flavor, Story, stdout_text};
use fabellum_import::{ProjectFile, import_project};
use std::fmt::Write as _;

pub(crate) type Color = [u8; 3];
pub(crate) type Probe = (usize, usize, Color);
const RED: Color = [220, 40, 30];
const GREEN: Color = [20, 200, 80];
const BLUE: Color = [80, 120, 200];
const HALF: Color = [150, 80, 115];
const POS: [(&str, usize); 3] = [("left", 90), ("center", 480), ("right", 870)];

pub(crate) struct Row {
    pub name: String,
    body: String,
    pub frames: Vec<Vec<Probe>>,
}

pub(crate) struct Batch {
    pub name: &'static str,
    declarations: String,
    pub rows: Vec<Row>,
}

fn file(name: &str, source: String) -> ProjectFile {
    ProjectFile {
        name: name.into(),
        source,
        translations_only: false,
    }
}

fn project(declarations: String, story: String) -> String {
    let result =
        import_project(&[file("story.rpy", story), file("art.rpy", declarations)]).unwrap();
    assert!(
        result.warnings.is_empty(),
        "{} warnings, first diagnostics: {:?}",
        result.warnings.len(),
        result.warnings.iter().take(6).collect::<Vec<_>>()
    );
    result.script
}

impl Batch {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            declarations: "image ruby = \"red.png\"\nimage jade = \"green.png\"\n".into(),
            rows: Vec::new(),
        }
    }

    fn add(&mut self, body: String, frames: Vec<Vec<Probe>>) {
        let name = format!("{}_{}", self.name, self.rows.len());
        self.rows.push(Row { name, body, frames });
    }

    fn still(&mut self, mut body: String, pixels: Vec<Probe>) {
        body.push_str("\n\"Check\"");
        self.add(body, vec![pixels]);
    }

    fn story(&self) -> String {
        let mut source = String::from("label start:\n");
        for row in &self.rows {
            writeln!(source, "    # {}\n    scene studio", row.name).unwrap();
            for line in row.body.lines() {
                writeln!(source, "    {line}").unwrap();
            }
        }
        source.push_str("    return\n");
        source
    }

    pub(crate) fn script(&self) -> String {
        eprintln!("{}: {} cases", self.name, self.rows.len());
        let imported = project(self.declarations.clone(), self.story());
        // Inject only the host's restart path. Never replay the original
        // prefix if a load fails. Check the same source in both backends.
        assert!(imported.contains("label start:"));
        imported.replacen(
            "label start:",
            r#"label start:
    if has_save("matrix"):
        load "matrix"
        return"#,
            1,
        )
    }

    fn verify(&self) {
        let script = self.script();
        for flavor in [Flavor::Terminal, Flavor::Graphics] {
            let code = fabellum_cli::build::transpile(&script, flavor).unwrap();
            assert!(
                code.len() < 2 * 1024 * 1024,
                "{} generated {} bytes",
                self.name,
                code.len()
            );
        }
    }
}

fn slots(active: usize, color: Color) -> Vec<Probe> {
    POS.map(|(_, x)| (x, 300, if x == active { color } else { BLUE }))
        .to_vec()
}

pub(crate) fn batches(case: Case) -> Vec<Batch> {
    match case {
        Case::Control => vec![sprites::control()],
        Case::Composite => vec![sprites::composites()],
        Case::Tags => vec![sprites::tags()],
        Case::Depth => vec![sprites::depth()],
        Case::Transforms => vec![motion::transforms()],
        Case::Screens => vec![screens::badges()],
        Case::Atl => vec![motion::travel(), motion::events()],
    }
}

pub(crate) fn combined() -> Batch {
    sprites::combined()
}

pub(super) fn reject(case: Case) {
    diagnostics::reject(case);
}

pub(super) fn verify(case: Case) {
    for batch in batches(case) {
        batch.verify();
    }
    diagnostics::reject(case);
    if case == Case::Screens {
        screens::branches();
        screens::dynamic_actions();
        screens::restore();
    }
}

pub(crate) fn mixed_ready() -> bool {
    [Case::Composite, Case::Tags, Case::Depth, Case::Transforms]
        .iter()
        .all(|c| c.gaps().is_empty())
}

#[test]
#[ignore = "requires composites, tags, depth and transforms"]
fn interactions() {
    combined().verify();
    #[cfg(feature = "e2e")]
    crate::graphics::runner::strict("interactions");
}

#[test]
fn validate_batches() {
    let mut names = std::collections::HashSet::new();
    for batch in super::CASES
        .into_iter()
        .flat_map(batches)
        .chain([combined()])
    {
        let mut count = 0;
        for row in &batch.rows {
            assert!(names.insert(row.name.clone()));
            let waits = row
                .body
                .lines()
                .filter(|l| l.starts_with('"') || l.starts_with("pause "))
                .count();
            assert_eq!(waits, row.frames.len(), "{}", row.name);
            for probes in &row.frames {
                assert_ne!(probes.as_slice(), []);
                let mut coords = std::collections::HashSet::new();
                for &(x, y, _) in probes {
                    assert!(x < 960 && y < 450 && coords.insert((x, y)), "{}", row.name);
                }
            }
            count += waits;
        }
        assert!((1..=64).contains(&count), "{}: {count}", batch.name);
        let files = [
            file("story.rpy", batch.story()),
            file("art.rpy", batch.declarations.clone()),
        ];
        let imported = import_project(&files).unwrap();
        assert!(imported.script.contains("label start:"));
        eprintln!("{}: {} rows, {count} frames", batch.name, batch.rows.len());
    }
    assert_eq!(names.len(), 219);
    if mixed_ready() {
        combined().verify();
    }
}
