#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/files/MainWindowEditInPlace.cpp app/files/MainWindowLinks.cpp
# check-all sources: app/files/LinkLines.cpp app/framework/SavedState.hpp core/model/src/document/components.rs
# check-all sources: core/model/src/document/linked_feature_names.rs core/model/src/document/link_updates.rs
# check-all sources: core/model/src/document/edit_in_place.rs core/model-api/src/components.rs tools/cli
# check-all sources: tools/ui-scripts/linked-names-unsaved.mitcad-ui tools/ui-scripts/linked-flexible-source.json
# check-all sources: tools/ui-scripts/linked-flexible-holder.json
# A design whose opening replaced the name of a linked design's joint stays
# modified until it is saved (mitcad#7823, GitHub mitcad/Mitcad#2084), in the
# window: the asterisk, the question of Close, Save and the next opening, and
# the same of a design read from its file for Edit in Place, in the Floating
# and the Docked layout (tools/ui-scripts/linked-names-unsaved.mitcad-ui).
# mitcad-cli writes the designs; those of an earlier MitCad are made of them
# by taking the record of the names out and putting the old name back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-linked-names-unsaved-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-linked-names-unsaved.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/linked-names-unsaved.mitcad-ui

# run_cli SCRIPT DESIGN: the design the commands make, in the folder it is in.
run_cli() {
  (cd "$(dirname "$2")" && "$cli" run "$1" --save "$2") > "$work/cli.log" 2>&1 ||
    { cat "$work/cli.log"; ui_fail "mitcad-cli: $(basename "$2")"; exit 1; }
}

# The commands: the slider of the linked design renamed Key slide; the holder
# of it; the same with a block of its own (sub); an assembly of that (top).
python3 -I - "$here/ui-scripts" "$work" << 'PY' || { ui_fail 'the commands of the designs'; exit 1; }
import json, sys
scripts, work = sys.argv[1:]
def read(name):
    return json.load(open(f"{scripts}/{name}", encoding="utf-8"))
def write(name, commands):
    with open(f"{work}/{name}", "w", encoding="utf-8") as out:
        json.dump(commands, out)
def block(at):
    return [{"cmd": "activate_component", "component": "C0"},
            {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
             "corner": [at, at], "length": 5, "width": 5, "height": 5, "operation": "new_body"}}]
write("source.json", read("linked-flexible-source.json")
      + [{"cmd": "rename_feature", "uid": "F5", "name": "Key slide"}])
holder = json.loads(json.dumps(read("linked-flexible-holder.json")).replace("@SOURCE@", "source.mitcad"))
holder = [c for c in holder if "expect" not in c]
write("holder.json", holder)
write("sub.json", holder + block(100))
write("top.json", block(-100) + [{"cmd": "insert_component", "path": "sub.mitcad", "name": "Sub"}])
PY

# as_before DESIGN: the design as a MitCad that did not record the names
# saved it, the joint still called Joint1.
as_before() {
  python3 -I - "$1" << 'PY' || { ui_fail "$(basename "$1") as saved before"; exit 1; }
import json, sys
path = sys.argv[1]
with open(path, encoding="utf-8") as text:
    design = json.load(text)
names = design.pop("linked_feature_names")
assert list(names.values()) == ["Key slide"], names
for feature in design["features"]:
    if feature["uid"] in names:
        feature["name"] = "Joint1"
with open(path, "w", encoding="utf-8") as out:
    json.dump(design, out)
PY
}

ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  files=$work/$layout
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  run_cli "$work/source.json" "$files/source.mitcad"
  run_cli "$work/holder.json" "$files/holder.mitcad"
  run_cli "$work/sub.json" "$files/sub.mitcad"
  as_before "$files/holder.mitcad"
  as_before "$files/sub.mitcad"
  run_cli "$work/top.json" "$files/top.mitcad"
  cp "$files/sub.mitcad" "$files/sub-before"
  ui_start_app --ui=qt --no-mcp --no-recovery "--chrome=$layout" --open "$files/holder.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: quit' "$layout: modified by its opening, asked about, saved and opened again"
  python3 -I - "$files/holder.mitcad" << 'PY' || { ui_fail "$layout: the saved holder"; exit 1; }
import json, sys
with open(sys.argv[1], encoding="utf-8") as text:
    design = json.load(text)
names = design["linked_feature_names"]
assert list(names.values()) == ["Key slide"], names
assert [f["name"] for f in design["features"] if f["uid"] in names] == ["Key slide"]
PY
  echo "ok   $layout: Save wrote the joint's name and its record"
  cmp -s "$files/sub.mitcad" "$files/sub-before" || { ui_fail "$layout: Discard changed sub.mitcad"; exit 1; }
  echo "ok   $layout: Discard left the file edited in place as it was"
done
ui_finish 'UI linked names unsaved'
