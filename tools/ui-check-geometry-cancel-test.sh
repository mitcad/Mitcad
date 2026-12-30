#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: core/model-api/src/check_geometry.rs core/ffi-kernel/src/kernel/abandon.rs core/ffi-kernel/src/kernel/mod.rs
# check-all sources: geometry/src/geometry_check.cpp app/commands/InspectCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/DocumentSession.cpp app/MainWindowJobs.cpp app/MainWindowPrintAnalysis.cpp
# check-all sources: tools/ui-scripts/check-geometry-cancel.mitcad-ui tools/ui-scripts/check-geometry.json tools/cli
# Check Geometry stopped by the progress dialog's Cancel (mitcad#7139,
# GitHub mitcad/Mitcad#2008) through the real UI, the input script
# tools/ui-scripts/check-geometry-cancel.mitcad-ui on the open box
# mitcad-cli makes of tools/ui-scripts/check-geometry.json: the check's
# kernel call waits half a minute deaf to every cancel, as a long pass of the
# kernel; the dialog's Cancel button ends the job long before that, the panel
# shows a canceled inspection without findings, and with Gap Search changed
# a fresh check finds the opening. Prints the time from the click to the
# job's end.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-check-geometry-cancel-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-check-geometry-cancel.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/check-geometry.json" --save "$work/open-box.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the open box"; exit 1; }
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/check-geometry-cancel.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/open-box.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'check geometry cancel driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Qt test: clicked progress Cancel during check_geometry' "the progress dialog's own Cancel button clicked"
ui_expect_log 'Inspect Check Geometry: cancelled' 'the panel shows a canceled inspection'
ui_expect_log 'Inspect Check Geometry: invalid 0, opening 1, warning 0; Body1 surface: opening 1' 'the next check runs to its end'
ui_expect_log 'TestDriver: done' 'Check Geometry canceled through the UI'
# From the click to the job's end, on the job's own clock: a third of the
# kernel call's half minute at most, so the call was not waited for.
requested=$(sed -n 's/^Computing check_geometry: cancel requested after \([0-9]*\) ms$/\1/p' "$UI_LOG" | tail -1)
ended=$(sed -n 's/^Computing check_geometry cancelled after \([0-9]*\) ms$/\1/p' "$UI_LOG" | tail -1)
[ -n "$requested" ] && [ -n "$ended" ] || ui_fail "the cancel and the job's end are not both logged"
[ $((ended - requested)) -lt 10000 ] || ui_fail "the check ended $((ended - requested)) ms after the cancel"
echo "ok   the check ended $((ended - requested)) ms after the cancel, its kernel call 30000 ms long"
ui_finish 'UI check geometry cancel test'
