#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamMachinesDialog.cpp app/cam/CamMachinesDialog.hpp app/cam/MainWindowCam.cpp core/model/src/cam/library.rs tools/cli
# check-all sources: app/cam/CamLibrariesDialog.cpp app/cam/CamLibraryPanel.cpp app/cam/CamLibraryItems.cpp
# check-all sources: tools/ui-scripts/cam-default-machine.mitcad-ui tools/ui-scripts/cam-default-machine-missing.mitcad-ui tools/ui-scripts/cam-default-machine.json
# The default machine for new setups (mitcad#2805, app/COMMANDS.md
# "Machines and Tools…"), on a design with a router first, a lathe with a
# turning tool and a setup on the router
# (tools/ui-scripts/cam-default-machine.json):
#   - tools/ui-scripts/cam-default-machine.mitcad-ui: Default for new
#     setups ticked on the lathe; New Setup chooses the design's copy, an
#     edit keeps its setup's machine; in a new design New Setup copies the
#     lathe in with its tool (undoable) and reuses that copy; a machine of
#     the design by that id stays (the copy comes in as lathe-2); cleared,
#     New Setup chooses the first machine again.
#   - tools/ui-scripts/cam-default-machine-missing.mitcad-ui: MitCad started
#     again with those settings and an empty library: New Setup adds
#     nothing, its panel says why and opens on the first machine.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-default-machine-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-default-machine.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
"$CLI" run "$here/ui-scripts/cam-default-machine.json" --save "$WORK/cam-default-machine.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display

# run_script input: MitCad on the design driven by the input script to its
# end; fails when the driver did not finish.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1
  ui_start_app --ui=qt --no-mcp --open "$WORK/cam-default-machine.mitcad"
  for _ in $(seq 1 1000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM default machine driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
}

echo "--- Default for new setups"
mkdir -p "$WORK/cam-library"
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
run_script cam-default-machine.mitcad-ui
ui_expect_log 'TestDriver: done' "the default ticked, chosen, copied into a new design, undone, kept apart, cleared"

echo "--- The default gone from the library"
mkdir -p "$WORK/empty-library"
export MITCAD_CAM_LIBRARY_DIR=$WORK/empty-library
run_script cam-default-machine-missing.mitcad-ui
ui_expect_log 'TestDriver: done' "New Setup says the default is gone and opens on the first machine"

ui_finish "UI CAM default machine: Default for new setups, New Setup copies and chooses it"
