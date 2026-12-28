#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJobs.cpp app/framework/ComputeProgress.cpp app/framework/ComputeProgress.hpp
# check-all sources: app/framework/WaitCursor.cpp app/framework/WaitCursor.hpp
# check-all sources: app/framework/CommandSession.cpp app/framework/DocumentSession.cpp app/framework/TestDriver.cpp
# check-all sources: tools/cli tools/ui-compute-lib.sh tools/ui-scripts/compute-interrupted-preview.mitcad-ui
# Background computation (P7) inside a long kernel operation, through the
# real UI, without a test delay, on a 150 mm rod with a cosmetic thread
# (tools/ui-compute-test.sh has the jobs between features, the progress
# dialog and the result store):
#   1. A long kernel operation (P7e): the preview of a modelled thread,
#      cancelled with Esc while OCCT sweeps and cuts the groove, stops
#      within a second of the request; OK while its preview computes makes
#      the thread.
#   2. The wait cursor (mitcad#268): every wait's "Wait cursor on" has its
#      "off" (the progress dialog's or the end's), none is left on once
#      idle; a wait nested in a wait (a test hook) with its progress dialog;
#      a cursor left on (a test hook) is cleared once idle.
#   3. A preview interrupted with its panel open (the worker control of the
#      in-process test driver, tools/ui-scripts/
#      compute-interrupted-preview.mitcad-ui: the window has no control that
#      stops only a preview): it shows nothing; OK computes the edit itself,
#      in its progress dialog, cancelled there inside the kernel; each
#      cancel stops within a second; then OK computes the thread.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-compute-kernel-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
source "$(dirname "$0")/ui-compute-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-compute-kernel.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
# The wait cursor's test hooks (mitcad#268): Nested Wait (Test) and Leave
# Wait Cursor On (Test).
export MITCAD_TEST_WAIT_CURSOR=1

# stopped_soon label: the job named label stopped within a second of its
# cancel request (both logged since the mark: the progress dialog's Cancel
# or, for a job without one such as a preview, the cancel itself). Not
# scaled for a slower host: the kernel calls whose OCCT algorithms do not
# look at their progress range are given up within 10 ms of the cancel
# (core/ffi-kernel/src/kernel/abandon.rs). The modelled thread's call (OCCT's pipe
# shell) was not among them and held the cancel for the rest of the call
# on the loaded cluster nodes (mitcad#2887).
stopped_soon() {
  local requested stopped
  ui_expect_new "Computing $1 cancelled after" "$1 cancelled" 30
  requested=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" |
    sed -n "s/.*Computing $1: cancel requested after \([0-9]*\) ms.*/\1/p" | tail -1)
  stopped=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" |
    sed -n "s/.*Computing $1 cancelled after \([0-9]*\) ms.*/\1/p" | tail -1)
  [ -n "$requested" ] && [ -n "$stopped" ] || ui_fail "$1: no times of the cancel logged"
  [ $((stopped - requested)) -lt 1000 ] ||
    ui_fail "$1 stopped $((stopped - requested)) ms after the cancel request (at $requested ms)"
  echo "ok   $1 stopped $((stopped - requested)) ms after the cancel request (at $requested ms)"
}

ui_start_display

echo "--- A long kernel operation (P7e): cancelled inside it"
# No test delay: the groove of a modelled thread on a 150 mm rod takes
# seconds (4.5 s with OCCT's release libraries, which the Linux debug
# build links), in OCCT's sweeps, the grooves' common and the boolean cut,
# which a cancel stops inside (the common could not be stopped before
# mitcad#102: a cancel a second and a half into the preview waited for it).
cat > "$WORK/rod.json" << 'EOF'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 10},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c1}"}],
    "extent": {"type": "distance", "distance": 150}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
    "thread": {"designation": "M10x1.5", "class": "6g"}}}
]
EOF
"$CLI" run "$WORK/rod.json" --save "$WORK/rod.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli rod"; }

ui_start_app --open "$WORK/rod.mitcad"
ui_step "fit (F6)"                       ui_key F6
ui_step "edit Thread1 (double-click)"    ui_double_click_logged "Timeline Thread1"
ui_expect_log "Editing F3 with Thread" "editing Thread1"
ui_wait_idle
ui_mark
ui_step "Modeled"                        ui_click_logged "Panel Thread input modeled"
ui_expect_new "Thread: Modeled = on" "modelled"
ui_expect_new "Computing preview started" "the preview computes" 30
sleep 1
# Not ui_focus_main, which waits for the preview: the panel has the keyboard.
ui_key Escape # Esc a second into the preview
stopped_soon preview
ui_expect_new "Command Thread cancelled" "the command cancelled with it"
no_new "Progress dialog shown: preview" "no progress dialog for the preview"
no_new "Preview Thread: ok" "nothing previewed"
no_new "Edited F3" "Thread1 stays cosmetic"
ui_step "edit Thread1 (double-click)"    ui_double_click_logged "Timeline Thread1"
ui_expect_new "Editing F3 with Thread" "editing Thread1 again"
ui_wait_idle
ui_mark
ui_step "Modeled"                        ui_click_logged "Panel Thread input modeled"
ui_expect_new "Computing preview started" "the preview computes" 30
ui_key Return # OK while the preview computes
ui_expect_new "Computing preview done in" "the preview ran to its end" 120
ui_expect_new "Edited F3" "OK made the thread" 120
# What the cancel stopped short was not kept: the groove is cut in.
ui_expect_volume "Body Body1 (F2.b0): volume 11780.972 -> \([0-9.]*\) mm3" 9771.222684120039 \
  "the groove cut in" 1e-3
