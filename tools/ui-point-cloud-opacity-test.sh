#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/PointCloudView.cpp app/view/BlendInPlace.hpp
# check-all sources: tools/ui-scripts/point-cloud-opacity.mitcad-ui tools/ui-scripts/point-cloud-display.json tools/cli
# A see-through point cloud's opacity applied once, the same with four samples
# and with none (mitcad#7964): tools/ui-scripts/point-cloud-opacity.mitcad-ui
# on the design mitcad-cli makes of tools/ui-scripts/point-cloud-display.json.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-point-cloud-opacity-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
# The script changes the samples itself, in Preferences.
unset MITCAD_VIEWPORT_AA
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-point-cloud-opacity.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
file=$work/point-cloud-opacity.mitcad
"$cli" run "$here/ui-scripts/point-cloud-display.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the block and the scan"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/point-cloud-opacity.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$file"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "point cloud opacity driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the opacity is the same with four samples and with none'
ui_finish 'UI point cloud opacity'
