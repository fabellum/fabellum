#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>
set -euo pipefail

cd "$(dirname "$0")/.."
for dependency in Xvfb xvfb-run xauth timeout; do
    command -v "$dependency" >/dev/null || {
        echo "Missing $dependency. See docs/testing.md for the Linux graphics runner." >&2
        exit 1
    }
done

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/build"
export FBL_E2E_CACHE="$work/build"
export CARGO_TERM_COLOR=never
export FBL_E2E_GRAPHICS=1
export LIBGL_ALWAYS_SOFTWARE=1
export ALSA_CONFIG_PATH="$work/alsa.conf"
echo 'pcm.!default { type null }' > "$ALSA_CONFIG_PATH"
unset WAYLAND_DISPLAY

# Keep one X server and one build cache for all games in this run.
timeout --kill-after=15s 15m xvfb-run -a -s '-screen 0 1280x800x24 +extension GLX' \
    cargo test -p fabellum-cli --test cli_e2e "graphics::${1:-}" -- --ignored --test-threads=1 \
    | tee "$work/results"
grep -Eq 'test result: ok\. [1-9][0-9]* passed' "$work/results"
