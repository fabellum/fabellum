// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn choices(input: &str) -> Vec<usize> {
    input
        .lines()
        .map(|line| {
            line.parse::<usize>()
                .unwrap()
                .checked_sub(1)
                .expect("one-based menu choice")
        })
        .collect()
}

fn read_record(data: &Value) -> String {
    assert_eq!(data["version"], "8.6.2", "wrong reference SDK");
    assert_eq!(data["complete"], true, "incomplete SDK session");
    assert_eq!(data["remaining"], 0, "unconsumed input");
    data["stdout"].as_str().expect("SDK transcript").to_owned()
}

pub(super) fn record(root: &Path, files: &[(&str, &str)], input: &str, pixels: bool) -> String {
    let sdk = std::env::var_os("FBL_RENPY")
        .expect("set FBL_RENPY to the absolute path of Ren'Py 8.6.2 renpy.sh");
    let sdk = Path::new(&sdk);
    assert!(
        sdk.is_absolute() && sdk.is_file(),
        "missing SDK launcher {}",
        sdk.display()
    );
    let game = root.join("game");
    fs::create_dir_all(&game).unwrap();
    for &(name, content) in files {
        fs::write(game.join(name), content).unwrap();
    }
    fs::write(game.join("fbl_observer.rpy"), include_str!("observer.rpy")).unwrap();
    fs::write(game.join("fbl_probe.py"), include_str!("probe.py")).unwrap();
    fs::write(
        root.join("input.json"),
        json!({"choices":choices(input),"pixels":pixels}).to_string(),
    )
    .unwrap();
    let log = fs::File::create(root.join("sdk.log")).unwrap();
    let mut child = Command::new(sdk)
        .arg(root)
        .current_dir(root)
        .env("HOME", root)
        .env("XDG_DATA_HOME", root)
        .env("XDG_CONFIG_HOME", root)
        .env("RENPY_PATH_TO_SAVES", root.join("saves"))
        .env("RENPY_SKIP_MAIN_MENU", "1")
        .env("SDL_AUDIODRIVER", "dummy")
        .env_remove("RENPY_SEARCHPATH")
        .stdin(Stdio::null())
        .stdout(log.try_clone().unwrap())
        .stderr(log)
        .spawn()
        .expect("launch SDK");
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            if !status.success() {
                fail(root, &format!("SDK exit {status}"));
            }
            break;
        }
        if start.elapsed() > Duration::from_secs(45) {
            let _ = child.kill();
            let _ = child.wait();
            fail(root, "SDK timeout");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let bytes = fs::read(root.join("trace.json")).unwrap_or_else(|_| fail(root, "missing trace"));
    fs::remove_file(root.join("trace.json")).expect("consume the trace before restarting");
    read_record(&serde_json::from_slice(&bytes).expect("invalid SDK trace"))
}

fn fail(root: &Path, message: &str) -> ! {
    for name in ["sdk.log", "errors.txt", "traceback.txt", "log.txt"] {
        if let Ok(log) = fs::read_to_string(root.join(name)) {
            eprintln!("{name}: {}", log.chars().take(4000).collect::<String>());
        }
    }
    panic!("{message}");
}

#[test]
fn choices_are_one_based() {
    assert_eq!(choices("2\n1\n"), [1, 0]);
    assert_eq!(choices(""), [] as [usize; 0]);
}

#[test]
fn requires_a_finished_run_from_the_pinned_sdk() {
    let mut data = json!({"version":"8.6.2","complete":true,"remaining":0,"stdout":"A\n"});
    assert_eq!(read_record(&data), "A\n");
    for (field, bad) in [
        ("version", json!("8.5.0")),
        ("complete", json!(false)),
        ("remaining", json!(1)),
        ("stdout", Value::Null),
    ] {
        let old = data[field].take();
        data[field] = bad;
        assert!(std::panic::catch_unwind(|| read_record(&data)).is_err());
        data[field] = old;
    }
}
