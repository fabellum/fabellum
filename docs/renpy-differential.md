# Differential acceptance against Ren'Py

The [suite](../crates/fabellum-cli/tests/scenarios/conformance) targets
Ren'Py 8.6.2. Run only the trusted fixtures in this repository. Both engines
may execute Python, and a temporary directory does not sandbox arbitrary code.

## Running both engines

On Linux install Xvfb, xauth, Mesa, ALSA development files and GNU timeout.
Extract the official SDK outside the repository. From the engine root run

```sh
export FBL_RENPY=/absolute/path/to/renpy-8.6.2-sdk/renpy.sh
cargo test --locked -p fabellum-cli --test cli_e2e --features e2e scenarios::sdk_suite::compare_with_renpy -- --exact --ignored --nocapture
```

The parent checks discovery, requires both engines and runs all cases serially
on a single virtual display. The existing display runner imposes a 15 minute
limit. Each SDK launch has a 45 second limit. Missing or incomplete output,
a different SDK release, leftover choices and nonzero exits fail the test.
An environment failure provides no compatibility evidence.

To check the reference driver before a full run, start with the controls.
To isolate one disagreement, replace the filter with the specific test name.
Use the normal cargo test command inside Xvfb for individual GUI cases.

```sh
FBL_COMPARE=sdk xvfb-run -a cargo test --locked -p fabellum-cli --test cli_e2e conformance::control:: -- --ignored --test-threads=1
xvfb-run -a cargo test --locked -p fabellum-cli --test cli_e2e conformance::api::jump_finally -- --ignored --test-threads=1
```

## Independent diagnostics

On machines without the SDK, run the candidate against the written
expectations. Omit the pixel cases to avoid opening windows.

```sh
FBL_COMPARE=fabellum cargo test --locked -p fabellum-cli --test cli_e2e conformance:: -- --ignored --skip conformance::pixels::
```

This command is expected to fail until unsupported inputs are implemented.
The regular suite exercises the comparison logic, malformed trace handling,
a generated PNG and the three control projects. With the e2e feature it also
checks the minimum count per group. No SDK download occurs in ordinary CI.

## What is compared

| Group | Cases | Evidence |
| --- | ---: | --- |
| control | 3 | Dialogue, both paths through a menu and call, filtered choices |
| initialization, functions, collections, objects | 41 | Reuse the [Python projects](renpy-compatibility.md#python-and-initialization) unchanged |
| api | 27 | Package, exports and store imports, aliases, dynamic lookups, errors, dialogue, menu results, call stack, jumps and calls |
| services | 20 | Channel state, seen flags, image tags, layers, screens, screen actions and random bounds |
| lifecycle | 10 | Slots, overwrite, metadata, state after load, callbacks, nested returns and rollback |
| pixels | 2 | Declarative and Python-driven scene, show and hide with identical PNGs |
| signatures | 3 | Runtime inspection of renpy, renpy.music and renpy.sound |

The reference driver adds a separate observer script and Python module to
a fresh game directory. The observer calls start, advances dialogue, records
captions and invokes the chosen SDK action on a timer. It writes the trace
only after the story returns. Home and save paths are private to each run.
The observer adds a call frame, so stack tests check relative depth.
Its minimal say and choice screens do not measure default UI typography.

Each terminal project requires a warning-free import, graphics generation,
a native build and exact output. The reference transcript must also match
the written fixture. An incorrect result shared by both engines still fails.
Investigate SDK disagreements before changing any expectation. A failure at
import says nothing about later stages. State is observed through branches,
including identity and mutation tests. The save cases load within the game.
The existing [restart suite](renpy-compatibility.md#saving-and-revisiting-imported-choices)
checks separate Fabellum processes.

The pixel cases capture three dialogue waits at 960 x 600 logical resolution.
Three interior probes per wait check the sprite and two background regions
against the authored colors and against the other engine, with a tolerance
of eight per channel. Text rasterization, audio output, arbitrary game assets
and binary save interchange are outside this comparison.

## API inventory

Run the following from `crates/fabellum-cli/tests/scenarios/conformance`.

```sh
uv run --no-project python -B -m unittest test_probe
uv run --no-project python -B source_inventory.py /path/to/renpy-source > /tmp/renpy-api.json
```

The scanner reads Python ASTs without importing the source tree. It follows
explicit exports and direct audio definitions. It lists unresolved aliases
separately. Source declarations can differ from decorated or compiled functions.
For the live inventory, use the reference mode from the engine root.

```sh
FBL_COMPARE=sdk xvfb-run -a cargo test --locked -p fabellum-cli --test cli_e2e conformance::signatures:: -- --ignored --test-threads=1 --show-output
```

Each live case runs the same introspection code in a game on both sides
in the default mode. It checks public routines, classes and directly declared
public methods, including parameter order, names, kinds and JSON-compatible
defaults. Other defaults are represented by type. An unavailable signature
is recorded as null. Extra candidate names are allowed. A passing signature
comparison cannot establish behaviour, which requires separate game cases.

## Initial evidence

The first Fabellum-only run on macOS passed six of 104 non-graphical cases.
The other 98 stopped on import warnings. There is no live SDK or differential
pixel result in this baseline. These figures are case counts, not a percentage
of Ren'Py features or games supported.
