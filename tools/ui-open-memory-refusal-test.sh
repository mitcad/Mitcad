#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/WindowManager.cpp app/MainWindow.cpp app/files app/framework/OpenSteps.hpp
# check-all sources: app/framework/Application.cpp app/framework/TestDriverEnvironment.cpp
# check-all sources: core/ffi/src/command_memory.rs core/ffi-kernel/src/guard_reading.rs core/cpp/bridge/memory.cpp
# check-all sources: core/model-base/src/monitor/memory_guard.rs
# check-all sources: tools/ui-scripts/open-memory-refusal.mitcad-ui
# Open while the memory guard of model commands refuses every command it
# guards (mitcad#4335, MitCad Cloud report 1652: Open's shortcut ended
# MitCad when the system had no memory left), by the driver script
# tools/ui-scripts/open-memory-refusal.mitcad-ui: an untitled design with a
# change and two designs open in windows of their own, then File > Open...
# from the command and from its shortcut, Open in the current window, and
# an open of a design open already, each under a 1 MiB command limit (the
# driver's command-memory-limit). MitCad keeps running, says the refusal,
# makes no window more and keeps every design as it was; with the limit
# lifted the same design opens.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-open-memory-refusal-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-open-memory-refusal.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

cli() {
  "$CLI" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli $*"; }
}

echo "--- plate.mitcad, bracket.mitcad and gear.mitcad"
printf '%s\n' '[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],' \
  '  "length": 10, "width": 20, "height": 5, "operation": "new_body"}}]' > "$work/block.json"
cli run "$work/block.json" --save "$work/plate.mitcad"
cli run "$work/block.json" --save "$work/bracket.mitcad"
cli run "$work/block.json" --save "$work/gear.mitcad"
echo "ok   the designs are made"

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/open-memory-refusal.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"
echo "ok   Open under a refusing memory guard stopped with the refusal; the designs stayed"

ui_finish "UI Open under a refusing memory guard test"
