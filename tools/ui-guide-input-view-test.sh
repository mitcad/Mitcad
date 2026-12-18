#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/tutorials/TutorialGuide.cpp app/tutorials/TutorialGuide.hpp
# check-all sources: app/tutorials/MainWindowGuide.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/CommandPanel.hpp app/framework/CommandPresenter.hpp
# check-all sources: app/framework/CommandSession.hpp app/framework/ShownPart.hpp
# check-all sources: app/MainWindowMcpInput.cpp tools/cli
# check-all sources: tools/ui-scripts/guide-input-view.mitcad-ui tools/ui-scripts/guide-input-view.json
# A tutorial's guide step on a command panel's input scrolled out of the
# panel's view (mitcad#3801, GitHub mitcad/Mitcad#1314; docs/tutorials.md
# "Guide steps") through the real UI, the input script
# tools/ui-scripts/guide-input-view.mitcad-ui, once in the Floating and once
# in the Docked layout, at a regular and a low window height, on a sketch
# that mitcad-cli makes (tools/ui-scripts/guide-input-view.json): Extrude's
# Operation outlined only while the panel's page shows it, brought into view
# once as the step starts, the learner's scrolling standing after it, and a
# hidden or missing input never outlined nor scrolled to. Here each
# Operation step's last outline is checked against the field's last logged
# place as the step ended: the place lies in the outline (not on the
# timeline under the page).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-guide-input-view-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-guide-input-view.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/guide-input-view.mitcad-ui
"$cli" run "$here/ui-scripts/guide-input-view.json" --save "$work/guide.mitcad" || exit 1
ui_start_display

# covered_at_end <log> <step> <place regex>: "ok ..." when the step's last
# outline ("Guide: step <step> outline at x,y wxh", the top window's
# coordinates) before it ended ("Guide: step <step> left") holds the centre
# of the place logged last before the end ("... at cx,cy", the same
# coordinates), and the step's target was shown then. Words by split($0),
# as tools/ui-guide-checks.sh reads them (mawk keeps a stale NF).
covered_at_end() {
  awk -v step="$2" -v place="$3" '
    $0 ~ place { n = split($0, w, " "); split(w[n], c, ","); cx = c[1]; cy = c[2] }
    index($0, "Guide: step " step " outline at ") == 1 { n = split($0, w, " "); o = w[n - 1] " " w[n]; shown = 1 }
    index($0, "Guide: step " step " target not shown") == 1 { shown = 0 }
    index($0, "Guide: step " step " left") == 1 && !found {
      found = 1
      if (!shown || o == "") { print "no target shown as the step ended"; exit }
      split(o, a, " "); split(a[1], p, ","); split(a[2], s, "x")
      ok = cx != "" && cx + 0 >= p[1] + 0 && cx + 0 <= p[1] + s[1] && cy + 0 >= p[2] + 0 && cy + 0 <= p[2] + s[2]
      print (ok ? "ok" : "no") " centre " cx "," cy " in " o
    }
    END { if (!found) print "no end of the step logged" }' "$1"
}

for layout in floating docked; do
  ui_start_app --ui=qt --no-mcp --chrome=$layout --open "$work/guide.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the guide driver timed out ($layout)"
  wait "$UI_RUNNER" || ui_fail "the guide driver failed ($layout): $(grep -E 'TestDriver' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the guide steps on Operation ($layout)"
  ui_expect_log 'Panel Extrude input operation scrolled into view' "Operation out of the view brought into it once ($layout)"
  ui_expect_log 'Guide: step base-op target not shown' "no outline while Operation is scrolled out of view ($layout)"
  ui_expect_log 'Guide: step hidden-wall target not shown' "a hidden field: no outline ($layout)"
  ui_expect_log 'Guide: step missing target not shown' "an input the panel does not have: no outline ($layout)"
  for step in op-regular base-op; do
    result=$(covered_at_end "$UI_LOG" "$step" '^Panel Extrude input operation at ')
    [ "${result%% *}" = ok ] || ui_fail "Operation is not outlined at the end of step $step ($layout): $result"
    echo "ok   Operation outlined at the end of step $step ($layout): ${result#ok }"
  done
  cp -f "$UI_LOG" "$work/$layout.log"
done
ui_finish 'UI guide steps on a panel input out of view'
