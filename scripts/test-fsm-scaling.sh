#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>
# Native builds in a temporary project. Only a memory-limited Linux container
# may opt into the large cases. Never stress the old generator on the host.
set -euo pipefail

cd "$(dirname "$0")/.."
cli="$PWD/target/debug/fabellum"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
game="$tmp/scale"
mkdir "$game"
source_file="$game/story.fbl"
project="$game/.fabellum/build"
size=128
labels=512
lines=512
if [[ ${1:-} == --large ]]; then
    limit=$(cat /sys/fs/cgroup/memory.max)
    if [[ ! $limit =~ ^[0-9]+$ ]] || (( limit > 3221225472 )); then
        echo "Large builds require a cgroup memory limit of at most 3 GiB" >&2
        exit 1
    fi
    size=800
    labels=10000
    lines=65536
fi

measure() {
    TIMEFORMAT="build_seconds=%3R"
    if [[ -r /proc/self/status ]]; then
        time bash scripts/measure-build.sh /proc "$cli" build --fsm "$game"
    else
        time "$cli" build --fsm "$game"
    fi
    local output="$tmp/$1.out"
    "$project/target/debug/scale" </dev/null >"$output"
    [[ $(wc -l <"$output") -eq $2 ]]
    printf '%s source_bytes=%s binary_bytes=%s\n' "$1" \
        "$(wc -c <"$project/src/main.rs")" "$(wc -c <"$project/target/debug/scale")"
    if [[ -r /sys/fs/cgroup/memory.peak ]]; then
        echo "Container peak so far (bytes) $(cat /sys/fs/cgroup/memory.peak)"
    fi
}

awk -v n="$size" 'BEGIN {
    print "label start:"
    for(i=0;i<n;i++) print "    narrator \"h\"\n    show e happy\n    scene street"
}' >"$source_file"
measure mixed "$((size*3))"
awk -v n="$lines" 'BEGIN {
    print "label start:"
    for(i=0;i<n;i++) print "    narrator \"hello\""
}' >"$source_file"
measure dialogue "$lines"
awk -v n="$size" 'BEGIN {
    print "label start:"
    for(i=0;i<n;i++) print "    narrator \"hello\"\n    pause 0.0"
}' >"$source_file"
measure pauses "$size"
awk -v n="$labels" 'BEGIN {
    print "label start:\n    jump l0"
    for(i=0;i<n;i++) {
        print "label l" i ":"
        if(i+1<n) print "    jump l" (i+1)
        else print "    narrator \"done\""
    }
}' >"$source_file"
measure labels 1
grep -qx done "$tmp/labels.out"
