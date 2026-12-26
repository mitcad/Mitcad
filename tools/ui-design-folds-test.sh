#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/DesignFolds.cpp app/browser/DesignFolds.hpp app/browser/MainWindowDesignFolds.cpp
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/browser/TimelineWidget.cpp
# check-all sources: app/browser/MainWindowTimelineList.cpp app/framework/GlassCard.cpp app/framework/DesignTags.cpp
# check-all sources: app/MainWindow.cpp app/WindowManager.cpp tools/cli
# check-all sources: tools/ui-scripts/design-folds.mitcad-ui tools/ui-scripts/design-folds-restart.mitcad-ui
# check-all sources: tools/ui-scripts/design-folds.json tools/ui-scripts/design-folds-changed.json
# The Browser and the timeline as a design was left (mitcad#6572, GitHub
# mitcad/Mitcad#1918) through the real UI, in the Floating layout with the
# History list, in two starts of MitCad with the input scripts
# tools/ui-scripts/design-folds.mitcad-ui (folds and collapsed cards kept as
# designs close and given back as they open, each design its own) and
# design-folds-restart.mitcad-ui (the same after a restart, a design changed
# between the starts, the strip). The designs are synthetic, made and
# changed by mitcad-cli.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-design-folds-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_REMEMBER_DESIGN_FOLDS=1 # the library turns the memory off
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The designs beside the test's settings, which ui_cleanup takes with them.
work=$UI_CONFIG/designs
mkdir -p "$work" "$UI_CONFIG/Mitcad"
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/design-folds.json" --save "$work/first.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log" >&2; ui_fail "mitcad-cli: the design"; exit 1; }
cp "$work/first.mitcad" "$work/second.mitcad"
cp "$work/first.mitcad" "$work/third.mitcad"

# The History list, and the Projects card out of the column's way.
printf '[timeline]\npresentation=list\n[projects]\npanel=false\npanelTopBar=false\n' > "$UI_CONFIG/Mitcad/Mitcad.conf"

# run_script <script> <name>: one start of MitCad on first.mitcad running
# tools/ui-scripts/<script>.mitcad-ui; the app ends with it.
run_script() {
  echo "--- $2"
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  "$UI_APP" --no-recovery --ui=qt --no-mcp --chrome=floating --open "$work/first.mitcad" > "$UI_LOG" 2>&1 &
  UI_RUNNER=$!
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$2: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" ||
    { ui_fail "$2: $(grep -E 'TestDriver|^Design folds|opened as left| card: ' "$UI_LOG" | tail -12)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$2"
}

ui_start_display
run_script design-folds "folded, closed and opened again"
"$cli" run "$here/ui-scripts/design-folds-changed.json" --open "$work/third.mitcad" --save "$work/third.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log" >&2; ui_fail "mitcad-cli: the changed design"; exit 1; }
run_script design-folds-restart "after a restart, and a design changed meanwhile"
ui_finish 'UI folds kept for a design'
