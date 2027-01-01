#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FilletCommands.cpp app/commands/FaceCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/framework/CommandSession.cpp tools/cli
# check-all sources: tools/ui-scripts/press-pull-zero-start.mitcad-ui tools/ui-scripts/press-pull-zero-start.json
# Press Pull and Offset Face start at zero and wait for a distance
# (mitcad#8109) through the real UI, the input script
# tools/ui-scripts/press-pull-zero-start.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/press-pull-zero-start.json): a face, a face
# continued Straight, a profile and an edge at zero show a hint with OK
# disabled and no preview; small distances, negative ones too, typed or
# dragged preview; zero again waits; Repeat and an edit keep their distances.
# Once Floating in a design in mm, once Docked in one in inches. The other
# commands that start so are in their own tests (ui-sheet-extend,
# ui-extend-setback-to, ui-sheet-cut-projected, ui-surface-extrude-signed,
# ui-form), a set Default distance in ui-default-distance.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-press-pull-zero-start-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-press-pull-zero-start.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/press-pull-zero-start.mitcad-ui
sed 's/^]$/  ,{"cmd": "set_units", "length": "in"}\n]/' "$here/ui-scripts/press-pull-zero-start.json" > "$work/inch.json"
"$cli" run "$here/ui-scripts/press-pull-zero-start.json" --save "$work/floating.mitcad" || exit 1
"$cli" run "$work/inch.json" --save "$work/docked.mitcad" || exit 1
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== Press Pull and Offset Face from zero, $layout"
  ui_start_app --ui=qt --no-mcp --chrome="$layout" --open "$work/$layout.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Press Pull zero start driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: zero waits, small distances preview, edits and Repeat keep theirs"
done
ui_finish 'UI Press Pull zero start'
