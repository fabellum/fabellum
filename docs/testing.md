# End-to-end tests

Run `cargo test --workspace -- --test-threads=2` for the default suite.
It includes terminal playthroughs, import, native builds, the graphics fixture
compiler and the PNG reader. Rust lists windowed cases as ignored.

## Virtual display

On Ubuntu install `xvfb xauth libgl1-mesa-dri libglx-mesa0 libasound2-dev`
alongside Rust and build tools. From the repository root run

```sh
scripts/test-graphics.sh
scripts/test-graphics.sh layers
```

The optional argument filters test names below `graphics::`. An empty
selection fails. The script runs games serially under Xvfb with Mesa software
rendering and an ALSA null device. It uses a private build cache for the
duration of the suite. A 15-minute timeout bounds the run. The same script
runs in Linux CI. On macOS, use the default suite locally and the Linux
runner for pixel checks.

## Writing a scenario

- Start from a short story in a new scratch project. Give each test a unique
  tag. Keep files, including saves and achievements, inside the game directory.
- For imports, write the source tree, run the CLI and check both the resulting
  script and diagnostics. Play the imported story when control flow changes.
- In `crates/fabellum-cli/tests/scenarios/mod.rs`, use
  `Story::build("tag", source)` once and `story.play("2\n")` for each input.
  Each call starts a process with the same saves. Check the selected branch,
  absence of competing branches, and what happens on EOF.
- For graphics, copy the pattern in `tests/graphics/layers.rs`. Mark the
  windowed test with `#[ignore = "virtual display: scripts/test-graphics.sh"]`.
  Create a `graphics_project`, write the story and small, contrasting PNGs,
  then call `play(project.path())`. Use a separate ordinary test for
  transpilation. Run the windowed case through the script.
- Capture several stages in one playthrough with distinct `save` slots.
  Read the PNGs with `Frame::read`. Probe inside shapes in 960 × 600
  coordinates. The helper tolerates eight levels per RGB channel and maps
  coordinates to the captured resolution. For text, check a region for ink.
  Check the same region after the expected change, such as hiding a sprite.
  Asset logs establish loading only. A frame assertion establishes visibility.
- Keep audio assertions limited to loading and signal data. The null device
  cannot establish how playback sounds on a physical device.

A new regression should first fail on the original behavior. Keep the fixture
small enough to run on CI. Record large memory and latency experiments
separately so routine tests stay bounded.
