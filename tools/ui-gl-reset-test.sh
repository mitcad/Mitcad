#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverEnvironment.cpp tools/cli
# check-all sources: tools/ui-scripts/gl-failure.json tools/ui-scripts/gl-reset.mitcad-ui
# A graphics driver reset while a design is open (mitcad#3319):
# MITCAD_TEST_GL_RESET, set by the shared input script
# (tools/ui-scripts/gl-reset.mitcad-ui, also run by
# tools/ui-windows-gl-reset-test.ps1) with the test driver's set-env, makes
# the 3D view find its context reset before a frame. The view lets go of
# OCCT's resources, attaches again and draws the same picture, twice; the
# selection and the undo history stay, the status line says it in words,
# the design saves, the app quits with status 0 and writes no crash report.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-gl-reset-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
build=$(cd "$(dirname "$UI_APP")/.." && pwd)
cli=${UI_CLI:-$build/tools/cli/mitcad-cli}
# The design, the picture and the crash folder in the test's own temporary
# folder, on the node that runs it (tools/testrun/README.md "Temporary
# folders"), not in the build folder, which a node reaches over the network:
# MitCad flushes each file it writes, and in the file server's pauses a test
# of 8 s waited 14 to 43 s more with no more CPU time and no slow step of the
# driver's (mitcad#7476). Without a TMPDIR (a run by hand) the build folder.
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-gl-reset.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

"$cli" run "$here/ui-scripts/gl-failure.json" --save "$work/design.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli could not make the design'; exit 1; }

export MITCAD_TEST_WORK=$work/run
mkdir -p "$MITCAD_TEST_WORK/crashes"
cp "$work/design.mitcad" "$MITCAD_TEST_WORK/first.mitcad"
export MITCAD_CRASH_DIR=$MITCAD_TEST_WORK/crashes
export MITCAD_TEST_INPUT=$here/ui-scripts/gl-reset.mitcad-ui
unset MITCAD_TEST_GL_RESET MITCAD_TEST_GL_FAILURE

ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$MITCAD_TEST_WORK/first.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER"
status=$?
UI_RUNNER=""
if grep -Eq '^TestDriver: FAIL([[:space:]]|$)' "$UI_LOG"; then
  grep -E '^TestDriver: FAIL' "$UI_LOG"
  ui_fail 'a step failed'
  exit 1
fi
grep -Eq '^TestDriver: quit' "$UI_LOG" || { ui_fail 'the script did not reach its quit'; exit 1; }
[ "$status" = 0 ] || { ui_fail "the app did not quit cleanly (status $status)"; exit 1; }
if compgen -G "$MITCAD_CRASH_DIR/*.crash" > /dev/null; then
  ls -l "$MITCAD_CRASH_DIR"
  ui_fail 'a crash report was written'
  exit 1
fi
[ "$(grep -c '; view rebuilt$' "$UI_LOG")" = 2 ] ||
  { ui_fail 'the view was not rebuilt exactly once per reset'; exit 1; }
echo 'ok   reset twice: rebuilt, the same picture, selection and undo kept, saved, quit cleanly'
ui_finish 'UI 3D view after a graphics driver reset'
