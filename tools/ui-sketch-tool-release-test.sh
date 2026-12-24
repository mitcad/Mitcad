#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp app/sketch/ToolTurn.hpp
# check-all sources: app/sketch/EditTools.cpp app/sketch/SketchBlocks.cpp app/MainWindowJobs.cpp
# check-all sources: app/framework/DocumentSession.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp
# check-all sources: tools/ui-scripts/sketch-tool-release.mitcad-ui tools/ui-scripts/sketch-symmetry-center.json tools/cli
# The button's release and Esc while a sketch tool's own job computes
# (mitcad#6161), through the real UI on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-symmetry-center.json): inside the event loop of
# Symmetry's own constraint job, the driver sends the release of its last
# pick, then in a second round Esc; each takes effect once the job has
# ended, and the tool ends. Create Block's release is lost behind the
# progress dialog, and the tool ends without it. The steps are
# tools/ui-scripts/sketch-tool-release.mitcad-ui, which
# tools/ui-windows-sketch-tool-release-test.ps1 runs on Windows and
# tools/ui-macos-sketch-tool-release-test.sh on macOS.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-tool-release-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-tool-release.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
# The constraint's wait runs an event loop; the block's shows the dialog.
export MITCAD_TEST_JOB_SLEEP_MS=sketch.add_constraint=200,add_sketch_block=1200
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-tool-release.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-symmetry-center.json" --save "$work/sketch-tool-release.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/sketch-tool-release.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch tool release driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log "Sketch release goes on: the tool's step has ended" "the release inside the constraint's job ends the tool after it"
ui_expect_log "Sketch Esc goes on: the tool's step has ended" "Esc inside the constraint's job ends the tool after it"
ui_expect_log "Sketch release behind a dialog: taken after the tool's step" 'the release behind the progress dialog ends Create Block'
ui_expect_log 'TestDriver: done' 'a release or Esc while a sketch tool computes'
ui_finish 'UI release and Esc while a sketch tool computes'
