#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp core/model/src/features/thread.rs
# check-all sources: core/model-leaves/src/features/thread_table.rs core/model-api/src/threads.rs
# check-all sources: geometry/src/thread.cpp tools/cli
# check-all sources: tools/ui-scripts/thread-profile.mitcad-ui tools/ui-scripts/thread-profile.json
# Threads with diameters of their own in the Thread panel (mitcad#7288,
# GitHub mitcad/Mitcad#2012) in the Floating and the Docked layout: the
# shared steps tools/ui-scripts/thread-profile.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/thread-profile.json). A custom thread's
# profile is shown apart from its Major Diameter, saved unchanged and
# edited; an imported thread's diameters, rotation, whole faces and flat
# ends and a taper pipe thread's start diameters stay through other edits;
# all of it is there when the design is opened again. The Windows twin is
# tools/ui-windows-thread-profile-test.ps1, the macOS one
# tools/ui-macos-thread-profile-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-thread-profile-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-thread-profile.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50 MITCAD_TEST_INPUT=$here/ui-scripts/thread-profile.mitcad-ui
ui_start_display

# profiles NAME CHROME: the script's steps in one layout, on a design of its
# own.
profiles() {
  local name=$1 chrome=$2
  echo "=== Thread profile diameters, $name"
  export MITCAD_TEST_WORK=$work/$chrome
  mkdir -p "$MITCAD_TEST_WORK"
  "$cli" run "$here/ui-scripts/thread-profile.json" --save "$MITCAD_TEST_WORK/thread-profile.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs --chrome="$chrome" \
    --open "$MITCAD_TEST_WORK/thread-profile.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the thread profile driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { grep -E 'TestDriver|Thread' "$UI_LOG" | tail -40 >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$name: a thread's own diameters shown, kept, edited and opened again"
}

profiles "Floating" floating
if ui_layout_part docked; then
  profiles "Docked" docked
fi
ui_finish 'UI thread profile diameters'
