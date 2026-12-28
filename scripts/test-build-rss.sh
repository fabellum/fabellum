#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>
set -euo pipefail

cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

status() {
    mkdir -p "$tmp/$1"
    printf 'Name:\t%s\nPid:\t%s\nPPid:\t%s\nVmHWM:\t%s kB\nVmRSS:\t%s kB\n' \
        "$2" "$1" "$3" "$4" "$5" >"$tmp/$1/status"
}

# Descendants can precede their parents. One process exited during sampling.
status 10 rustc 30 180 110
status 20 rustc 30 90 60
status 30 cargo 40 400 20
status 40 fabellum 1 25 10
status 50 rustc 1 900 800
mkdir "$tmp/60"
status 70 ld 10 70 50
sample=$(awk -v root=40 -f scripts/build-rss.awk "$tmp"/*/status "$tmp/60/status")
[[ $sample == '250 180' ]]
# No summing individual high water marks or unrelated processes.
sample=$(awk -v root=50 -f scripts/build-rss.awk "$tmp"/*/status "$tmp/60/status")
[[ $sample == '800 900' ]]
sample=$(awk -v root=60 -f scripts/build-rss.awk "$tmp"/*/status "$tmp/60/status")
[[ $sample == '0 0' ]]

# Two samples peak at different times. The child PID is known inside the
# fake build, so exercise discovery and exit propagation without Linux.
cat >"$tmp/build" <<'BUILD'
set -eu
mkdir "$1/$$"
report() {
    printf 'Name: rustc\nPid: %s\nPPid: 1\nVmHWM: %s kB\nVmRSS: %s kB\n' \
        "$$" "$1" "$2" >"$dir/new"
    mv "$dir/new" "$dir/status"
    sleep 0.3
}
dir="$1/$$"
report 400 300
report 500 100
BUILD
mkdir "$tmp/proc"
result=$(bash scripts/measure-build.sh "$tmp/proc" bash "$tmp/build" "$tmp/proc")
[[ $result == 'tree_rss_kib=300 rustc_hwm_kib=500' ]]
rc=0
bash scripts/measure-build.sh "$tmp/proc" bash -c 'exit 23' || rc=$?
[[ $rc == 23 ]]
if bash scripts/measure-build.sh "$tmp/proc" true >/dev/null; then
    echo "Missing compiler sample went undetected" >&2
    exit 1
fi
