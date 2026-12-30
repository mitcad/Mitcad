#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FilletCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: core/model/src/document.rs core/model-api/src/lib.rs app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/fillet-chamfer-bodies.mitcad-ui tools/ui-scripts/fillet-chamfer-bodies.json tools/cli
# Fillet and Chamfer on the edges of two bodies in one command (mitcad#3829,
# GitHub mitcad/Mitcad#1338) through the real UI, in the Floating and the
# Docked layout: the shared input script
# tools/ui-scripts/fillet-chamfer-bodies.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/fillet-chamfer-bodies.json): two blocks apart. A
# Chamfer whose one set holds an edge of each body previews both, a size too
# big for the second names it and keeps OK off, and OK adds a chamfer to each
# body as one undo step; Cancel adds nothing; a Fillet of a selection made
# before it on both bodies adds a fillet to each, one Undo and Redo for both; a
# set for each body keeps its own value and Tangent Chain; an edit takes its
# own body only; save and reopen keep each.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-fillet-chamfer-bodies-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-fillet-chamfer-bodies.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/fillet-chamfer-bodies.mitcad-ui
"$cli" run "$here/ui-scripts/fillet-chamfer-bodies.json" --save "$work/made.mitcad" || exit 1
ui_start_display

# bodies layout [app arguments]: the script's steps in one layout, on a
# fresh copy of the design (the script saves and opens it again by name).
bodies() {
  echo "=== Fillet and Chamfer on two bodies, $1"
  shift
  cp "$work/made.mitcad" "$work/fillet-chamfer-bodies.mitcad" || { ui_fail 'the design could not be copied'; return; }
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/fillet-chamfer-bodies.mitcad"
  for _ in $(seq 1 1800); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Fillet and Chamfer on two bodies driver timed out'; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Preview Chamfer: failed: Body2: ' 'a chamfer too big for the second body names it'
  ui_expect_log 'Chamfer: 2 features added as one undo step' 'OK adds a chamfer to each body'
  ui_expect_log 'Fillet: 2 features added as one undo step' 'OK adds a fillet to each body of the selection'
  ui_expect_log 'Preview Chamfer: not built: An edit changes the feature of one body' \
    'an edit takes the edges of its own body only'
  ui_expect_log 'TestDriver: done' 'each body gets its own feature, undone and reopened as one'
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  bodies "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  bodies "Docked" --chrome=docked
fi
ui_finish 'UI fillet and chamfer on two bodies'
