#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>
set -euo pipefail

proc=$1
shift
samples=$(mktemp)
trap 'rm -f "$samples"' EXIT
"$@" &
pid=$!
while kill -0 "$pid" 2>/dev/null; do
    awk -v root="$pid" -f scripts/build-rss.awk "$proc"/[0-9]*/status >>"$samples"
    sleep 0.05
done
wait "$pid"
awk '
    $1 > tree { tree = $1 }
    $2 > compiler { compiler = $2 }
    END {
        print "tree_rss_kib=" tree+0, "rustc_hwm_kib=" compiler+0
        if (!tree || !compiler) exit 1
    }
' "$samples"
