// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

#[path = "scenarios/roadmap/catalog.rs"]
mod catalog;
#[path = "scaling/imported.rs"]
mod imported;
use fabellum_compiler::codegen::Flavor;
use imported::imported_game;
use std::{
    collections::HashMap,
    fmt::Write as _,
    fs,
    process::Command,
    time::{Duration, Instant},
};

#[test]
fn isolated_budget() {
    assert!(bounded("3221225472\n"));
    for limit in ["max", "0", "3221225473", ""] {
        assert!(!bounded(limit));
    }
}

#[test]
fn samples_only_live_descendants() {
    let data = [
        (10, 30, "rustc", 180, 110),
        (20, 30, "rustc", 90, 60),
        (30, 40, "cargo", 400, 20),
        (40, 1, "fabellum", 25, 10),
        (50, 1, "rustc", 900, 800),
        (70, 10, "ld", 70, 50),
        (80, 81, "rustc", 500, 400),
        (81, 80, "cargo", 80, 50),
    ];
    let rows = data.map(|(pid, parent, name, hwm, rss)| {
        format!("Name: {name}\nPid: {pid}\nPPid: {parent}\nVmHWM: {hwm} kB\nVmRSS: {rss} kB")
    });
    assert_eq!(sample(40, &rows), (250, 180));
    assert_eq!(sample(50, &rows), (800, 900));
    assert_eq!(sample(60, &rows), (0, 0));
}

fn bounded(limit: &str) -> bool {
    limit
        .trim()
        .parse::<u64>()
        .is_ok_and(|bytes| (1..=3 * 1024 * 1024 * 1024).contains(&bytes))
}

fn sample(root: u32, rows: &[String]) -> (u64, u64) {
    let mut processes = HashMap::new();
    for row in rows {
        let field = |key: &str| {
            row.lines()
                .find_map(|line| line.strip_prefix(key))?
                .split_whitespace()
                .next()
        };
        let Some(pid) = field("Pid:").and_then(|v| v.parse::<u32>().ok()) else {
            continue;
        };
        let Some(parent) = field("PPid:").and_then(|v| v.parse::<u32>().ok()) else {
            continue;
        };
        let kib = |key| {
            field(key)
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or_default()
        };
        let compiler = if field("Name:") == Some("rustc") {
            kib("VmHWM:")
        } else {
            0
        };
        processes.insert(pid, (parent, kib("VmRSS:"), compiler));
    }
    let mut total = 0;
    let mut peak = 0;
    for (&pid, &(_, rss, hwm)) in &processes {
        let mut ancestor = pid;
        for _ in 0..processes.len() {
            if ancestor == root {
                total += rss;
                peak = peak.max(hwm);
                break;
            }
            let Some(&(parent, ..)) = processes.get(&ancestor) else {
                break;
            };
            ancestor = parent;
        }
    }
    (total, peak)
}

// Roughly twice the peak samples from the Linux large-games baseline.
fn within_budget(tree_kib: u64, compiler_kib: u64) -> bool {
    (1..=1024 * 1024).contains(&tree_kib) && (1..=768 * 1024).contains(&compiler_kib)
}

fn measure(command: &mut Command, large: bool) {
    let start = Instant::now();
    let mut child = command.spawn().unwrap();
    let mut tree = 0;
    let mut compiler = 0;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success(), "{status}");
            break;
        }
        if cfg!(target_os = "linux") {
            let rows = fs::read_dir("/proc")
                .unwrap()
                .flatten()
                .filter(|entry| entry.file_name().to_string_lossy().parse::<u32>().is_ok())
                .filter_map(|entry| fs::read_to_string(entry.path().join("status")).ok())
                .collect::<Vec<_>>();
            let (rss, hwm) = sample(child.id(), &rows);
            tree = tree.max(rss);
            compiler = compiler.max(hwm);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    eprintln!("build_ms={}", start.elapsed().as_millis());
    if cfg!(target_os = "linux") {
        eprintln!("tree_rss_kib={tree} rustc_hwm_kib={compiler}");
    }
    if large {
        assert!(
            within_budget(tree, compiler),
            "missing sample or memory regression: tree={tree} KiB (limit 1 GiB), rustc={compiler} KiB (limit 768 MiB)"
        );
        if let Ok(peak) = fs::read_to_string("/sys/fs/cgroup/memory.peak") {
            eprintln!("container_peak_bytes={}", peak.trim());
        }
    }
}

