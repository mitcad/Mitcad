#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/RecognizeThreads.cpp app/browser/RecognizedThreadText.cpp
# check-all sources: app/browser/BrowserController.cpp core/model/src/thread_recognition.rs
# check-all sources: core/model/src/document/thread_conversion.rs core/model/src/features/thread_conversion.rs
# check-all sources: core/model-api/src/thread_recognition.rs tools/cli
# Recognize Threads… (mitcad#5978, follow-up of mitcad#5749) through the
# real UI, in the Floating and the Docked layout, on a design mitcad-cli
# makes: a hub with a radial hole tapped M6x1 (modelled), exported to STEP
# and imported as a base feature, its body named Hub:
#   - Recognize Threads… on Hub's Browser row: the dialog lists one row,
#     "M6x1 internal thread, … mm long", checked, and selects its faces as
#     the row's preview. Cancel (Escape): the preview's selection goes, the
#     design is as it was (its title unmarked), nothing is converted.
#   - Again, Convert (Alt+V): one thread converted; the saved design has the
#     cosmetic M6x1 thread. Undo takes back "Convert Threads", and a second
#     Undo finds no other step: the conversion was one step and Cancel left
#     none.
#   - The design in inches (Docked): the row's length is in inches, the
#     designation still M6x1.
# A row's length has a no-break space before its unit (mitcad#6211).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-recognize-threads-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-recognize-threads.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# The no-break space (U+00A0) between a length and its unit in the rows.
NBSP=$'\xc2\xa0'

# The hub 30 across and 20 high about Z, its bore of 12, a radial hole of
# M6x1's minor diameter along X from the bore out, tapped M6x1 (modelled),
# written to STEP.
cat > "$WORK/hub.json" << EOF
[
  {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 30,
    "height": 20, "symmetric": true, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 12,
    "height": 24, "symmetric": true, "operation": "cut"}},
  {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "yz", "center": [0, 0], "diameter": 4.917468,
    "height": 20, "operation": "cut"}},
  {"cmd": "add_feature", "def": {"type": "thread", "faces": [{"body": "F1.b0", "face": "F3:side0"}],
    "thread": {"designation": "M6x1"}, "modeled": true}},
  {"cmd": "export", "path": "$WORK/hub.step"}
]
EOF
"$CLI" run "$WORK/hub.json" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the hub"; }

# The STEP file imported as a supplier's part is, its body named Hub; the
# second one in inches.
cat > "$WORK/import.json" << EOF
[
  {"cmd": "import_file", "path": "$WORK/hub.step", "structure": "base"},
  {"cmd": "rename_body", "uid": "F1.b0", "name": "Hub"}
]
EOF
cat > "$WORK/import-inches.json" << EOF
[
  {"cmd": "import_file", "path": "$WORK/hub.step", "structure": "base"},
  {"cmd": "rename_body", "uid": "F1.b0", "name": "Hub"},
  {"cmd": "set_units", "length": "in"}
]
EOF

