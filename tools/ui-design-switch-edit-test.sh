#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/DocumentFrame.cpp app/DocumentFrame.hpp app/OpenDesignsPopup.cpp app/OpenDesignsPopup.hpp
# check-all sources: app/framework/DesignSwitch.cpp app/framework/DesignSwitch.hpp app/files/MainWindowDesignSwitch.cpp
# check-all sources: app/files/MainWindowEditInPlace.cpp app/ViewerVisibility.cpp app/WindowManager.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/ParameterField.cpp app/framework/MessageBand.cpp
# check-all sources: app/framework/TestDriverWidgets.cpp app/framework/TestDriverDocumentWindows.cpp tools/cli
# check-all sources: tools/ui-scripts/design-switch-edit.mitcad-ui
# check-all sources: tools/ui-scripts/edit-in-place-part.json tools/ui-scripts/edit-in-place-holder.json
# The design switch by its keys against a click on the destination tab
# (mitcad#4641, the Done-when of mitcad#4515), on the fixtures of
# tools/ui-edit-in-place-tabs-test.sh (holder.mitcad holding a plate of its
# own and linking part.mitcad, the part open in a tab of its own), Floating,
# 1280 x 800 (tools/ui-scripts/design-switch-edit.mitcad-ui):
#   1. An unfinished command (Box, its Length typed and partly selected) in
#      the holder: Ctrl held, Ctrl+Tab, Ctrl let go shows the part as a
#      click on its tab does, and the other way round; back in the holder,
#      the command, its typed text and selection are as they were, also
#      after one quick Ctrl+Tab out of the field and one back. A held switch
#      canceled with Esc changes nothing and gives the keyboard back to the
#      field; the command is not canceled.
#   2. The part lent to Edit in Place in the holder (a box added, not
#      finished): the keys and the tabs give the same design, the lent
#      part's disabled commands and its notice, and the holder's pending
#      edit; a held switch canceled in either changes nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-design-switch-edit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-design-switch-edit.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/edit-in-place-part.json" --save "$work/part.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log" >&2; exit 1; }
# The holder made in the part's folder: the link is part.mitcad.
(cd "$work" && "$cli" run "$here/ui-scripts/edit-in-place-holder.json" --save "$work/holder.mitcad") \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log" >&2; exit 1; }
# Ctrl+Tab in recently used order, as a new settings profile starts.
mkdir -p "$UI_CONFIG/Mitcad"
printf '[documents]\ndesignSwitchOrder=recent\n' > "$UI_CONFIG/Mitcad/Mitcad.conf"
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/design-switch-edit.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --chrome=floating --open "$work/holder.mitcad"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the driver timed out'
wait "$UI_RUNNER" || ui_fail 'MitCad failed'
UI_RUNNER=""
grep -q '^TestDriver: FAIL' "$UI_LOG" && ui_fail 'a failed driver step'
ui_expect_log 'Ctrl+Tab switches: kept recent' 'Ctrl+Tab switches in recently used order'
ui_expect_log 'TestDriver: quit' 'the keys and the tabs give the same design, command and Edit in Place'
grep -q '^Finish Edit in Place C[0-9]*: ' "$UI_LOG" || ui_fail 'Finish did not end the mode'
ui_finish 'UI design switch: an unfinished command and Edit in Place, by the keys and by the tabs'
