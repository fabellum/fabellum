#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>
set -euo pipefail

cd "$(dirname "$0")/.."
# The workspace suite already runs the reference backend, the explicit
# comparisons in machine and the native checkpoint tests. Exclude only
# legacy slot/replay cases and the suites with their own backend selection.
FBL_E2E_FSM=1 cargo test -p fabellum-cli --test cli_e2e -- --test-threads=2 \
    --skip graphics:: --skip scenarios::machine:: \
    --skip saves_and_loads_a_checkpoint \
    --skip saves_during_a_menu_choice_preserves_the_dialogue \
    --skip the_overlay_statement_lists_slots_and_back_or_load \
    --skip a_load_resumes_at_the_saved_line_not_the_label_top \
    --skip a_load_restores_the_label_entry_state_not_the_save_point_state \
    --skip a_load_counts_the_resume_point_from_the_called_label_top \
    --skip demo_example_showcases_menu_gallery_and_saves \
    --skip demo_load_resumes_at_the_saved_line \
    --skip imported_sprite_depth_survives_a_costume_change_and_save \
    --skip scenarios::two_saved_choices_replay_in_order_without_reprompting
