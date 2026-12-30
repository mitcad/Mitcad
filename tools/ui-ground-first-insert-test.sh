#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/files/MainWindowFiles.cpp app/webbrowser/MainWindowComponentWeb.cpp
# check-all sources: app/framework/MessageLog.cpp app/framework/MessageBand.cpp app/framework/TestDriver.cpp
# check-all sources: core/model-commands/src/document/first_ground.rs core/model/src/document/policy.rs
# check-all sources: core/model-api/src/components.rs tools/cli tools/ui-scripts/ground-first-insert.mitcad-ui
# check-all sources: tools/ui-scripts/linked-subassembly-row-holder.json tools/ui-scripts/hidden-parent-insert-part.json
# check-all sources: tools/ui-scripts/isolated-insert-part.json
# The message of an inserted first component grounded as the base
# (mitcad#6175, mitcad#5831) through the real UI, the input script
# tools/ui-scripts/ground-first-insert.mitcad-ui: shown once for the first
# insert and for a download placed with Move/Copy, listed in View > Message
# History, and not shown for a canceled insert, a second one or a Ground by
# hand. In the Floating layout (the message band) with the preference
# Ground first component off, as it is by default, and in this test's twin in
# the Docked one (the status line) with it on; what is grounded and said is
# the same.
#
# Runs headless on Xvfb (see ui-test-lib.sh); Qt's own file dialogs
# (--no-native-dialogs), so that the paths can be typed.
# Usage: tools/ui-ground-first-insert-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-ground-first-insert.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# fixture NAME SCRIPT [mitcad-cli arguments]: a file of the test.
fixture() {
  local name=$1 script=$2
  shift 2
  "$cli" run "$script" "$@" > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; echo "FAIL: mitcad-cli: $name"; exit 1; }
}
fixture "the first design to insert" "$here/ui-scripts/hidden-parent-insert-part.json" --save "$work/plate.mitcad"
fixture "the second design to insert" "$here/ui-scripts/hidden-parent-insert-part.json" --save "$work/pin.mitcad"
fixture "the design" "$here/ui-scripts/linked-subassembly-row-holder.json" --save "$work/holder.mitcad"
sed "s|@STEP@|$work/PB300_mount.step|" "$here/ui-scripts/isolated-insert-part.json" > "$work/part.json"
fixture "the download" "$work/part.json"
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_WEB_FILE=$work/PB300_mount.step
export MITCAD_WEB_DOWNLOADS_DIR=$work/downloads
ui_start_display

# insert NAME WIDGET PROPERTY VALUE [app arguments]: the script's steps in
# one layout, where WIDGET's PROPERTY is VALUE while the message shows.
insert() {
  local name=$1 widget=$2 property=$3 value=$4 said
  shift 4
  echo "=== The first inserted component grounded, $name"
  sed -e "s|@PLATE@|$work/plate.mitcad|" -e "s|@PIN@|$work/pin.mitcad|" -e "s|@WIDGET@|$widget|" \
    -e "s|@PROPERTY@|$property|" -e "s|@VALUE@|$value|" \
    "$here/ui-scripts/ground-first-insert.mitcad-ui" > "$work/$name.mitcad-ui"
  export MITCAD_TEST_INPUT=$work/$name.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs "$@" --open "$work/holder.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the first insert driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Grounded as the base: plate:1' "$name: the first insert grounded"
  ui_expect_log 'Grounded as the base: PB300_mount:1' "$name: the download grounded once placed"
  ui_expect_log 'TestDriver: done' "$name: every step ran"
  # Once for each: the insert, the download placed and the one canceled in
  # Move/Copy.
  said=$(grep -c 'Message log entry [0-9]*: info .* is grounded as the base[.]' "$UI_LOG")
  [ "$said" = 3 ] || ui_fail "$name: the message was logged $said times, not 3"
  echo "ok   $name: the message once for each"
}

message='plate:1 is grounded as the base. To free it, choose Unground in the Browser.'
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  insert "Floating" messageBand state full --chrome=floating
fi
mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[documents]\ngroundFirstComponent=true\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
if ui_layout_part docked; then
  insert "Docked" statusLabel text "$message" --chrome=docked
  ui_expect_log 'PB300_mount is the first occurrence; grounded by the preference' "Docked: the preference is on"
fi
ui_finish 'UI the first inserted component grounded, said once'
