#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate/MainWindowSimulate.cpp app/simulate/MainWindowSimulateNonlinear.cpp
# check-all sources: app/simulate/NonlinearSteps.cpp app/framework/CommandPanel.cpp app/framework/NoteRow.cpp
# check-all sources: core/fea/src/nonlinear.rs core/fea/src/control.rs core/model/src/document/simulation.rs
# check-all sources: core/model-api/src/simulation.rs tools/ui-scripts/simulate-convergence-live.mitcad-ui
# check-all sources: tools/ui-scripts/simulate-convergence-live.json
# Convergence while a nonlinear study is solved (mitcad#7002): the input
# script tools/ui-scripts/simulate-convergence-live.mitcad-ui on a small bar
# whose eighth load step is halved until it may be halved no more
# (tools/ui-scripts/simulate-convergence-live.json). The panel opened during
# the solve lists each increment as it ends, with why one did not converge;
# after the solve it lists the results' history. Then from the session log:
# each increment that ended while the panel was open was in the panel before
# the status line's next progress (the solve's 250 ms timer), and the lines
# during and after the solve are the same but for the reasons.
#
# Runs headless on Xvfb (see ui-test-lib.sh). The design is made in
# build/ui-simulate-convergence-live.
# Usage: tools/ui-simulate-convergence-live-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-simulate-convergence-live
mkdir -p "$work"
# Without the lock of a run stopped while the design was open.
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
"$CLI" run "$here/ui-scripts/simulate-convergence-live.json" --save "$work/simulate-convergence-live.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli"; exit 1; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-convergence-live.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/simulate-convergence-live.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
# How the solve went, for a failure.
grep -E '^Simulation (increment|solve|solved|steps|convergence)[ :]' "$UI_LOG" | sed 's/^/note: /' | head -60
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Simulate convergence driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Convergence opened during the solve, filled in, and the results' history after it"

# Each increment in the panel before the next progress in the status line.
late=$(awk '
  /^Simulation convergence panel: Pull is being solved, / { open = 1; next }
  /^Simulation convergence panel: Pull, / { exit }
  !open { next }
  /^Simulation increment [0-9]+ of Pull: / { ended++; line = $0 }
  /^Simulation convergence: / { ended = ended > 0 ? ended - 1 : 0 }
  /^Message band: progress Solving Pull: / && ended > 0 { print line; exit }
' "$UI_LOG")
if [ -n "$late" ]; then
  ui_fail "an increment ended without a line in the open panel: $late"
else
  echo "ok   each increment in the panel as it ended"
fi

# The same lines during and after the solve, but for the reasons.
awk '
  /^Simulation convergence panel: Pull is being solved, / { live = 1; next }
  /^Simulation convergence panel: Pull, / { exit }
  live && /^Simulation convergence: / { sub(/; (halved|stopped): .*$/, ""); print }
' "$UI_LOG" > "$work/during.txt"
awk '
  /^Simulation convergence panel: / { n++; next }
  n == 2 && /^Simulation convergence: / { print }
' "$UI_LOG" > "$work/after.txt"
if [ "$(grep -c . "$work/after.txt")" = 13 ] && diff "$work/during.txt" "$work/after.txt"; then
  echo "ok   the same 13 lines during and after the solve"
else
  ui_fail "Convergence's lines during and after the solve differ, or are not 13"
fi
ui_finish "UI Simulate: Convergence during a nonlinear solve"
