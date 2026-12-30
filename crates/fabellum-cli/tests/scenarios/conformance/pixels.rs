// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{Scratch, Target, sdk, target};
use crate::graphics::{build, write_png};
use std::fs;
use std::path::Path;
use std::process::Command;

const BLUE: [u8; 3] = [80, 120, 200];
const RED: [u8; 3] = [220, 40, 30];
const IMAGES: &str = "image studio = \"blue.png\"\nimage ruby = \"red.png\"\n";
const CONTROL: &str = r#"label start:
    scene studio
    "Clear"
    show ruby at truecenter
    "Here"
    hide ruby
    "Gone"
    return
"#;
const API: &str = r#"label start:
    $ renpy.scene()
    $ renpy.show("studio")
    "Clear"
    $ renpy.show("ruby", at_list=[truecenter])
    "Here"
    $ renpy.hide("ruby")
    "Gone"
    return
"#;

fn assets(root: &Path) {
    write_png(&root.join("blue.png"), 960, 600, BLUE);
    write_png(&root.join("red.png"), 180, 380, RED);
}

fn import(root: &Path, story: &str) {
    let source = root.join("source");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("definitions.rpy"), IMAGES).unwrap();
    fs::write(source.join("script.rpy"), story).unwrap();
    let game = root.join("demo");
    assets(&game);
    let imported = fabellum_cli::import::run(&source, Some(&game.join("story.fbl"))).unwrap();
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    let script = fs::read_to_string(imported.output).unwrap();
    fabellum_cli::build::transpile(&script, fabellum_compiler::codegen::Flavor::Graphics).unwrap();
}

fn sample(path: &Path) -> [[u8; 3]; 3] {
    let mut reader = png::Decoder::new(std::io::BufReader::new(
        fs::File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display())),
    ))
    .read_info()
    .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut bytes).unwrap();
    assert!(matches!(
        info.color_type,
        png::ColorType::Rgb | png::ColorType::Rgba
    ));
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    let (w, h) = (info.width as usize, info.height as usize);
    assert_eq!(w * 600, h * 960);
    [100, 480, 860].map(|x: usize| {
        let start = ((h / 2) * w + x * w / 960) * info.color_type.samples();
        bytes[start..start + 3].try_into().unwrap()
    })
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.into_iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 8)
}

fn verify(name: &str, story: &str) {
    let mode = target();
    let work = Scratch::new(name);
    let root = work.path();
    if mode != Target::Candidate {
        assets(&root.join("game"));
        let files = [("script.rpy", story), ("definitions.rpy", IMAGES)];
        assert_eq!(sdk::record(root, &files, "", true), "Clear\nHere\nGone\n");
    }
    let frames = root.join("demo/frames");
    if mode != Target::Reference {
        import(root, story);
        fs::create_dir(&frames).unwrap();
        let out = Command::new(build(root))
            .current_dir(root.join("demo"))
            .env("FBL_AUTOCLOSE", "1")
            .env("FBL_SMOKE_FRAMES", &frames)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", crate::stderr_text(&out));
        assert_eq!(fs::read_dir(&frames).unwrap().count(), 3);
    }
    for (n, middle) in [(1, BLUE), (2, RED), (3, BLUE)] {
        let expected = [BLUE, middle, BLUE];
        let reference =
            (mode != Target::Candidate).then(|| sample(&root.join(format!("reference-{n}.png"))));
        let candidate =
            (mode != Target::Reference).then(|| sample(&frames.join(format!("{n}.png"))));
        for pixels in [reference, candidate].into_iter().flatten() {
            assert!(
                pixels.into_iter().zip(expected).all(|(a, b)| near(a, b)),
                "{name} frame {n}: {pixels:?} vs {expected:?}"
            );
        }
        if let (Some(a), Some(b)) = (reference, candidate) {
            assert!(
                a.into_iter().zip(b).all(|(l, r)| near(l, r)),
                "frame {n}: {a:?} vs {b:?}"
            );
        }
    }
}

#[test]
fn pixel_control_compiles_and_checks_background() {
    let work = Scratch::new("reference-colours");
    import(work.path(), CONTROL);
    assert_eq!(sample(&work.path().join("demo/blue.png")), [BLUE; 3]);
    assert!(!near(RED, BLUE));
}

#[test]
#[ignore = "run conformance under Xvfb"]
fn scene_control() {
    verify("reference-stage", CONTROL);
}

#[test]
#[ignore = "run conformance under Xvfb"]
fn scene_via_python() {
    verify("reference-python-stage", API);
}
