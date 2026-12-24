#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/EditNamedView.cpp app/view/EditNamedView.hpp app/view/ViewAngles.hpp app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/render/RenderImagePanel.cpp app/render/RenderImageDialog.cpp app/render/RenderBatch.cpp
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/DrawingTools.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/named-view-angles.mitcad-ui tools/ui-scripts/named-view-angles-reopen.mitcad-ui
# check-all sources: tools/ui-scripts/named-view-angles-uses.mitcad-ui tools/ui-scripts/named-view-angles.json
# check-all sources: tools/ui-scripts/named-view-angles-uses.json tools/cli
# Edit Named View… (mitcad#5476, Cloud report #2111) through the real UI,
# the shared input scripts (mitcad#5507; also run by
# tools/ui-windows-named-view-angles-test.ps1) on a 60 x 40 x 20 mm block
# with a named view Detail that looks at the front, which mitcad-cli makes
# (tools/ui-scripts/named-view-angles.json):
#   - tools/ui-scripts/named-view-angles.mitcad-ui: a named view's Browser
#     menu has Edit Named View… after Update with Current View; it opens the
#     panel with Pitch, Yaw and Roll read from the view (0, 0, 0 for the
#     front), and the 3D view shows the view. Pitch 20, Yaw -30 previews the
#     view from the front right above; OK changes the named view (one undo
#     step, Change Named View Detail); Show View then turns the view there.
#     Opened again, the panel reads 20, -30, 0; a Roll typed and Cancel
#     (Esc) put back the view shown before the panel, the named view
#     unchanged. Undo gives the front again; the angles typed again and
#     saved, the file keeps the view (read here).
#   - tools/ui-scripts/named-view-angles-reopen.mitcad-ui: after the design
#     is opened again the panel reads 20, -30, 0 again. Pitch 90 shows the
#     view exactly as the orientation cube's Top face does. One click on a
#     named view's row shows it (mitcad#5677, Cloud report #2172): Detail,
#     again after an orbit on the row already selected (no slow-click
#     rename starts), Home, Top, Front and Right. Ctrl and Shift clicks, the
#     arrow keys and a click on the Named Views folder's row show none; F2
#     still renames Detail.
#   - tools/ui-scripts/named-view-angles-uses.mitcad-ui on another design
#     (tools/ui-scripts/named-view-angles-uses.json: the block, Detail, an
#     empty drawing): Detail changed with add_named_view replace: true to
#     Pitch 20, Yaw -30, then Render Image of it renders with the changed
#     camera and a drawing's Base View along it gets the changed direction
#     and up (mitcad#5507).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-named-view-angles-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-named-view-angles.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
file=$work/views.mitcad
"$cli" run "$here/ui-scripts/named-view-angles.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the block"; }
"$cli" run "$here/ui-scripts/named-view-angles-uses.json" --save "$work/uses.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the block with a drawing"; }
export MITCAD_TEST_WORK=$work

# The view's place in the file: its eye and its up, rounded to a micrometre.
saved_view() {
  python3 -c 'import json, sys
d = json.load(open(sys.argv[1]))
v = [v for v in d["views"] if v["name"] == "Detail"][0]
print(" ".join("%.3f" % c for c in v["eye"] + v["up"]), "%g" % v["height"])' "$file"
}

# run <script> <design> <what>: MitCad started on the design with the
# shared input script, which ends it.
run() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$2"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$1: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$3"
}

ui_start_display
run named-view-angles "$file" "Edit Named View: Pitch 20, Yaw -30 kept, Cancel, Undo, saved"
ui_expect_log 'Changed named view Detail: pitch 20, yaw -30, roll 0' 'OK changed Detail'
# The eye 500 mm from the target, which with the height stays as it was.
[ "$(saved_view)" = "264.923 -386.899 181.010 -0.171 0.296 0.940 120" ] ||
  ui_fail "the file has Detail at '$(saved_view)'"
echo "ok   the file keeps the changed view, its distance and height"

run named-view-angles-reopen "$file" \
  "opened again: the angles read back, Pitch 90 as Top, one click on a named view shows it"

run named-view-angles-uses "$work/uses.mitcad" \
  "Render Image and Base View along a named view changed with replace"
ui_expect_log 'Render image view: Detail, eye 264.923 -386.899 181.010' 'Render Image used the changed camera'
ui_expect_log '"cmd":"add_drawing_view"' 'a base view placed along the changed named view'

ui_finish "UI named view angles test"
