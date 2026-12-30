#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser app/MainWindow.cpp app/framework/TestDriver.cpp core/model-api tools/cli
# A pick in the view marks, in the timeline, the features that insert, move
# or join the picked occurrence (mitcad#3536): one of two occurrences of a
# component marks its own Paste (mitcad#6671), Move/Copy and joint and not
# the sibling's, several
# picks mark the union, a folded group and the filter keep their state, in
# the strip and the History list: the shared script
# tools/ui-scripts/placement-marks.mitcad-ui in the Docked layout, then in
# the Floating one.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-placement-marks.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/placement-marks.mitcad-ui
"$cli" run "$here/ui-scripts/placement-marks.json" --save "$work/placement-marks.mitcad" || exit 1
ui_start_display
for chrome in docked floating; do
  ui_layout_pass "$chrome" || continue
  echo "--- $chrome"
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/placement-marks.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "placement marks driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'TestDriver: done' "an occurrence's insertion, Move/Copy and joints marked, not its sibling's ($chrome)"
done
ui_finish 'UI timeline marks of picked occurrences'
