#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/TurntableAnimation.cpp app/view/TurntableDialog.cpp app/view/TurntableExport.cpp app/view/TurntablePreviewView.cpp
# check-all sources: app/MainWindowTurntable.cpp app/MainWindowExplode.cpp app/view/Snapshot.cpp app/render/ShownScene.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/turntable-animation.mitcad-ui tools/ui-scripts/turntable-animation.json
# Export Turntable of an exploded view and a motion study (mitcad#3840,
# GitHub mitcad/Mitcad#1265) through the real UI: the input script
# tools/ui-scripts/turntable-animation.mitcad-ui on the assembly that
# mitcad-cli makes (tools/ui-scripts/turntable-animation.json): a 3-step
# exploded view in 24 frames from assembled to exploded and a motion study
# in 21 frames, steps 0 to 20, both in the view's style as PNG frames;
# after each the design is as it was. The rendered frames, the framing and
# the videos are the business of app.unit's turntable_animation and of
# tools/ui-turntable-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-turntable-animation-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-turntable-animation.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/turntable-animation.mitcad-ui
design=$work/turntable-animation.mitcad
"$cli" run "$here/ui-scripts/turntable-animation.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'turntable animation driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Turntable frame 12 of 24: explode Explode1 at 1.43 s' 'the exploded view under way in its middle frame'
ui_expect_log 'explode-frames: 24 frames, 320 x 240' 'the exploded view: 24 frames'
ui_expect_log 'study-frames: 21 frames, 320 x 240' 'the motion study: 21 frames'
ui_expect_log 'TestDriver: done' 'Export Turntable of an exploded view and a motion study (mitcad#3840): every step of the script'
ui_finish 'UI turntable animation'
