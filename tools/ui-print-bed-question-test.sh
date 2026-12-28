#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files
# check-all sources: app/framework/Command.hpp app/framework/CommandSession.cpp app/OcctViewer.cpp
# check-all sources: core/3mf core/zip tools/cli
# check-all sources: core/model/src/exchange core/model/src/exchange.rs core/model-api/src/exchange.rs
# check-all sources: app/MainWindow.cpp app/MainWindowContextMenu.cpp core/model/src/document/print_bed.rs
# Send to Slicer of a component of two bodies, each with a print bed face,
# selected and sent whole as 3MF (mitcad#857), through the real UI with a
# fake slicer (a script that writes the arguments it was started with):
#   1. Send asks which face, writing nothing yet: both faces highlighted in
#      the bed face's green, Bodies' highlight left out, the question naming
#      the piece and the count in the panel's row and the status bar, Send
#      as assembled beside the Bed face field; Enter meanwhile is refused;
#      the mouse on a green face names its body, a click on another face
#      says to click a green one; a click on the tall body's top sends the
#      3MF file with the piece turned over onto that face, the last line
#      naming it.
#   2. Tab picks the green faces in turn and Enter sends on the one picked.
#   3. Esc ends the question (rows hidden, marks gone, nothing sent, the
#      panel open) and the next Esc cancels.
#   4. Send as assembled sends the piece as assembled.
#   5. The format STL chosen while asking ends the question likewise.
# The other sends: tools/ui-print-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-print-bed-question-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-print-bed-question.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
# The app's temporary folder, where the files for the slicer go.
export TMPDIR=$WORK/tmp
mkdir -p "$TMPDIR"
ARGS=$WORK/slicer-args.txt

# The fake slicer: one line per argument.
cat > "$WORK/fake-slicer.sh" << EOF
#!/bin/sh
printf '%s\n' "\$@" > "$ARGS.part"
mv "$ARGS.part" "$ARGS"
EOF
chmod +x "$WORK/fake-slicer.sh"
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
# STL to start with (3MF is the first time's default, mitcad#655).
printf '[print]\nslicerName=Fake slicer\nslicerProgram=%s\nformat=stl\n' "$WORK/fake-slicer.sh" \
  > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"

# slicer_ran: waits for the fake slicer's arguments of this run.
slicer_ran() {
  for _ in $(seq 1 50); do
    [ -f "$ARGS" ] && return 0
    sleep 0.2
  done
  ui_fail "the slicer was not started"
}

# A component Pair (O1, Pair:1) of two boxes: Tall (F1.b0), 20 x 10 x 10,
# its top the print bed face; Low (F2.b0), 10 x 10 x 5 beside it, a side
# the print bed face.
cat > "$WORK/pair.json" << 'EOF'
[
  {"cmd": "create_component", "name": "Pair"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 20, "width": 10, "height": 10, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [30, 0],
    "length": 10, "width": 10, "height": 5, "operation": "new_body"}},
  {"cmd": "rename_body", "uid": "F1.b0", "name": "Tall"},
  {"cmd": "rename_body", "uid": "F2.b0", "name": "Low"},
  {"cmd": "set_print_bed_face", "uid": "F1.b0", "face": "F1:top"},
  {"cmd": "set_print_bed_face", "uid": "F2.b0", "face": "F2:side0"},
  {"cmd": "activate_component", "component": "C0"}
]
EOF
"$CLI" run "$WORK/pair.json" --save "$WORK/pair.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display
ui_start_app --open "$WORK/pair.mitcad"
PAIR=$TMPDIR/mitcad-print/pair
QUESTION="Not sent yet: Pair:1 has 2 print bed faces. Click the green one to put on the bed."
ui_step "fit (F6)"                       ui_key F6
ui_expect_log "Browser Root/Pair:1 at " "the browser lists Pair:1"

