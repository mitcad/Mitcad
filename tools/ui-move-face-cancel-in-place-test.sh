#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MoveCommands.cpp app/framework/CommandSession.cpp app/framework/DocumentSession.cpp app/framework/ModelWorker.hpp
# check-all sources: app/files/Autosave.cpp app/files/MainWindowAutosave.cpp app/files/MainWindowEditInPlace.cpp
# check-all sources: core/ffi-kernel/src/kernel/abandon.rs core/ffi-kernel/src/kernel/mod.rs core/model-base/src/abandon.rs
# check-all sources: core/model/src/features/move_face.rs geometry/src/move_faces.cpp tools/cli
# check-all sources: tools/ui-scripts/move-face-cancel-in-place.mitcad-ui tools/ui-scripts/edit-in-place-part.json tools/ui-scripts/edit-in-place-holder.json
# Esc and the panel's Cancel end a Move Face of two faces whose preview's
# kernel call does not return, in Edit in Place (mitcad#8153, GitHub
# mitcad/Mitcad#2156): the command ends before the call held returns, the
# edits before stay, the next edit is made and autosaved, and the calls'
# late return changes nothing
# (tools/ui-scripts/move-face-cancel-in-place.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-face-cancel-in-place-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap ui_cleanup EXIT
# In the test's own cache folder, which ui_cleanup takes away with it.
work=$UI_CACHE/move-face-cancel-in-place
mkdir -p "$work/autosave"
"$cli" run "$here/ui-scripts/edit-in-place-part.json" --save "$work/part.mitcad" || exit 1
# The holder made in the part's folder: the link is part.mitcad.
(cd "$work" && "$cli" run "$here/ui-scripts/edit-in-place-holder.json" --save "$work/holder.mitcad") || exit 1
export MITCAD_TEST_AUTOSAVE_SECONDS=2 MITCAD_AUTOSAVE_DIR=$work/autosave
export MITCAD_TEST_INPUT=$here/ui-scripts/move-face-cancel-in-place.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/holder.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'move face cancel in place driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'Esc and Cancel end a held Move Face preview in Edit in Place'
ui_finish 'UI Esc and Cancel during a Move Face preview in Edit in Place'
