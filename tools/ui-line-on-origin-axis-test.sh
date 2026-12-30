#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/PickContext.cpp app/PickContext.hpp app/OcctViewer.cpp app/view/PickListView.cpp
# check-all sources: app/view/OriginPreference.cpp app/framework/CommandSession.cpp tools/cli
# check-all sources: tools/ui-scripts/line-on-origin-axis.mitcad-ui tools/ui-scripts/line-on-origin-axis.json
# A line of one's own drawn on an origin axis (mitcad#7716) through the real
# UI: the input script tools/ui-scripts/line-on-origin-axis.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/line-on-origin-axis.json).
# Outside the sketch, the origin shown, the hover and a click take the line,
# solid or construction, held on the axis or free, in the default view at
# two zooms and from the top; a body's edge on an axis likewise; Revolve's
# Axis takes the construction line, also when it starts from the edited
# sketch. The axis is picked beside the lines and from the pick list.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-line-on-origin-axis-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-line-on-origin-axis.XXXXXX") || exit 1
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_HOVER=1
export MITCAD_TEST_INPUT=$here/ui-scripts/line-on-origin-axis.mitcad-ui
"$cli" run "$here/ui-scripts/line-on-origin-axis.json" --save "$work/line-on-origin-axis.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/line-on-origin-axis.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "line on origin axis driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' \
  "one's own line and edge are picked before the axis under them, and the axis beside them and from the list"
ui_finish 'UI line on an origin axis'
