#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model-api/src/drawing_flat.rs core/model/src/drawing/def.rs
# check-all sources: tools/ui-scripts/drawing-flat-pattern-component.mitcad-ui
# check-all sources: tools/ui-scripts/drawing-flat-pattern-component.json
# check-all sources: tools/ui-scripts/drawing-flat-pattern-component-check.json
# The Flat Pattern of a component's sheet-metal body on a second sheet of a
# drawing of the whole design (mitcad#7661, GitHub mitcad/Mitcad#2060) through
# the real UI, the input script
# tools/ui-scripts/drawing-flat-pattern-component.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/drawing-flat-pattern-component.json: the
# design has no sheet-metal body of its own, only Bracket:1's): Flat Pattern
# View and Base View's Shows offer it as Bracket:1/Plate Flat Pattern and
# place it, its bend line is dimensioned, both views follow a longer flange,
# and the saved design opened again (mitcad-cli) has them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-flat-pattern-component-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-flat-pattern-component.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-flat-pattern-component.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-flat-pattern-component.json" --save "$work/assembly.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/assembly.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'flat pattern component driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'placed on the second sheet, dimensioned, following the body, saved'
"$cli" run "$here/ui-scripts/drawing-flat-pattern-component-check.json" --open "$work/assembly.mitcad" \
  > "$work/check.log" 2>&1 || {
  cat "$work/check.log"
  ui_fail 'the saved design does not keep the Flat Pattern views of the component'
}
echo "ok   opened again with both views and the dimension"
ui_finish 'UI drawing Flat Pattern of a component'
