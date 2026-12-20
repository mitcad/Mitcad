#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/PopupInputFocus.cpp app/framework/PopupInputFocus.hpp
# check-all sources: app/framework/CommandSearch.cpp app/framework/CommandSearch.hpp
# check-all sources: app/framework/TestDriverWidgets.cpp app/framework/TestDriverAssistant.cpp
# check-all sources: tools/ui-scripts/popup-input-method.mitcad-ui tools/ui-scripts/popup-input-method.json
# check-all sources: tools/cli app/build/BuildLists.cpp app/build/BuildLists.hpp
# The system's input method in Command Search's and Recent Commands' field
# (mitcad#5556, GitHub mitcad/Mitcad#1763) and in the Bill of Materials'
# column filter (mitcad#5646) through the real UI in Japanese
# (--language ja), the steps of tools/ui-scripts/popup-input-method.mitcad-ui
# on a design that mitcad-cli makes (tools/ui-scripts/popup-input-method.json:
# Base, and Rail placed twice): while either popup is open, the object the
# input method talks to (QGuiApplication::focusObject()) is its field,
# Recent Commands' with Keep visible off, on and off again too; Japanese
# composed and committed in Command Search's field lists the matching
# commands; closed, the 3D view has it again. The column filter's field has
# it over the modal Bill of Materials window, a composition does not
# filter, the committed text does; Esc closes the field, the window stays.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-popup-input-method-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-popup-input-method.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/popup-input-method.mitcad-ui
"$cli" run "$here/ui-scripts/popup-input-method.json" --save "$work/popup-input-method.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --language ja --open "$work/popup-input-method.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the popup input method driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the popup input method driver failed'; exit 1; }
UI_RUNNER=""
ui_expect_log 'Command search: activated for the input method' 'Command Search activated for the input method'
ui_expect_log 'Recent commands: activated for the input method' 'Recent Commands activated for the input method'
ui_expect_log "TestDriver: input method committed 'Rail', composing '' in buildPartsFilter" \
  'the Bill of Materials'"'"' column filter has the input method'
ui_expect_log 'TestDriver: done' 'the input method follows the popups'"'"' fields'
ui_finish 'UI popup input method'
