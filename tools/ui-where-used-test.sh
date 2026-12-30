#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/WhereUsedDialog.cpp app/framework/WhereUsedDialog.hpp
# check-all sources: app/framework/ParameterField.cpp app/browser/ParametersDialog.cpp app/MainWindow.cpp
# check-all sources: core/model-commands/src/document/parameter_uses.rs core/model-api/src/parameter_uses.rs
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/where-used.mitcad-ui tools/ui-scripts/where-used.json
# Where Used… of a parameter (mitcad#3112, GitHub mitcad/Mitcad#955)
# through the real UI, on a design that mitcad-cli makes
# (tools/ui-scripts/where-used.json): the same uses of width from Edit
# Parameters' row menu, from the width dimension's menu in Sketch1 and from
# Extrude1's Distance field holding the unapplied value (width + gap), whose
# other parameter gap is chosen and shows no use; the selection, the typed
# value and the undo history stay as they were. The steps are
# tools/ui-scripts/where-used.mitcad-ui, run in the Floating and the Docked
# layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-where-used-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-where-used.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/where-used.mitcad-ui
"$cli" run "$here/ui-scripts/where-used.json" --save "$work/where-used.mitcad" || exit 1
ui_start_display

# run_layout <layout>: the steps on a fresh copy of the design.
run_layout() {
  cp "$work/where-used.mitcad" "$work/where-used-$1.mitcad"
  ui_start_app --ui=qt --no-mcp "--chrome=$1" --open "$work/where-used-$1.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "where used driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Where used opened: width' "Where Used opened ($1)"
  ui_expect_log 'Where used gap: no use' "an unused parameter's empty result ($1)"
  ui_expect_log 'TestDriver: done' "the uses of width from Edit Parameters, a dimension and a field ($1)"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI Where Used of a parameter'
