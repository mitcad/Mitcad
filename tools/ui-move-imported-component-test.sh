#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MoveCommands.cpp app/commands/MoveTarget.cpp app/commands/MoveTarget.hpp
# check-all sources: app/files/MainWindowFiles.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: core/ffi/src/kernel/exchange.rs core/model/src/document/components.rs core/tests/test_exchange.cpp tools/cli
# check-all sources: tools/ui-scripts/move-imported-component.mitcad-ui tools/ui-scripts/move-imported-component.json
# Move/Copy of an .f3d imported into an open design (mitcad#2724).
# The same driver script runs on Linux, Windows and macOS.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
build=$(cd "$(dirname "$UI_APP")/.." && pwd)
cli=${UI_CLI:-$build/tools/cli/mitcad-cli}
test_exchange=${UI_TEST_EXCHANGE:-$build/core/test_exchange}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-move-imported-component.XXXXXX") || exit 1
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/move-imported-component.json" --save "$work/host.mitcad" > "$work/setup.log" 2>&1 &&
  "$test_exchange" --write-f3d "$work/imported.f3d" >> "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/move-imported-component.mitcad-ui
export MITCAD_TEST_STEP_MS=100
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/host.mitcad"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && ui_fail 'Move/Copy import driver timed out'
wait "$UI_RUNNER" || ui_fail 'Move/Copy import driver failed'
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the imported component moved from both picks with either component active'
ui_finish 'UI Move/Copy of an imported component'
