#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/render app/view/ViewController.cpp app/framework/TestDriverCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/render-style-exit.mitcad-ui tools/ui-scripts/render-style-exit.json
# An ordinary visual style chosen while the rendered view shows
# (mitcad#3777), through the real UI in the Floating layout: the shared
# input script tools/ui-scripts/render-style-exit.mitcad-ui on a box that
# mitcad-cli makes (tools/ui-scripts/render-style-exit.json). Shaded (the
# style under the rendered view) and Shaded with Visible Edges Only each
# end the rendered view with one choice, with a frame on screen and while
# the first frame is on its way: the worker ends, the view shows the
# style's picture, no later frame covers it, and the style is checked with
# Rendered off. Rendered's own toggle, entered and left twice, still
# returns to the style under it. Cycles renders on the CPU with more
# samples than the test waits for, so frames keep coming until the end.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-render-style-exit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-render-style-exit.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/render-style-exit.mitcad-ui
export MITCAD_RENDER_SAMPLES=100000
mkdir -p "$UI_CONFIG/Mitcad"
printf '[render]\ndevice=cpu\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
"$cli" run "$here/ui-scripts/render-style-exit.json" --save "$work/render-style-exit.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/render-style-exit.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'render style exit driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Shaded and Shaded with Visible Edges Only left the rendered view with one choice each'
ui_expect_log 'Rendered view left for visual style Shaded' 'the style under the rendered view ended it'
ui_expect_log 'Rendered view left for visual style Shaded with Visible Edges Only' 'another style ended it'
grep -q '^Render worker stopped' "$UI_LOG" && ui_fail 'the render worker stopped'
ui_finish 'UI render style exit'
