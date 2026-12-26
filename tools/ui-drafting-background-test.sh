#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/view/ViewController.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/drafting-background.mitcad-ui tools/ui-scripts/drafting-background.json
# The backgrounds of 2D drafting (mitcad#5227) through the real UI, the
# shared input script tools/ui-scripts/drafting-background.mitcad-ui (also
# run by tools/ui-windows-drafting-background-test.ps1 and
# tools/ui-macos-drafting-background-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-background.json: Drawing1 with a line in
# its model space), on the Light theme: the line in black on the theme's
# background; Model space background #202020 and Sheet paper #fff0c0
# chosen in Preferences › Display, the line's ink white along it and the
# chosen background beside it, the sheet's paper in its color; both back
# to their defaults, the line in black again; the Theme changed to Dark
# and back with the sheet shown, the area round its paper following
# (mitcad#6869).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-background-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-background.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-background.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-background.mitcad-ui
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
ui_start_display
# The Theme Light: a dark model space background chosen on a light theme.
mkdir -p "$UI_CONFIG/Mitcad"
printf '[appearance]\ntheme=light\n\n' > "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting background driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drafting background #202020 (chosen), ink #ffffff' 'the dark model space background drawn, the ink white'
ui_expect_log 'Drawing sheet backgrounds: paper #fff0c0' 'the paper in the chosen color'
ui_expect_log 'Preferences: drafting backgrounds model theme, paper white, workspace theme' 'the defaults again'
ui_expect_log 'Drawing sheet painted (theme): ' 'the sheet painted again when the theme changed'
ui_expect_log 'TestDriver: done' 'the drafting areas followed the backgrounds'
ui_finish 'UI drafting background'
