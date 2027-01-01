#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/framework/SelectionScope.cpp app/MainWindow.cpp app/sketch
# check-all sources: core/model-api/src/sketch.rs core/model/src/document.rs core/sketch/src/project.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-intersect-picks.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-intersect-picks.json
# check-all sources: geometry/src/body_outline.cpp core/model/src/features/sketch.rs
# Intersect applies each pick at once (mitcad#4128, GitHub mitcad/Mitcad#1416),
# through the real UI, the input script
# tools/ui-scripts/sketch-intersect-picks.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-intersect-picks.json: a tapered
# block and an empty sketch on a plane through it), in the Floating and the
# Docked layout: a face, an edge and the whole body, each added at once
# with Intersect still on; the body picked again taken back while the
# face's line and the edge's point stay; the top face, which the plane does
# not reach, refused in the model's words; Esc keeping what was added, Undo
# and Redo a step each; Intersect with Options… previewing a face and
# adding it on OK; Project and Project with Options… taking the whole body
# (mitcad#8213). The sketch after each step is compared here.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-intersect-picks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-intersect-picks.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-intersect-picks.mitcad-ui
ui_start_display

# snapshots FOLDER DESCRIPTION: the sketch's snapshots after each step, as
# the script saved them, checked against each other.
snapshots() {
  python3 - "$1" << 'PY' || ui_fail "$2"
import json
import os
import sys

folder = sys.argv[1]


def read(name):
    with open(os.path.join(folder, name + ".json"), encoding="utf-8") as f:
        sketch = json.load(f)
    return sketch


def ids(sketch):
    return sorted(e["id"] for e in sketch["entities"])


def kinds(sketch, kind):
    return sum(1 for e in sketch["entities"] if e.get("type") == kind)


face, edge, body = read("face"), read("edge"), read("body")
back, refused = read("taken-back"), read("refused")
undone, redone, options = read("undone"), read("redone"), read("options")
problems = []
# The face: one line where the plane cuts it, a linked section.
if kinds(face, "line") != 1:
    problems.append("the face's pick gave %d lines, not 1" % kinds(face, "line"))
if not all(p.get("section") for p in face.get("projections", [])):
    problems.append("the face's projection is not a section")
# The edge: a point where the plane crosses it, nothing else.
if kinds(edge, "line") != 1 or kinds(edge, "point") != kinds(face, "point") + 1:
    problems.append("the edge's pick did not add one point alone")
# The body: more lines, the face's and the edge's kept.
if kinds(body, "line") <= kinds(edge, "line") or not set(ids(edge)) <= set(ids(body)):
    problems.append("the body's pick added no section of its other faces")
# Taken back: as before the body's pick.
if ids(back) != ids(edge):
    problems.append("the body's take-back left %s, not %s" % (ids(back), ids(edge)))
# The refused pick changed nothing.
if ids(refused) != ids(back):
    problems.append("the refused pick changed the sketch")
# Undo brings the body's section back, Redo takes it again.
if ids(undone) != ids(body):
    problems.append("Undo after Esc did not bring the body's section back")
if ids(redone) != ids(back):
    problems.append("Redo did not take the body's section back again")
# Intersect with Options…: the top side's line added on OK.
if kinds(options, "line") != kinds(redone, "line") + 1:
    problems.append("Intersect with Options… did not add the top side's line")
# Project of the body (mitcad#8213): one linked record of the whole body with
# the block's four sides, no section; nothing of it is left when the pick is
# taken back or undone, or the preview cancelled.
def whole(sketch):
    return [p for p in sketch.get("projections", []) if p.get("source") == {"whole_body": True}]


for name in ("outline", "outline-options"):
    made = read(name)
    if len(whole(made)) != 1 or whole(made)[0].get("section"):
        problems.append("%s: the body's outline is not one projection" % name)
    if kinds(made, "line") != kinds(options, "line") + 4:
        problems.append("%s: %d lines came with the body, not 4"
                        % (name, kinds(made, "line") - kinds(options, "line")))
for name in ("outline-taken-back", "outline-undone", "outline-cancelled"):
    if ids(read(name)) != ids(options):
        problems.append("%s: the sketch is not as before the body's pick" % name)
for problem in problems:
    print("FAIL " + problem, file=sys.stderr)
sys.exit(1 if problems else 0)
PY
  echo "ok   $2"
}

# picks NAME [app arguments]: the script's steps in one layout, on a new copy
# of the design in a folder of its own.
picks() {
  local name=$1
  shift
  echo "=== Intersect picks, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/sketch-intersect-picks.json" --save "$files/intersect-picks.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/intersect-picks.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Intersect picks driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Closed Intersect after 4' "$name: three picks added and one taken back, Esc keeping them"
  ui_expect_log 'not taken: ' "$name: the top face, which the plane does not reach, refused in words"
  ui_expect_log 'TestDriver: done' "$name: Intersect's picks applied at once, Intersect with Options… on OK"
  snapshots "$files" "$name: the sketch after each pick, take-back, Undo and Redo"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  picks "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  picks "Docked" --chrome=docked
fi
ui_finish 'UI sketch Intersect picks'
