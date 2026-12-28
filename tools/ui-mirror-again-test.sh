#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PatternCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/framework/CommandPanel.cpp app/MainWindow.cpp core/model/src/features/mirror.rs tools/cli
# check-all sources: tools/ui-scripts/mirror-again.mitcad-ui tools/ui-scripts/mirror-again.json
# Mirror across two planes with Shift + click on OK (mitcad#3095, GitHub
# mitcad/Mitcad#896) through the real UI, the input script tools/ui-
# scripts/mirror-again.mitcad-ui on a design that mitcad-cli makes
# (tools/ui-scripts/mirror-again.json, one asymmetric box): Shift + click
# on Mirror's OK adds the mirror and opens Mirror again with its Type and
# Operation kept and its picks empty; the box and its copy mirrored across
# a second plane with a plain click give four bodies in two Mirror
# features and two undo steps; an edit's OK keeps the plain tooltip;
# Cancel in the run a Shift + click opened keeps the mirror added. In the
# Docked layout, then in the Floating one.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-mirror-again-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-mirror-again.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/mirror-again.mitcad-ui
"$cli" run "$here/ui-scripts/mirror-again.json" --save "$work/mirror-again.mitcad" || exit 1
ui_start_display

# run <layout> [app arguments...]: the input script in one layout.
run() {
  local layout=$1
  shift
  cp "$work/mirror-again.mitcad" "$work/mirror-again-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/mirror-again-$layout.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "mirror again driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Panel Mirror OK Shift-clicked' "Shift + click on Mirror's OK was taken ($layout)"
  ui_expect_log 'Mirror again (Shift+click on OK)' "Shift + click on OK opened Mirror again ($layout)"
  ui_expect_log 'Added mirror of 2 bodies' "the box and its copy mirrored across the second plane ($layout)"
  ui_expect_log 'TestDriver: done' "the mirrors across two planes ($layout)"
}

if ui_layout_part docked; then
  run docked
fi
run floating --chrome=floating
ui_finish 'UI Mirror again'
