#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>
set -euo pipefail

cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export CARGO_TERM_COLOR=never
if [[ ${1:-} == --build-only ]]; then
    FBL_E2E_LINK_GRAPHICS=1 cargo test -p fabellum-cli --test cli_e2e \
        graphics::stories::graphics_stories_compile_without_display -- --exact --nocapture \
        | tee "$work/results"
    grep -Fq "test result: ok. 1 passed;" "$work/results"
    exit 0
fi
list=false
if [[ ${1:-} == --list ]]; then
    list=true
    shift
fi
cargo test -p fabellum-cli --test cli_e2e "graphics::${1:-}" -- --ignored --list >"$work/list"
awk '/^graphics::.*: test$/ {sub(/: test$/, ""); print}' "$work/list" >"$work/native"
if [[ ! -s $work/native ]]; then
    echo 'No matching graphics tests' >&2
    exit 1
fi
# Machine fixtures explicitly select --fsm and use its snapshot format.
awk '!/^graphics::layers::machine_/' "$work/native" >"$work/reference"
if $list; then
    for backend in reference native; do
        awk -v mode="$backend" '{print mode, $0}' "$work/$backend"
    done
    exit 0
fi
if [[ $(uname -s) != Linux ]]; then
    echo 'Graphics execution requires Linux. Use --list to inspect cases locally.' >&2
    exit 1
fi
for dependency in Xvfb xvfb-run xauth timeout; do
    command -v "$dependency" >/dev/null || {
        echo "Missing $dependency. See docs/testing.md for the Linux graphics runner." >&2
        exit 1
    }
done

mkdir "$work/build"
export FBL_E2E_CACHE="$work/build"
export FBL_E2E_GRAPHICS=1
export LIBGL_ALWAYS_SOFTWARE=1
export ALSA_CONFIG_PATH="$work/alsa.conf"
echo 'pcm.!default { type null }' > "$ALSA_CONFIG_PATH"
unset WAYLAND_DISPLAY FBL_E2E_FSM

# Keep one X server and one build cache. Each case creates a new game directory.
timeout --kill-after=15s 15m xvfb-run -a -s '-screen 0 1280x800x24 +extension GLX' \
    bash -eu -o pipefail -s -- "$work" <<'RUN'
for backend in reference native; do
    mapfile -t cases <"$1/$backend"
    if (( ${#cases[@]} == 0 )); then continue; fi
    if [[ $backend == native ]]; then export FBL_E2E_FSM=1; fi
    echo "Graphics backend $backend"
    cargo test -p fabellum-cli --test cli_e2e -- --ignored --test-threads=1 --exact "${cases[@]}" </dev/null \
        | tee "$1/results"
    grep -Fq "test result: ok. ${#cases[@]} passed;" "$1/results"
done
RUN
