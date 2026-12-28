#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>
set -euo pipefail

cd "$(dirname "$0")/.."
# Only suites with their own backend selection run separately.
FBL_E2E_FSM=1 cargo test -p fabellum-cli --test cli_e2e -- --test-threads=2 \
    --skip graphics:: --skip scenarios::machine::
