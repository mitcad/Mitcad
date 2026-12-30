#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/framework/CommandSession.cpp app/framework/JointHighlight.cpp
# check-all sources: app/MainWindowJointHighlight.cpp core/model/src/thread_seat.rs core/model/src/joints.rs
# check-all sources: core/model/src/features/mount_thread.rs core/model/src/features/joint.rs
# check-all sources: core/model/src/document/joints.rs core/model/src/document/mounts.rs core/model-api/src/joints.rs
# check-all sources: tools/cli tools/ui-scripts/joint-gap.json tools/ui-scripts/joint-gap.mitcad-ui
# check-all sources: tools/ui-scripts/joint-gap-reopen.mitcad-ui
# The Joint panel's Gap between two threaded parts (mitcad#6756) through the
# real UI, on a design that mitcad-cli makes
# (tools/ui-scripts/joint-gap.json):
#   - tools/ui-scripts/joint-gap.mitcad-ui joins a plug and a socket on
#     their connection points, types a Gap that the plug follows at once,
#     sees the panel tell when the threads no longer meet, undoes and redoes
#     the joint and saves the design;
#   - tools/ui-scripts/joint-gap-reopen.mitcad-ui opens it again and finds
#     the value, gives an expression and empties it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-gap-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-joint-gap.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
design=$work/joint-gap.mitcad
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/joint-gap.json" --save "$design" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli run joint-gap.json failed'; exit 1; }
ui_start_display

# run_phase <script>: one of the scripts on the design.
run_phase() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --open "$design"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1: its steps"
}

run_phase joint-gap
run_phase joint-gap-reopen
ui_finish 'UI Gap of a joint of threaded parts'