# expect_new_re pattern description: a line since the mark matches the
# extended regular expression.
expect_new_re() {
  local i
  for i in $(seq 1 50); do
    grep -qE -- "$1" < <(tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG") && { echo "ok   $2"; return; }
    ui_poll_pause "$i"
  done
  ui_fail "$2: no line matching '$1' since the mark"
}

# never_new_re pattern description: no line since the mark matches.
never_new_re() {
  if grep -qE -- "$1" < <(tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG"); then
    grep -E -- "$1" < <(tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG") | head -5
    ui_fail "$2"
  fi
  echo "ok   $2"
}

check() {
  local file=$1 description=$2
  shift 2
  local IFS=,
  echo "[$*]" > "$WORK/check.json"
  "$CLI" run "$WORK/check.json" --open "$file" > "$WORK/check.log" 2>&1 ||
    { cat "$WORK/check.log"; ui_fail "$description"; }
  echo "ok   $description"
}

# open_dialog NAME: Recognize Threads… from Hub's row, the dialog focused.
open_dialog() {
  ui_step "right-click Hub"                    ui_click_logged "Browser Root/Bodies/Hub" 3
  ui_step "choose Recognize Threads..."        ui_menu_choose "Recognize Threads..."
  ui_focus_dialog '^Recognize Threads$'
  ui_expect_new "Recognize Threads in F1.b0: 1 thread(s)" "$1: one thread found"
}

# recognize NAME [app arguments]: the steps in one layout, on a new copy of
# the design in a folder of its own.
recognize() {
  local name=$1 file title
  shift
  echo "=== Recognize Threads, $name"
  mkdir -p "$WORK/$name"
  file=$WORK/$name/hub.mitcad
  "$CLI" run "$WORK/import.json" --save "$file" > "$WORK/cli.log" 2>&1 ||
    { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the imported hub"; }
  ui_start_app "$@" --open "$file"
  ui_step "fit (F6)"                           ui_key F6
  ui_expect_log "Bodies shown: F1.b0" "$name: the imported hub shown"
  ui_focus_main
  title=$(ui_window_title)

  echo "--- $name: Recognize Threads, cancelled"
  ui_mark
  open_dialog "$name"
  expect_new_re "Recognize Threads row 1: M6x1 internal thread, [0-9.]+${NBSP}mm long \(checked\)" \
    "$name: the row is M6x1, its length in mm, checked"
  expect_new_re "Selected: [0-9]+ faces? \[face F1:" "$name: the row's faces selected as its preview"
  ui_step "cancel (Escape)"                    ui_key Escape
  ui_focus_main
  ui_expect_new "Recognize Threads in F1.b0 cancelled" "$name: cancelled"
  ui_expect_new "Selected: nothing" "$name: the preview's selection gone"
  never_new_re "Converted [0-9]+ thread|Convert Threads" "$name: nothing converted"
  [ "$(ui_window_title)" = "$title" ] || ui_fail "$name: Cancel changed the design: '$(ui_window_title)'"
  echo "ok   $name: the design as it was"

  echo "--- $name: Recognize Threads, converted"
  ui_mark
  open_dialog "$name"
  ui_step "convert (Alt+V)"                    ui_key alt+v
  ui_focus_main
  ui_expect_new "Converted 1 thread(s) of F1.b0: M6x1" "$name: the thread converted"
  ui_mark
  ui_key ctrl+s
  ui_expect_new "Saved $file" "$name: saved"
  check "$file" "$name: the saved design has the cosmetic M6x1 thread" \
    '{"expect": {"query": {"query": "threads", "cosmetic": true}, "some": {"designation": "M6x1", "internal": true, "modeled": false}}}'

  echo "--- $name: one undo step"
  ui_mark
  ui_key ctrl+z
  ui_expect_new "Undo: Convert Threads" "$name: Undo takes back Convert Threads"
  ui_focus_main
  ui_mark
  ui_key ctrl+z
  ui_focus_main
  never_new_re "Undo: [^ ]" "$name: no other step to undo (Cancel left none)"
  grep -q "Recompute failed" "$UI_LOG" && ui_fail "$name: a recompute failed"
  ui_stop_app
}

# inches: the design in inches, the row's length in inches.
inches() {
  local file
  echo "=== Recognize Threads, inches"
  mkdir -p "$WORK/inches"
  file=$WORK/inches/hub.mitcad
  "$CLI" run "$WORK/import-inches.json" --save "$file" > "$WORK/cli.log" 2>&1 ||
    { cat "$WORK/cli.log"; ui_fail "mitcad-cli: the hub in inches"; }
  ui_start_app --chrome=docked --open "$file"
  ui_step "fit (F6)"                           ui_key F6
  ui_expect_log "Bodies shown: F1.b0" "inches: the imported hub shown"
  ui_focus_main
  ui_mark
  open_dialog "inches"
  expect_new_re "Recognize Threads row 1: M6x1 internal thread, 0\.[0-9]+${NBSP}in long \(checked\)" \
    "inches: the row's length in inches, the designation M6x1"
  ui_step "cancel (Escape)"                    ui_key Escape
  ui_focus_main
  ui_expect_new "Recognize Threads in F1.b0 cancelled" "inches: cancelled"
  ui_stop_app
}

ui_start_display
recognize "Floating" --chrome=floating
recognize "Docked" --chrome=docked
inches
ui_finish "UI Recognize Threads"