grep -q "The document was read while a job computes it" "$UI_LOG" && ui_fail "the document was read during a job"
ui_crashed && ui_fail "crashed"
# The previews take no wait cursor (no job here waits for the worker);
# the nested waits below check this log's wait cursors.

echo "--- The wait cursor (mitcad#268): a wait nested in a wait, with its progress dialog"
# Nested Wait (Test): a job of two seconds; 200 ms into its wait, while
# that holds the cursor, a second wait for it starts inside the first
# one's loop and shows the progress dialog after its own 400 ms.
ui_mark
ui_step "nested wait (search)"            ui_command "Nested Wait"
ui_expect_new "Wait cursor on: nested wait test (depth 1)" "the wait's cursor"
ui_expect_new "Wait cursor on: nested wait test (nested) (depth 2)" "the nested wait's cursor"
ui_expect_new "Progress dialog shown: nested wait test (nested)" "the nested wait's progress dialog"
ui_expect_new "Wait cursor off: nested wait test (nested) (depth 2)" "its cursor gone with the dialog"
ui_expect_new "Computing nested wait test done in" "the job done" 10
ui_expect_new "Wait cursor off: nested wait test (depth 1)" "the first wait's cursor gone at its end"
lines=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E '^(Wait cursor (on|off): nested|Progress dialog shown: nested)' |
  sed -E 's/^(Wait cursor|Progress dialog) //' | tr '\n' ';')
[ "$lines" = "on: nested wait test (depth 1);on: nested wait test (nested) (depth 2);off: nested wait test (nested) (depth 2);shown: nested wait test (nested);off: nested wait test (depth 1);" ] ||
  ui_fail "the nested waits in another order: $lines"
echo "ok   in order: $lines"
ui_focus_main
wait_cursor_balanced "the nested waits"

echo "--- The wait cursor (mitcad#268): one left on is cleared once idle"
ui_mark
ui_step "leave a wait cursor on (search)" ui_command "Leave Wait Cursor On"
ui_expect_new "Wait cursor left on for a test: test hook" "an override cursor set and left (the test hook)"
ui_expect_new "Wait cursor left on after test hook: cleared" "cleared once idle"
ui_expect_new "Wait cursor at idle: none set" "none left"
ui_crashed && ui_fail "crashed"
grep -q "OCCT view event failed" "$UI_LOG" && ui_fail "OCCT reported a failed view operation"
ui_stop_app

echo "--- A preview interrupted with its panel open: OK computes the edit itself"
# The window has no control that stops a preview and keeps its panel
# (mitcad#634: Esc and Cancel end the command, a newer input replaces the
# preview); the in-process test driver stops it through the worker, as a
# failed or interrupted computation would. The script: a second into the
# modelled thread's preview, it is stopped (nothing shown, OK enabled);
# OK computes the edit itself in its progress dialog, cancelled there a
# second in; OK again computes the thread.
MITCAD_TEST_INPUT=$(cd "$(dirname "$0")" && pwd)/ui-scripts/compute-interrupted-preview.mitcad-ui \
  ui_start_app --open "$WORK/rod.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the test script did not end in 300 s"
wait "$UI_RUNNER"
status=$?
UI_RUNNER=""
grep -q '^TestDriver: done' "$UI_LOG" && [ "$status" = 0 ] ||
  ui_fail "the test script failed (exit $status): $(grep -m1 'TestDriver: FAIL' "$UI_LOG")"
echo "ok   the script ran to its end"
UI_MARK=0
ui_expect_new "Preview Thread: cancelled" "the interrupted preview showed nothing"
stopped_soon preview
ui_expect_new "Progress dialog shown: edit_feature" "OK computed the edit itself, with its progress dialog"
stopped_soon edit_feature
ui_expect_new "Thread: OK cancelled" "OK was cancelled"
ui_expect_new "Computing edit_feature done in" "OK again computed the thread"
ui_expect_volume "Body Body1 (F2.b0): volume 11780.972 -> \([0-9.]*\) mm3" 9771.222684120039 \
  "the groove cut in" 1e-3
no_new "Progress dialog shown: preview" "no progress dialog for the previews"
grep -q "The document was read while a job computes it" "$UI_LOG" && ui_fail "the document was read during a job"
grep -qE "SIGSEGV|SIGABRT|terminate called|Aborted|Segmentation fault" "$UI_LOG" && ui_fail "crashed"

ui_finish "UI compute kernel test"
