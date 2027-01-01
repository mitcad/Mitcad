#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/ShadingEffects.cpp app/view/BodyStencil.cpp app/view/PreferencesLightSources.cpp
# check-all sources: tools/ui-scripts/ground-shadows.mitcad-ui tools/ui-scripts/ground-shadows.json
# Ground shadows and Ambient occlusion of the shaded view (mitcad#8209, GitHub
# mitcad/Mitcad#2170): the input script
# tools/ui-scripts/ground-shadows.mitcad-ui on the block with a recessed
# corner that mitcad-cli makes (tools/ui-scripts/ground-shadows.json): each
# alone, both and neither, by the view's own pixels; Cancel, the saved settings
# and Restore Defaults; from below, moved and hidden.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-ground-shadows-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-ground-shadows.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/ground-shadows.mitcad-ui
"$cli" run "$here/ui-scripts/ground-shadows.json" --save "$work/block.mitcad" || exit 1
ui_start_display
# The pointer away from the view: no face under it highlighted.
xdotool mousemove 5000 5000

ui_start_app --ui=qt --no-mcp --open "$work/block.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the ground shadows driver timed out'; exit 1; }
wait "$UI_RUNNER" || { grep -n 'TestDriver' "$UI_LOG" | tail -20 >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Ground shadows and Ambient occlusion, alone, together and off'
ui_finish 'UI ground shadows'
