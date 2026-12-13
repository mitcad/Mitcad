#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/DocumentFrame.cpp app/DocumentFrame.hpp app/OpenDesignsPopup.cpp app/OpenDesignsPopup.hpp
# check-all sources: app/framework/DesignSwitch.cpp app/framework/DesignSwitch.hpp app/framework/TitleBar.cpp
# check-all sources: app/files/MainWindowDesignSwitch.cpp app/WindowManager.cpp app/framework/TestDriverDocuments.cpp
# check-all sources: tools/cli tools/ui-scripts/open-designs-list.mitcad-ui tools/ui-scripts/open-designs-list.json
# Every open design within reach (mitcad#4515, GitHub mitcad/Mitcad#1557)
# through the real UI, the reporter's case: 20 saved designs "Overflow test
# design D01" … "D20" opened in one window of 1280 x 800, Floating, whose
# tabs do not all fit; the open designs' ˅ after the tabs, its list, its
# search, Ctrl+Tab in recently used order with the list held and let go,
# canceled and wrapping, a quick release with the list held back, Next Tab
# and Previous Tab, and another window's design in the list
# (tools/ui-scripts/open-designs-list.mitcad-ui). The pictures
# (open-designs-overflow.png, open-designs-list.png, design-switch-list.png)
# are kept in the test's folder (MITCAD_UI_LOG_DIR when check-all gives
# one).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-open-designs-list-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-open-designs-list.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/open-designs-list.json" --save "$work/Overflow test design D01.mitcad" \
  > "$work/setup.log" 2>&1 || { cat "$work/setup.log" >&2; exit 1; }
for number in $(seq -w 2 20); do
  cp "$work/Overflow test design D01.mitcad" "$work/Overflow test design D$number.mitcad"
done
# Ctrl+Tab in recently used order (Preferences > General > Ctrl+Tab
# switches), as a new settings profile starts.
mkdir -p "$UI_CONFIG/Mitcad"
printf '[documents]\ndesignSwitchOrder=recent\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_STEP_MS=100
# The switch's list shows only after the key is held this long: the quick
# release (step 6) ends before it, the held switch (step 4) waits for it.
export MITCAD_TEST_DESIGN_SWITCH_LIST_MS=3000
export MITCAD_TEST_INPUT=$here/ui-scripts/open-designs-list.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --chrome=floating --open "$work/Overflow test design D01.mitcad"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the open designs list driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
grep -q '^TestDriver: FAIL' "$UI_LOG" && ui_fail 'a failed driver step'
ui_expect_log 'Ctrl+Tab switches: kept recent' 'Ctrl+Tab switches in recently used order'
ui_expect_log 'TestDriver: done' 'the open designs list, its search and the recently used switch'
pictures=${MITCAD_UI_LOG_DIR:-$root/build}
for picture in open-designs-overflow open-designs-list design-switch-list; do
  [ -s "$work/$picture.png" ] && cp "$work/$picture.png" "$pictures/$picture.png"
done
ui_finish 'UI open designs list and design switch'
