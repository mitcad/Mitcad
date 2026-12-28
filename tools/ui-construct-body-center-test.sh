#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ConstructCommands.cpp app/resources/layout/default.json
# check-all sources: core/model/src/features/construction core/model/src/features/geom_ref.rs tools/cli
# check-all sources: tools/ui-scripts/construct-body-center.mitcad-ui tools/ui-scripts/construct-body-center.json
# Point at Body Center of Mass (mitcad#4148) through the real UI, the input
# script tools/ui-scripts/construct-body-center.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/construct-body-center.json: a box and a
# surface body): the command on the box picked in the Browser adds the
# point at the box's center as one undo step; on the surface body the panel
# says that a solid body is needed and nothing is added; Undo and Redo. In
# the Docked layout, then in the Floating one.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-construct-body-center-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-construct-body-center.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/construct-body-center.mitcad-ui
"$cli" run "$here/ui-scripts/construct-body-center.json" --save "$work/construct-body-center.mitcad" || exit 1
ui_start_display

# run <layout> [app arguments...]: the input script in one layout.
run() {
  local layout=$1
  shift
  cp "$work/construct-body-center.mitcad" "$work/construct-body-center-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/construct-body-center-$layout.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "body center driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Added Point at Body Center of Mass as F' "the point added on the box ($layout)"
  ui_expect_log "needs a solid body; the body picked is a surface body" \
    "the surface body refused in words ($layout)"
  ui_expect_log 'TestDriver: done' "Point at Body Center of Mass ($layout)"
}

if ui_layout_part docked; then
  run docked
fi
run floating --chrome=floating
ui_finish 'UI point at body center of mass'
