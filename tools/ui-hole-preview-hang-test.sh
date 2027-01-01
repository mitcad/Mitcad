#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/DocumentSession.cpp app/framework/ModelWorker.hpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/commands/HoleCommands.cpp
# check-all sources: app/files/Autosave.cpp core/model/src/document/removed_material.rs
# check-all sources: core/ffi-kernel/src/kernel/abandon.rs core/ffi-kernel/src/kernel/mod.rs
# check-all sources: tools/ui-scripts/hole-preview-hang.mitcad-ui tools/ui-scripts/hole-preview-hang.json
# check-all sources: tools/cli
# A Hole on the Z axis whose preview does not end (mitcad#8156, cloud report
# #2820) through the real UI, the input script
# tools/ui-scripts/hole-preview-hang.mitcad-ui on a cylinder that mitcad-cli
# makes (tools/ui-scripts/hole-preview-hang.json), opened with a change
# (spare = 2 mm) and Autosave every 2 s into the work folder. The kernel's
# calls that may not return first wait a minute deaf to any cancel (the
# kernel-hang step): a Diameter typed drops the held preview and is previewed
# in its place, Esc stops that one and ends the command within seconds, the
# design as it was. Then the hole previews, OK makes it and Autosave writes it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hole-preview-hang-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-hole-preview-hang.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/hole-preview-hang.json" --save "$work/hole-preview-hang.mitcad" || exit 1
mkdir -p "$work/autosave"
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_AUTOSAVE_SECONDS=2 MITCAD_AUTOSAVE_DIR=$work/autosave
export MITCAD_TEST_INPUT=$here/ui-scripts/hole-preview-hang.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/hole-preview-hang.mitcad" --set spare=2
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'hole preview hang driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'a Hole whose preview does not end is superseded and cancelled'
ui_finish 'UI Hole whose preview does not end'
