#!/bin/bash
# SPDX-License-Identifier: AGPL-3.0-only
set -euo pipefail

mode=${1:-compare}
case "$mode" in
    controls|sdk|compare|verify) ;;
    *) echo "Usage: renpy-tests [controls|sdk|compare|verify]" >&2; exit 2 ;;
esac
if [[ ! -f /sdk.tar.bz2 ]]; then
    echo "Mount the Ren'Py 8.6.2 SDK archive read-only at /sdk.tar.bz2" >&2
    exit 1
fi

sdk=$(mktemp -d)
tar -xjf /sdk.tar.bz2 -C "$sdk" --strip-components=1
export FBL_RENPY="$sdk/renpy.sh"
if [[ ! -x "$FBL_RENPY" || ! -x "$sdk/lib/py3-linux-$(uname -m)/renpy" ]]; then
    echo "Archive lacks a Linux launcher for $(uname -m)" >&2
    exit 1
fi
cat "$sdk/renpy/vc_version.py"
suite=(cargo test --locked -p fabellum-cli --test cli_e2e --features e2e)
echo '=== SDK controls ==='
FBL_COMPARE=sdk timeout 4m xvfb-run -a "${suite[@]}" conformance::control:: -- --ignored --test-threads=1
case "$mode" in
    verify)
        echo '=== SDK save, load and rollback ==='
        FBL_COMPARE=sdk timeout 9m xvfb-run -a "${suite[@]}" conformance::lifecycle:: -- --ignored --test-threads=1
        echo '=== Scene comparison ==='
        timeout 5m xvfb-run -a "${suite[@]}" scenarios::conformance::pixels::scene_control -- --exact --ignored
        ;;
    sdk)
        echo '=== SDK reference cases ==='
        FBL_COMPARE=sdk timeout 15m xvfb-run -a "${suite[@]}" conformance:: -- --ignored --skip conformance::control:: --test-threads=1
        ;;
    compare)
        echo '=== SDK vs Fabellum ==='
        "${suite[@]}" scenarios::sdk_suite::compare_with_renpy -- --exact --ignored --nocapture
        ;;
esac
