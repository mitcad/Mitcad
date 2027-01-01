#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: core/model/src/exchange core/model/src/exchange.rs geometry/io/src/step.cpp
# check-all sources: app/files/MainWindowFiles.cpp app/files/MainWindowOpenSave.cpp app/WindowManager.cpp
# check-all sources: tools/ui-scripts/step-assembly-scale.mitcad-ui tools/cli/step_assembly_scale.py
# Import... from the Start page of a STEP assembly of thousands of products
# (mitcad#8130), its Undo, a smaller one as One base feature, and Open... of
# that one into a new design: the Linux runner of
# tools/ui-scripts/step-assembly-scale.mitcad-ui, whose steps
# tools/ui-windows-step-assembly-scale-test.ps1 runs in the Windows VM.
# tools/cli/step_assembly_scale.py makes both files and counts what they hold,
# the first one here a quarter of the report's 6720 products: with all of them
# the test passes too, but its import alone takes 26 s (K102, W-718).
# cli.step_assembly_scale imports them all.
# Where every copy is placed is checked by cli.step_assembly_scale.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-step-assembly-scale-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-step-assembly-scale.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

# make_assembly file prefix part: makes a file and gives what it holds to the
# steps as MITCAD_TEST_<prefix>_<name>.
make_assembly() {
  local lines name value
  lines=$(python3 -I "$here/cli/step_assembly_scale.py" "$work/$1" --part "$3") || ui_fail "$1 was not made"
  while IFS='=' read -r name value; do
    export "MITCAD_TEST_$2_$name=$value"
  done <<< "$lines"
  echo "ok   $1: ${lines//$'\n'/, }"
}
make_assembly large.stp LARGE 4
make_assembly small.stp SMALL 20

export MITCAD_TEST_WORK=$work MITCAD_START_PAGE=1
export MITCAD_TEST_INPUT=$here/ui-scripts/step-assembly-scale.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { tail -n 40 "$UI_LOG" >&2; ui_fail "the driver timed out"; }
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "Import... of a large STEP assembly from the Start page, Undo, a second import, Open... of it"

ui_finish "UI STEP assembly scale test"