fn suite(large: bool) {
    if large {
        let limit = fs::read_to_string("/sys/fs/cgroup/memory.max")
            .expect("large builds require a Linux cgroup v2 memory limit");
        assert!(
            bounded(&limit),
            "large builds require a memory limit of at most 3 GiB"
        );
    }
    let (size, lines, labels) = if large {
        (800, 65536, 10000)
    } else {
        (128, 512, 512)
    };
    let root = std::env::temp_dir().join(format!("fbl-scale-{}-{size}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let game = root.join("scale");
    fs::create_dir(&game).unwrap();
    let project = game.join(".fabellum/build");
    let binary = project
        .join("target/debug")
        .join(format!("scale{}", std::env::consts::EXE_SUFFIX));
    let check = |name: &str, body: String, expected: usize| {
        let source = format!("label start:\n{body}");
        fs::write(game.join("story.fbl"), &source).unwrap();
        let start = Instant::now();
        fabellum_cli::build::transpile(&source, Flavor::Terminal).unwrap();
        eprintln!("{name} generation_us={}", start.elapsed().as_micros());
        measure(
            Command::new(env!("CARGO_BIN_EXE_fabellum"))
                .env_remove("CARGO_TARGET_DIR")
                .arg("build")
                .arg(&game),
            large,
        );
        eprintln!(
            "source_bytes={} binary_bytes={}",
            project.join("src/main.rs").metadata().unwrap().len(),
            binary.metadata().unwrap().len()
        );
        let output = Command::new(&binary).current_dir(&game).output().unwrap();
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(text.lines().count(), expected);
        if name == "mixed-warm" {
            assert_eq!(text.lines().next(), Some("w"));
        }
        if name == "labels" {
            assert_eq!(text.trim(), "done");
        }
    };
    check(
        "mixed",
        "    narrator \"h\"\n    show e happy\n    scene street\n".repeat(size),
        size * 3,
    );
    check(
        "mixed-warm",
        "    narrator \"w\"\n    show e happy\n    scene street\n".repeat(size),
        size * 3,
    );
    check("dialogue", "    narrator \"hello\"\n".repeat(lines), lines);
    check(
        "pauses",
        "    narrator \"hello\"\n    pause 0.0\n".repeat(size),
        size,
    );
    let mut chain = String::from("    jump l0\n");
    for i in 0..labels - 1 {
        writeln!(chain, "label l{i}:\n    jump l{}", i + 1).unwrap();
    }
    writeln!(chain, "label l{}:\n    narrator \"done\"", labels - 1).unwrap();
    check("labels", chain, 1);
    let menus = if large { 2048 } else { 64 };
    let choice = "        \"hidden\" if false:\n            pass\n";
    let end = "    narrator \"done\"\n";
    check(
        "menus",
        format!("    menu:\n{choice}").repeat(menus) + end,
        1,
    );
    check(
        "wide-menu",
        format!("    menu:\n{}{end}", choice.repeat(menus.max(256))),
        1,
    );
    imported_game(&game, &binary, size, large);
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[cfg(feature = "e2e")]
fn small_games() {
    suite(false);
}

#[test]
#[ignore = "requires isolated Linux cgroup <= 3 GiB"]
fn large_games() {
    suite(true);
}

#[test]
fn memory_limits_cover_the_linux_baseline_but_reject_regressions() {
    assert!(within_budget(563_620, 373_464));
    assert!(within_budget(1_048_576, 786_432));
    assert!(!within_budget(1_048_577, 373_464));
    assert!(!within_budget(563_620, 786_433));
    assert!(!within_budget(0, 0));
}
