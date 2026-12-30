#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/DocumentSession.cpp app/framework/ModelWorker.hpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp app/commands/ExtrudeCommands.cpp
# check-all sources: app/MainWindow.cpp app/report/ReportCenter.cpp app/files/Autosave.cpp
# check-all sources: core/ffi-kernel/src/kernel/abandon.rs core/ffi-kernel/src/kernel/mod.rs core/ffi-kernel/src/kernel/profile_feature.rs
# check-all sources: tools/ui-scripts/extrude-cut-taper-hang.mitcad-ui tools/ui-scripts/extrude-cut-taper-hang.json
# check-all sources: tools/cli
# A tapered Extrude Cut whose preview does not end (mitcad#4673, GitHub
# mitcad/Mitcad#1625) through the real UI, the input script
# tools/ui-scripts/extrude-cut-taper-hang.mitcad-ui on a plate with a ring
# sketched on its top that mitcad-cli makes
# (tools/ui-scripts/extrude-cut-taper-hang.json), opened with a change
# (spare = 2 mm) and Autosave every 2 s into the work folder. Once the ring
# previews as a tapered Cut, the script makes the kernel's calls that may
# not return first wait a minute deaf to any cancel (its kernel-hang step,
# as MITCAD_TEST_KERNEL_HANG): the next preview's tapered tool hangs.
# Meanwhile Autosave skips and keeps its last files, Send Feedback opens at
# once and says the design is still computing; Esc stops the preview
# within seconds and ends the command, the design as it was. Then the cut
# previews and OK makes it, Autosave writes it and Send Feedback takes the
# design.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extrude-cut-taper-hang-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-extrude-cut-taper-hang.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/extrude-cut-taper-hang.json" --save "$work/extrude-cut-taper-hang.mitcad" || exit 1
mkdir -p "$work/autosave"
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_AUTOSAVE_SECONDS=2 MITCAD_AUTOSAVE_DIR=$work/autosave
export MITCAD_TEST_INPUT=$here/ui-scripts/extrude-cut-taper-hang.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/extrude-cut-taper-hang.mitcad" --set spare=2
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'extrude cut taper hang driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Autosave skipped: busy' 'Autosave waits while the preview hangs'
ui_expect_log 'Command help.send_feedback runs while the model computes' 'Send Feedback opens during the preview'
ui_expect_log 'Report design zip not made: the model computes' 'the design waits for the computation'
ui_expect_log 'Computing preview cancelled after ' 'Esc stops the tapered preview inside the kernel call'
ui_expect_log 'Command Extrude cancelled' 'Esc ends the Extrude command'
ui_expect_log 'Added extrude' 'the next tapered Cut previews and OK makes it'
ui_expect_log 'TestDriver: done' 'a tapered Extrude Cut whose preview does not end'
ui_finish 'UI tapered Extrude Cut whose preview does not end'
