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
runner=(cargo test -p fabellum-cli --test cli_e2e --)
if [[ ${1:-} == --binary ]]; then
    runner=("$2")
    shift 2
fi
list=false
if [[ ${1:-} == --list ]]; then
    list=true
    shift
fi
cases=("graphics::${1:-}" --ignored --skip graphics::gui_e2e --test-threads=1)
"${runner[@]}" "${cases[@]}" --list >"$work/list"
count=$(awk '/^graphics::.*: test$/ {n++} END {print n+0}' "$work/list")
if (( count == 0 )); then
    echo 'No matching graphics tests' >&2
    exit 1
fi
if $list; then
    cat "$work/list"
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
unset WAYLAND_DISPLAY

# Keep one X server and one build cache. Each case creates a new game directory.
timeout --kill-after=15s 15m xvfb-run -a -s '-screen 0 1280x800x24 +extension GLX' \
    "${runner[@]}" "${cases[@]}" </dev/null | tee "$work/results"
grep -Fq "test result: ok. $count passed;" "$work/results"
