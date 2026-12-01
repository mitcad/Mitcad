#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildCommands.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: app/build app/library core/model-build core/model-api/src tools/cli
# check-all sources: tools/ui-timber-lib.sh tools/ui-scripts/build-waits.mitcad-ui
# The Build tab's placements wait for their next click as guidance, not as
# a failure (mitcad#2854, after mitcad#2819: Profile's), through the real
# UI in the Floating and the Docked layout: the shared input script
# tools/ui-scripts/build-waits.mitcad-ui in a new design with the timber
# library of tools/ui-timber-lib.sh. Wall's wait for the next wall's start
# after Place, Timber's for the start of a member by two points and for the
# edge or face of one along an edge: each a hint (`Inspect <command>: asks:
# ...`), Place off (`OK off while it asks`), never `failed:`; Enter places
# no second wall.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-waits-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
source "$here/ui-test-lib.sh"
source "$here/ui-timber-lib.sh"

timber_library ui-build-waits
export MITCAD_TEST_WORK=$WORK MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/build-waits.mitcad-ui
ui_start_display

# waits NAME [app arguments]: the script's steps in one layout, in a new
# design.
waits() {
  local name=$1
  shift
  echo "=== Build waits, $name"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Build waits driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Inspect Wall: asks: Click where the next wall starts.' "$name: Wall asks where the next wall starts"
  ui_expect_log 'Inspect Timber: asks: Click where the member starts' "$name: Timber asks where the member starts"
  ui_expect_log 'Inspect Timber: asks: Click the straight edge the member runs along' \
    "$name: Timber asks for the edge or the face"
  ui_expect_log 'TestDriver: done' "$name: the waits are hints with Place off, never failures"
  if grep -E '^Inspect (Wall|Timber): failed: ' "$UI_LOG" | sed 's/^/     /' | grep .; then
    ui_fail "$name: a wait shown as a failure"
  else
    echo "ok   $name: no wait shown as a failure"
  fi
}

waits "Floating" --chrome=floating
waits "Docked" --chrome=docked
ui_finish 'UI Build waits'
