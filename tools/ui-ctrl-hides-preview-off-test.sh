#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/PreviewHold.cpp app/framework/PreviewHold.hpp app/framework/CommandSessionHold.cpp
# check-all sources: app/view/ViewController.cpp app/view/PreferencesRestore.cpp app/framework/SettingsTransfer.cpp
# check-all sources: app/framework/CommandSession.cpp app/commands/ExtrudeCommands.cpp app/commands/PatternCommands.cpp
# check-all sources: tools/ui-scripts/ctrl-hides-preview-off.mitcad-ui tools/ui-scripts/ctrl-hides-preview.json tools/cli
# Hold Ctrl to hide the preview turned off (mitcad#4357, GitHub
# mitcad/Mitcad#1447), Preferences › General, through the real UI, the
# input script tools/ui-scripts/ctrl-hides-preview-off.mitcad-ui on the
# design of the Ctrl hold's own test (tools/ui-scripts/ctrl-hides-preview.json):
# turned off and kept in the settings; in a new Extrude and in a Mirror,
# Ctrl held alone is refused and hides nothing, a Ctrl+click still joins
# the input as a plain click, and a Ctrl + middle button drag keeps the
# preview drawn; turned on again. The on state is
# tools/ui-ctrl-hides-preview-test.sh's.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-ctrl-hides-preview-off-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-ctrl-hides-preview-off.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/ctrl-hides-preview-off.mitcad-ui
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
"$cli" run "$here/ui-scripts/ctrl-hides-preview.json" --save "$work/ctrl-hides-preview-off.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/ctrl-hides-preview-off.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Ctrl hides preview off driver timed out'; exit 1; }
# On a failure the log's end, so that what a step saw instead shows.
wait "$UI_RUNNER" || { tail -n 120 "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Preferences: hold Ctrl to hide the preview off' 'the preference saved off'
ui_expect_log 'Preview hold refused: turned off in Preferences' 'Ctrl held alone is refused and says why'
ui_expect_log 'Extrude Profiles: 4 profiles' 'a circle Ctrl+clicked joins Profiles as a plain click'
ui_expect_log 'Added extrude (New Body)' 'OK adds the extrude of four circles'
ui_expect_log 'Added mirror of 1 bodies' 'OK adds the mirror whose preview stayed drawn'
ui_expect_log 'Preferences: hold Ctrl to hide the preview on' 'the preference saved on again'
ui_expect_log 'TestDriver: done' 'Ctrl hides no preview while the preference is off'
if grep -q 'Preview hidden (Ctrl held)' "$UI_LOG"; then
  ui_fail 'a preview was hidden while Hold Ctrl to hide the preview was off'
  exit 1
fi
ui_finish 'UI Ctrl hides no preview while turned off in Preferences'
