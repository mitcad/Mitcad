#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files core/rvt core/cfb core/import-rvt core/import-ifc core/import-base core/ffi-imports/src/rvt_import.rs core/tests tools/cli
# check-all time limit: 896 (mitcad#4802: the known-good 669 s of tools/ui-rvt-import-test.sh with this project in it, the most of 5.-8.12.2026; a quarter more and 60 s)
# The .rvt import through File > Open of the corpus's MIT-licensed project
# (mitcad#274; a test of its own since mitcad#4802, so that the test
# projects' steps, tools/ui-rvt-import-test.sh, do not wait behind it):
# with MITCAD_RVT_CORPUS (never committed) the project found by its content
# id, its two missing links asked for and skipped, every building element
# on its level's component. Skipped without the corpus.
#
# Runs headless on Xvfb (see ui-test-lib.sh); Qt's own file dialogs
# (--no-native-dialogs), so that paths can be typed.
# Usage: tools/ui-rvt-import-corpus-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
# New and Open replace the design, as these steps expect (mitcad#1172).
ui_open_in_current_window

if [ -z "${MITCAD_RVT_CORPUS:-}" ] || [ ! -f "$MITCAD_RVT_CORPUS/index.tsv" ]; then
  echo "skip the corpus project: MITCAD_RVT_CORPUS is not set"
  echo "PASS: UI rvt import corpus test (skipped)"
  exit 0
fi
PROJECT=$(awk -F'\t' '$2 ~ /^c805df44/ { print $1 }' "$MITCAD_RVT_CORPUS/index.tsv")
if [ -z "$PROJECT" ] || [ ! -f "$MITCAD_RVT_CORPUS/$PROJECT" ]; then
  echo "skip the corpus project: not in MITCAD_RVT_CORPUS"
  echo "PASS: UI rvt import corpus test (skipped)"
  exit 0
fi
NAME=$(basename "$PROJECT")

WORK=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-rvt.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

# open_file path: File > Open (Ctrl+O), the path typed.
open_file() {
  ui_key ctrl+o
  ui_type_path 'Open' "$1"
}

close_report() {
  ui_focus_dialog '^Import Report$'
  ui_step "close the report (Enter)"       ui_key Return
  ui_focus_main
}

ui_start_display
ui_start_app --demo --no-native-dialogs

echo "--- the corpus's MIT-licensed project"
ui_mark
# The first open of this start: the demo design has no changes to keep.
ui_step "open the project (Ctrl+O)"      open_file "$MITCAD_RVT_CORPUS/$PROJECT"
# Its two linked models are not in the corpus: asked for, skipped.
for link in 2024_Facad_Lower.rvt 2024_Facad_Upper.rvt; do
  ui_expect_new "Links dialog: $link of $NAME" "the missing link $link is asked for" 120
  ui_focus_dialog '^Find the Linked Model'
  ui_step "skip $link (Escape)"          ui_key Escape
  ui_expect_new "Links dialog: skipped" "the link is skipped"
done
# The import's own time, from the links skipped to its report (it builds
# the project's 12,000 and more elements as features in the import
# process), is CPU time and grows with the machine's load (mitcad#4524,
# mitcad#4523): about 80 s at the fastest in the checks of December 2026
# before its elements were evaluated and its results written on several
# threads (mitcad#6084), 734 s on a check's busy machine. Its wait is this test's
# time limit (896 s) less the other steps' known-good 42 s and a margin:
# 800 s, so that an import past it fails here with its step named rather
# than at the limit.
import_start=$SECONDS
ui_expect_new "Import report: $NAME: " "the project's report" 800
echo "ok   the project's import took $((SECONDS - import_start)) s"
report=$(grep "Import report: $NAME: " "$UI_LOG" | tail -1)
echo "ok   ${report#*: }"
# Where the import process's time went, by its steps (mitcad#6084), for the
# check's log; no time is asserted.
times=$(grep "Import times of $NAME: " "$UI_LOG" | tail -1)
echo "ok   times: ${times#*"$NAME: "}"
close_report
ui_expect_new "Imported $NAME: " "the elements' bodies" 300
# Where the window's own part of the open went, the view's parts too
# (mitcad#4561), for the check's log; no time is asserted.
opened=$(tail -n +"$((UI_MARK + 1))" "$UI_LOG" | grep -E "Open .*: [0-9]+ ms: read " | tail -1)
echo "ok   window: ${opened#*Open }"
bodies=$(grep -E "Imported $NAME: [0-9]+ bodies" "$UI_LOG" | tail -1 | sed 's/.*: \([0-9]*\) bodies.*/\1/')
[ "${bodies:-0}" -ge 854 ] || ui_fail "only ${bodies:-0} bodies of the project's building elements"
components=$(grep "Imported $NAME: components " "$UI_LOG" | tail -1)
[ -n "$components" ] || ui_fail "no components of levels"
levels=$(grep -o "([0-9]* bodies)" <<< "$components" | wc -l)
[ "$levels" -ge 12 ] || ui_fail "the elements are on $levels components: $components"
echo "ok   $bodies bodies on $((levels - 1)) level components"
ui_step "fit (F6)"                       ui_key F6
ui_capture "$WORK/project.png"

ui_finish "UI rvt import corpus test"
