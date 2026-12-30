#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/ViewSnapshot.cpp app/view/QuickSnapshot.cpp app/framework/NumberedFileName.cpp
# check-all sources: tools/ui-scripts/quick-snapshot.mitcad-ui tools/ui-scripts/render-batch.json
# View › Quick Snapshot (mitcad#5432, GitHub mitcad/Mitcad#1728) through
# the real UI, in the Floating layout, on the design of
# tools/ui-scripts/render-batch.json saved as render-batch.mitcad:
# Ctrl+Alt+E in the Solid tab, in the Render workspace (the rendered view)
# and in the Make workspace writes render-batch_001.png, _002 and _003 into
# the design's folder without a dialog, each at the view's own size
# (checked here from the log); with Preferences › General › Quick Snapshot
# format changed to JPEG, the next one is render-batch_001.jpg.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-quick-snapshot-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-quick-snapshot.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_RENDER_SAMPLES=16
mkdir -p "$UI_CONFIG/Mitcad"
# PNG first (the default); the script changes it to JPEG at its end.
printf '[render]\ndevice=cpu\n\n[view]\nquick_snapshot_format=png\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display
export MITCAD_TEST_WORK=$work/design
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/render-batch.json" --save "$MITCAD_TEST_WORK/render-batch.mitcad" ||
  { ui_fail "mitcad-cli"; exit 1; }

export MITCAD_TEST_INPUT=$here/ui-scripts/quick-snapshot.mitcad-ui
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$MITCAD_TEST_WORK/render-batch.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "quick snapshot driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "Quick Snapshot"
# Each picture at the view's own size: its pixels, the view's size times
# the device pixel ratio.
wrong=$(sed -nE 's/^.*Quick snapshot saved .*: ([0-9]+) x ([0-9]+), the view of ([0-9]+) x ([0-9]+) at ([0-9.]+),.*$/\1 \2 \3 \4 \5/p' "$UI_LOG" |
  awk '{ w = int($3 * $5 + 0.5); h = int($4 * $5 + 0.5); if ($1 != w || $2 != h) print $1 "x" $2 " for " w "x" h }')
[ -z "$wrong" ] || ui_fail "a quick snapshot not at the view's size: $wrong"
echo "ok   the quick snapshots at the view's size"

for number in 001 002 003; do
  [ -s "$MITCAD_TEST_WORK/render-batch_$number.png" ] || ui_fail "no render-batch_$number.png"
done
echo "ok   render-batch_001.png to _003.png in the design's folder"

[ -s "$MITCAD_TEST_WORK/render-batch_001.jpg" ] || ui_fail "no render-batch_001.jpg"
[ -e "$MITCAD_TEST_WORK/render-batch_004.png" ] && ui_fail "a PNG written with the JPEG format chosen"
echo "ok   render-batch_001.jpg with the JPEG format"
ui_finish 'UI Quick Snapshot'
