#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser app/framework/FormulaEditor.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document/bindings.rs core/model-api/src/formula_help.rs tools/cli
# check-all sources: tools/ui-scripts/suppress-when.mitcad-ui tools/ui-scripts/suppress-when-reopened.mitcad-ui
# check-all sources: tools/ui-scripts/suppress-when.json tools/ui-scripts/suppress-when-part.json
# Suppress When on a linked design's feature (mitcad#7370, GitHub
# mitcad/Mitcad#2038) through the real UI, the shared input scripts
# tools/ui-scripts/suppress-when.mitcad-ui (an option, Cancel, a refused
# text, the Formula Editor, the condition kept at 0, the option switched, a
# plain 1 from the Bindings tab, Undo and Redo, saved) and
# suppress-when-reopened.mitcad-ui (opened again, Remove Condition), also run
# by tools/ui-windows-suppress-when-test.ps1 and
# tools/ui-macos-suppress-when-test.sh, on two designs that mitcad-cli makes;
# in the Floating layout, and in the Docked one as ui-suppress-when-docked.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-suppress-when-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-suppress-when.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/suppress-when-part.json" --save "$work/armour.mitcad" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli: the linked design'
}
# Made in the linked design's folder: the link is armour.mitcad.
(cd "$work" && "$cli" run "$here/ui-scripts/suppress-when.json" --save "$work/made.mitcad") \
  > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli: the design'
}
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  cp "$work/made.mitcad" "$work/robot.mitcad"
  for part in suppress-when suppress-when-reopened; do
    export MITCAD_TEST_INPUT=$here/ui-scripts/$part.mitcad-ui
    ui_start_app --ui=qt --no-mcp --no-recovery "--chrome=$layout" --open "$work/robot.mitcad"
    for _ in $(seq 1 450); do
      kill -0 "$UI_RUNNER" 2> /dev/null || break
      sleep 0.2
    done
    kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$part, $layout: driver timed out"; exit 1; }
    wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
    UI_RUNNER=""
    ui_expect_log 'TestDriver: done' "$part, $layout: the shared steps"
  done
done
ui_finish "UI Suppress When on a linked design's feature"
