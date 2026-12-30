# Ren'Py import acceptance contract

These examples specify a proposed subset of the importer. The current
language is documented in [FBL v0.1](../spec/fbl-0.1.md). Each example
starts with Ren'Py input and leaves the choice of FBL representation open.

See [Differential acceptance](renpy-differential.md) for SDK comparisons,
Python API inspection and the separate Linux display gate.

## Running a group

From the repository root, replace `composite` with `tags`, `depth`,
`transforms`, `screens` or `atl`. The last command runs every pending group.

```sh
cargo test --locked -p fabellum-cli --test cli_e2e --features e2e roadmap::composite:: -- --ignored --test-threads=1
cargo test --locked -p fabellum-cli --test cli_e2e --features e2e roadmap::matrix::interactions -- --ignored
cargo test --locked -p fabellum-cli --test cli_e2e --features e2e roadmap:: -- --ignored --test-threads=1
```

- `invalid_input` checks the diagnostic file, physical line and offending
  construct. A generic unsupported-feature warning can satisfy a negative
  case. Each group also needs its positive `acceptance` test.
- `acceptance` requires warning-free import, generation for both backends
  and a playable terminal fixture. On Linux with `e2e`, it then starts an
  isolated Xvfb child for the group, builds graphics games and reads pixels.
  A failure earlier in the pipeline prevents later checks from running.
  Other platforms cannot certify the pixel assertions.
- The regular `coverage` test protects the known diagnostics in
  [catalog.rs](../crates/fabellum-cli/tests/scenarios/roadmap/catalog.rs).
  Once a complete group passes, replace just its `Case::gaps()` arm with
  `&[]`. Run `cargo test --locked --workspace --features e2e`. This promotes
  the group to normal CI including graphics and scaling. The interaction
  group activates when composites, tags, depth and transforms are enabled.
  The explicit strict entry points remain available for focused runs.
- The GPU suite uses one display and a shared build cache. Manual strict
  runs use one isolated display per group. Serial execution bounds concurrent
  native builds. No visible desktop session is required.

## Behaviour under test

The [matrix](../crates/fabellum-cli/tests/scenarios/roadmap/matrix/) groups
many cases into one game. Counts below are parameter rows, not Rust test
functions. The three reference rows exercise the same machinery on basic
images. Each batch imports the story before the declarations in a second
file. Every row starts with a new scene.

| Group | Rows | Expected result |
| --- | ---: | --- |
| Composite | 32 | Clip layers to the 180 × 380 canvas, paint in source order, retain transparency outside content. Include negative offsets, nesting, alpha and scaling. |
| Tags | 24 | Two instances of one image can occupy different slots. Replacing and hiding a tag affects only that instance. |
| Depth | 24 | Evaluate the integer expression at show time. Greater depth paints last. For equal depths, the later newly shown sprite paints last. Check both insertion orders. |
| Transforms | 32 | Bind positional, named and default arguments per call. Preserve independent placement and alpha properties in either order. |
| Screen overlays | 12 | Place an explicitly sized asset with positional or named coordinates. Hiding the screen reveals the background. |
| Animation | 60 | Sample inline and named motion in both directions. Check linear and cosine ease, repeated and parallel tracks, show events, centering and signed offsets. |
| Interactions | 32 | A tagged composite retains the evaluated depth after a variable change. Removing either instance reveals the correct remaining image. |

Each batch captures at most 64 waits. The test inserts a restart branch
into the imported script. The first run saves at the first wait. A new
process loads that slot before the scene setup and must produce the same
sequence of referenced colours with no extra waits. Coordinates are in a
960 × 600 frame, with an eight-level tolerance per RGB channel.

For deterministic ATL playback, the proposed smoke clock advances by the
scripted duration of each timed pause before the capture. A restored pause
advances only by its remaining duration. A one-millisecond sample probes
the beginning of motion. Ease uses (1 − cos(πt)) / 2 for normalized time t.
Arbitrary Python callbacks are outside this subset and require a diagnostic.

### Screen actions

For each of three value sets (integers, Unicode strings including an empty
string, and computed expressions), exercise all eight visibility masks for
three conditional routes plus an unconditional fallback. Select each
visible route once, giving 60 selections across three games. Visible labels
must be numbered consecutively and the chosen value must reach the caller.
Static and dynamic navigation check Call, Jump and Return. The saved menu
and rollback test reuses the native conditional-menu renderer trace and
takes a different branch after rewinding.

### Resource limits

The proposed fixture budget is 2 MiB of generated Rust per batch. The
scaling suite runs repeated imported scenes for enabled groups, compares
half and full inputs for both backends, and builds and runs the terminal
game. Doubling the input may at most triple source size, capped at 16 MiB.
The existing isolated Linux job applies its compiler and process-tree
memory limits. The regular small run checks generation and playback.
These checks do not measure frame latency or physical GPU memory.