# pair_send [entries]: Pair:1 selected in the browser, 3D Print (the
# Format that many entries down when given), Send: it asks which print bed
# face, and sends nothing yet.
pair_send() {
  rm -f "$ARGS"
  ui_mark
  ui_step "select Pair:1"                ui_click_logged "Browser Root/Pair:1"
  ui_expect_new "Selected: 1 component" "Pair:1 selected"
  ui_step "3D print (search)"            ui_command "Send to Slicer"
  ui_expect_new "Panel Send to Slicer input format at " "the panel"
  if [ $# -gt 0 ]; then
    ui_step "format"                     ui_choose "Panel Send to Slicer input format" "$1"
  fi
  ui_step "send (Enter)"                 ui_key Return
  ui_expect_new "3D Print bed face to choose for the file: 2 faces: Tall F1:top in Pair:1; Low F2:side0 in Pair:1" \
    "Send asks which of the two print bed faces"
  # The question beside the Bed face row and in the status bar, naming the
  # piece and the count (the review's finding 2).
  ui_expect_new "Panel Send to Slicer note bed_question: $QUESTION" "the panel's row asks, saying nothing was sent"
  ui_expect_new "Panel Send to Slicer asks: $QUESTION" "the status bar asks the same"
  ui_expect_new "Send to Slicer marks: face F1.b0/F1:top in O1, face F2.b0/F2:side0 in O1" \
    "both faces highlighted in the bed face's green"
  # The green faces stand out: Bodies' picks are not drawn meanwhile (4).
  ui_expect_new "Send to Slicer picks not drawn beside the marks: Bodies" "the bodies' highlight left out beside the marks"
  # Send as assembled beside the Bed face field, on its line (5).
  ui_expect_new "Panel Send to Slicer action bed_assembled.0 at " "Send as assembled shown"
  local field button
  read -r _ field <<< "$(ui_logged_at "Panel Send to Slicer input bed_face")"
  read -r _ button <<< "$(ui_logged_at "Panel Send to Slicer action bed_assembled.0")"
  [ $((field - button)) -le 12 ] && [ $((button - field)) -le 12 ] ||
    ui_fail "Send as assembled is not beside the Bed face field (y $button, field $field)"
  echo "ok   Send as assembled beside the Bed face field"
  sleep 0.5
  [ -f "$ARGS" ] && ui_fail "the slicer was started before the choice"
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "3D Print: .* bodies as" && ui_fail "files were written before the choice"
  echo "ok   nothing sent before the choice"
}

# expect_hidden key description: the panel's row `key` hidden, as the
# panel logs its rows after a change.
expect_hidden() {
  local i
  for i in $(seq 1 45); do
    tail -n +$((UI_MARK + 1)) "$UI_LOG" |
      grep -qE "^Panel Send to Slicer input $1 at -?[0-9]+,-?[0-9]+ \(hidden\)$" && { echo "ok   $2"; return; }
    ui_poll_pause "$i"
  done
  ui_fail "$2: the row $1 is not logged hidden since the mark"
}

# pair_file top: the 3MF file holds one object of both boxes, the lowest
# point on the bed, Tall's top at z = top and the boxes as assembled to
# each other (Low's top 5 below Tall's when turned over, 5 above its
# bottom otherwise).
pair_file() {
  python3 - "$PAIR/pair.3mf" "$1" << 'EOF' || ui_fail "the 3MF file of Pair:1"
import sys, zipfile, xml.etree.ElementTree as ET
ns = {"m": "http://schemas.microsoft.com/3dmanufacturing/core/2015/02"}
model = ET.fromstring(zipfile.ZipFile(sys.argv[1]).read("3D/3dmodel.model"))
top = float(sys.argv[2])
items = model.findall("m:build/m:item", ns)
assert len(items) == 1, f"{len(items)} build items"
objects = {o.get("id"): o for o in model.findall("m:resources/m:object", ns)}
components = objects[items[0].get("objectid")].findall("m:components/m:component", ns)
heights = {}
lowest = float("inf")
for component in components:
    part = objects[component.get("objectid")]
    # 3MF maps row vectors, p' = p * M with the move last.
    m = [float(v) for v in (component.get("transform") or "1 0 0 0 1 0 0 0 1 0 0 0").split()]
    zs = {}
    for v in part.findall("m:mesh/m:vertices/m:vertex", ns):
        p = [float(v.get(a)) for a in "xyz"]
        z = p[0] * m[2] + p[1] * m[5] + p[2] * m[8] + m[11]
        zs.setdefault(round(p[2], 6), []).append(z)
        lowest = min(lowest, z)
    heights[part.get("name")] = {k: (min(z), max(z)) for k, z in zs.items()}
print(f"     {heights}")
assert abs(lowest) < 1e-4, f"lowest z {lowest}"
# Tall's top (z = 10 in the design) lies flat at `top`.
low, high = heights["Tall"][10.0]
assert abs(low - top) < 1e-4 and abs(high - top) < 1e-4, heights["Tall"]
# Low's top (5) and bottom (0) where the same move puts them: 5 from
# Tall's top either way.
low, high = heights["Low"][5.0]
assert abs(abs(low - top) - 5) < 1e-4 and abs(high - low) < 1e-4, heights["Low"]
EOF
}

echo "--- 1. Send asks which face; a click on one sends"
ui_step "3D print, 3MF"                  pair_send 1
# Send (Enter) while asking is refused: the Bed face is needed (3).
ui_mark
ui_step "Enter while asking"             ui_key Return
ui_expect_new "Send to Slicer: OK refused" "Send waits for the bed face"
sleep 0.3
[ -f "$ARGS" ] && ui_fail "Enter sent the piece while asking"
echo "ok   nothing sent"
# The mouse on a green face names its body in the status bar (6).
ui_mark
ui_step "hover Tall's top"               xdotool mousemove $(ui_pick_at "face F1.b0/F1:top at")
ui_expect_new "3D Print hint: Tall: print bed face" "the status bar names the face's body"
# A click on another face picks nothing and says what to click (7).
ui_mark
ui_step "click a face that is not green" ui_click_pick "refused face "
ui_expect_new "not taken: Not one of the print bed faces: click a green face." "the status bar says to click a green face"
sleep 0.3
[ -f "$ARGS" ] && ui_fail "a click on another face sent the piece"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "3D Print bed face of" && ui_fail "a click on another face chose it"
echo "ok   the click on another face chose nothing"
ui_mark
ui_step "click Tall's top"               ui_click_pick "face F1.b0/F1:top at"
ui_expect_new "3D Print bed face of the file: Tall F1:top in Pair:1" "the click chose Tall's top"
ui_expect_new "3D Print bed: Tall on F1:top, plate 128.000,128.000, transform " "the piece turned onto it"
ui_expect_new "3D Print: 2 bodies as 3mf (high) to $PAIR: " "then the 3MF file was written"
ui_expect_new "Done Send to Slicer" "and the panel closed"
# The last line names the face chosen (6).
ui_expect_new "3D Print last line: Sent 2 bodies to " "the last line"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "3D Print last line: " | tail -1 |
  grep -qF ". Pair:1 on Tall's print bed face." || ui_fail "the last line does not name the face chosen"
echo "ok   the last line names the face chosen"
slicer_ran
[ "$(cat "$ARGS")" = "$PAIR/pair.3mf" ] || ui_fail "the slicer's arguments: $(cat "$ARGS")"
pair_file 0
echo "ok   the 3MF file has the piece on Tall's top, the boxes together"

echo "--- 2. Tab and Enter"
# The keyboard (9): Tab picks the green faces in turn, each drawn in the
# Bed face's colour while the other stays green; Enter sends on it.
ui_step "Escape (clear the selection)"   ui_key Escape
ui_step "3D print, 3MF"                  pair_send
ui_mark
ui_step "Tab"                            ui_key Tab
ui_expect_new "Send to Slicer: Tab steps Bed Face: " "Tab picks a face"
ui_expect_new "Send to Slicer Bed Face listed: Tall: print bed face" "Tall's top first"
ui_expect_new "Send to Slicer marks: face F2.b0/F2:side0 in O1" "the other face stays green"
ui_mark
ui_step "Tab"                            ui_key Tab
ui_expect_new "Send to Slicer Bed Face listed: Low: print bed face" "then Low's side"
ui_expect_new "Send to Slicer marks: face F1.b0/F1:top in O1" "Tall's top green again"
ui_mark
ui_step "Tab"                            ui_key Tab
ui_expect_new "Send to Slicer Bed Face listed: Tall: print bed face" "then Tall's top again"
ui_mark
ui_step "Enter: Tall's top"              ui_key Return
ui_expect_new "3D Print bed face of the file: Tall F1:top in Pair:1" "Enter chose the face Tab picked"
ui_expect_new "Done Send to Slicer" "and sent it"
slicer_ran
pair_file 0
echo "ok   the 3MF file has the piece on Tall's top"

echo "--- 3. Esc ends the question"
# Esc ends the question (the review's finding 1): nothing sent, the panel
# open; the next Esc cancels it.
ui_step "Escape (clear the selection)"   ui_key Escape
ui_step "3D print, 3MF"                  pair_send
ui_mark
ui_step "Esc: the question ends"         ui_key Escape
ui_expect_new "3D Print bed face of the file: not asked any more (Esc)" "Esc ends the question"
ui_expect_new "Send to Slicer marks: none" "the marks gone"
expect_hidden bed_face "the Bed face row hidden"
expect_hidden bed_question "the question gone"
sleep 0.3
[ -f "$ARGS" ] && ui_fail "Esc sent the piece"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qE "^(Done|Command) Send to Slicer" && ui_fail "Esc closed the panel"
echo "ok   nothing sent, the panel open"
ui_mark
ui_step "Esc again: cancel"              ui_key Escape
ui_expect_new "Command Send to Slicer cancelled" "the next Esc cancels"
[ -f "$ARGS" ] && ui_fail "the cancel sent the piece"
echo "ok   nothing sent"

echo "--- 4. Send as assembled"
# Send as assembled sends the piece as it is assembled.
ui_step "Escape (clear the selection)"   ui_key Escape
ui_step "3D print, 3MF"                  pair_send
ui_mark
ui_step "Send as assembled"              ui_click_logged "Panel Send to Slicer action bed_assembled.0"
ui_expect_new "3D Print bed face of the file: kept as assembled" "Send as assembled keeps the piece as assembled"
ui_expect_new "3D Print bed: kept as assembled: F1.b0, F2.b0" "the bed: as assembled"
ui_expect_new "Done Send to Slicer" "and sends it"
slicer_ran
pair_file 10
echo "ok   the 3MF file has the piece as assembled"

echo "--- 5. The format changed while asking"
# What is sent changes while asking (8): the format STL ends the question,
# its rows hidden, and Bodies drawn again. Each STL file lies on its
# body's own print bed face, which the marks now show beside Bodies'
# picks (mitcad#1109).
ui_step "Escape (clear the selection)"   ui_key Escape
ui_step "3D print, 3MF"                  pair_send
ui_mark
ui_step "format STL"                     ui_choose "Panel Send to Slicer input format" -1
ui_expect_new "3D Print bed face: 2 faces; Tall F1:top in Pair:1; Low F2:side0 in Pair:1" \
  "each STL file on its body's print bed face"
ui_expect_new "Send to Slicer picks not drawn beside the marks: none" "Bodies drawn again"
# The faces in use are the two the question showed: the marks stay, and
# their line is logged again only when a refresh between clears them.
marks=$(grep -F "Send to Slicer marks: " "$UI_LOG" | tail -1)
[ "$marks" = "Send to Slicer marks: face F1.b0/F1:top in O1, face F2.b0/F2:side0 in O1" ] ||
  ui_fail "the faces in use are not highlighted: '$marks'"
echo "ok   the faces in use highlighted"
expect_hidden bed_face "the Bed face row hidden"
expect_hidden bed_question "the question gone"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "^Panel Send to Slicer error: " && ui_fail "the panel shows an error"
[ -f "$ARGS" ] && ui_fail "the format change sent the piece"
echo "ok   nothing sent, nothing asked"
ui_mark
ui_step "cancel (Esc)"                   ui_key Escape
ui_expect_new "Command Send to Slicer cancelled" "Esc cancels the panel"
[ -f "$ARGS" ] && ui_fail "the cancel sent the piece"
echo "ok   nothing sent"

ui_crashed && ui_fail "crashed"
ui_finish "UI 3D print: which print bed face"
