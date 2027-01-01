#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/DisplayMeshes.cpp app/framework/DocumentSession.cpp
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/DrawingWorkspaceViewPreview.cpp
# check-all sources: app/commands/SweepCommands.cpp geometry/src/drawing.cpp tools/cli
# check-all sources: tools/ui-scripts/closed-spring-8169.json tools/ui-scripts/closed-spring-preview-8169.mitcad-ui
# check-all sources: tools/ui-scripts/closed-spring-drawing-8169.mitcad-ui
# A closed-wound spring of 46.5 turns through the real UI (mitcad#8169), on a
# design that mitcad-cli makes: in the Floating layout its preview keeps the last
# complete picture until its long face is drawn, also with OK at once
# (closed-spring-preview-8169.mitcad-ui); in the Docked one a view of it being
# placed stops its projection at Esc and when the drawing closes
# (closed-spring-drawing-8169.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-closed-spring-8169-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-closed-spring-8169.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/closed-spring-8169.json" --save "$work/spring.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
ui_start_display

# run <script> <chrome> <what>: the input script once.
run() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1 MITCAD_TEST_CHROME=$2
  ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs "--chrome=$2" --open "$work/spring.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "closed spring driver timed out ($3)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'TestDriver: done' "$3"
  UI_RUNNER=""
}

run closed-spring-preview-8169.mitcad-ui floating 'the last complete picture until the wire is drawn (Floating)'
run closed-spring-drawing-8169.mitcad-ui docked 'the projection stopped at Esc and at closing (Docked)'
ui_finish 'UI closed-wound spring: preview and drawing'
