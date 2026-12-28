#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser app/MainWindow.cpp app/MainWindowNative.cpp app/files/MainWindowLinks.cpp
# check-all sources: app/platform/macos/NativeMacWindow.mm app/framework/TestDriver.cpp tools/cli
# Delete of a selection that belongs in part to linked designs (mitcad#7409,
# cloud report #2523) on macOS: the shared steps
# tools/ui-scripts/delete-linked-selection.mitcad-ui, as
# tools/ui-delete-linked-selection-test.sh runs them on Linux, in both Qt
# layouts, or in the native history.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 3 ] || [ "$#" -gt 4 ]; then
  echo 'usage: ui-macos-delete-linked-selection-test.sh <app> <cli> <output> [qt|native]' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
frontend=${4:-qt}
case "$frontend" in qt|native) ;; *) echo 'expected qt or native frontend' >&2; exit 2 ;; esac
UI_TIMEOUT=240
mkdir -p "$UI_OUT/files"
work=$(cd "$UI_OUT/files" && pwd)
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/linked-subassembly-edit-sub.json" --save "$work/sub.mitcad" || exit 1
"$cli" run "$here/ui-scripts/delete-linked-selection-common.json" --save "$work/common.mitcad" || exit 1
# Made in the folder of the two: the links are sub.mitcad and common.mitcad.
(cd "$work" && "$cli" run "$here/ui-scripts/delete-linked-selection-holder.json" --save "$work/holder.mitcad") || exit 1
script=$here/ui-scripts/delete-linked-selection.mitcad-ui
if [ "$frontend" = native ]; then
  script=$work/workflow.mitcad-ui
  # The native history's items by their ids; what it does not log (the
  # strip's places and selection) is left out with the Qt parts.
  sed -e '/^# QT_ONLY$/,/^# QT_ONLY_END$/d' \
      -e "/^wait-log '\^Timeline /d" \
      -e '/^window-resize /d' \
      -e "s/context-menu-logged '\^Timeline Holes at '/native-context-menu native.history.F6/" \
      -e "s/click-logged '\^Timeline Inner at '/native-select native.history.F2/" \
      -e "s/click-logged '\^Timeline Outline at '/native-select native.history.F5/" \
      -e "s/click-logged '\^Timeline Holes at '/native-select native.history.F6/" \
      -e "s/click-logged '\^Timeline First at '/native-select native.history.F7/" \
      -e "s/click-logged '\^Timeline Second at '/native-select native.history.F8/" \
      -e "s/click-logged '\^Timeline Profile at '/native-select native.history.F9/" \
      -e 's/^focus-widget modelView$/focus-main/' \
      -e 's/^focus-widget timelineStrip$/native-focus native.historyStrip/' \
    "$here/ui-scripts/delete-linked-selection.mitcad-ui" > "$script"
fi
run_layout() {
  local name=$1
  shift
  MITCAD_TEST_INPUT=$script \
    ui_run_app "delete-linked-selection-$name" --ui="$frontend" --no-recovery --no-mcp "$@" --open "$work/holder.mitcad"
  ui_expect_log '^TestDriver: done' "$name: what goes and what stays asked once, Cancel, one Undo, nothing deleted said"
  ui_expect_no_log 'TestDriver: FAIL' "$name: no failed deletion assertions"
}
if [ "$frontend" = native ]; then
  run_layout native
else
  run_layout floating --chrome=floating
  run_layout docked --chrome=docked
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: $frontend linked selection Delete"
