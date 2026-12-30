#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamMachinesDialog.cpp app/cam/CamMachinesDialog.hpp app/cam/CamToolTable.cpp app/cam/CamMachinesShared.hpp
# check-all sources: app/cam/ToolTargets.cpp app/cam/ToolTargets.hpp app/cam/CamToolLibraryDialog.cpp
# check-all sources: app/cam/MainWindowCam.cpp core/model-cam/src/cam/tool_files.rs core/model/src/cam/library.rs core/model-cam/src/document/cam/tools.rs tools/cli
# check-all sources: app/cam/CamLibrariesDialog.cpp app/cam/CamLibraryPanel.cpp app/cam/CamLibraryItems.cpp
# check-all sources: app/cam/CamToolLibraryDialog.cpp
# check-all sources: tools/ui-scripts/cam-tool-library.mitcad-ui tools/ui-scripts/cam-tool-library-no-design.mitcad-ui
# Machines and Tools…' tool table and the machine libraries edited in place
# (mitcad#2839, GitHub mitcad/Mitcad#902, app/COMMANDS.md "The CNC
# group"), on a design this script writes: a router with 55 tools (ball end
# mills at T1, T6, …, T51, flat end mills at the rest), Facing 1 on T3 and
# Facing 2 on T5, and a second router with T1 and T6:
#   - tools/ui-scripts/cam-tool-library.mitcad-ui: the ball end mills found
#     and selected in the 55, copied to the second router without taking
#     its T1 and T6; deleting T3 shows Facing 1 and No keeps both; the
#     renumber preview refuses a taken number, and T3 renumbered to T60
#     takes Facing 1 along; T5 deleted (Facing 2 waits for a tool), then
#     no new, duplicated or pasted tool takes T5 unasked, and the table's
#     Copy, Duplicate and Paste keys each have one shortcut after the Tools
#     menu was open (mitcad#6772); a tool moved to the second
#     router and undone as one step; a tool written to CSV and to a tools
#     file and read into the second router; a tool library's milling
#     records read with the skipped one named; the second router backed up
#     to a file and read back as a copy; that copy saved to your library,
#     edited there (the design keeps its tool), the edit persists, made the
#     default for new setups, which New Setup still chooses.
#   - tools/ui-scripts/cam-tool-library-no-design.mitcad-ui: MitCad started
#     again without a design: Tools › Libraries › Machine Library… shows
#     your library as the first run left it.
# The CSV is checked here: its headings with their units and the tool's
# values as the tool list has them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-tool-library-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-tool-library.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
# Which action Qt gives a key to ("Shortcut event Ctrl+C to QAction ...").
export MITCAD_LOG_SHORTCUTS=1

# The design: 55 tools on the router, named "ball 01" or "flat 02", 1 to
# 12 mm across.
tools=""
for n in $(seq 1 55); do
  if [ $((n % 5)) -eq 1 ]; then kind=ball; else kind=flat; fi
  name=$(printf '%s %02d' "$kind" "$n")
  cutting=""
  [ "$n" -eq 1 ] && cutting=', "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}'
  tools+="${tools:+,}
      {\"number\": $n, \"name\": \"$name\", \"shape\": {\"kind\": \"$kind\"}, \"diameter\": $((n % 12 + 1)),
       \"flute_length\": 10, \"length\": 30$cutting}"
done
cat > "$WORK/cam-tool-library.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "cam_machine_put", "machine": {
    "id": "router",
    "machine": {"name": "Router", "controller": "grbl",
                "travel": {"min": [0, 0, -100], "max": [500, 500, 0]},
                "spindle": {"min_rpm": 8000, "max_rpm": 24000, "nose_diameter": 50, "nose_length": 80},
                "max_feed": 5000, "rapid_feed": 6000},
    "tools": {"tools": [$tools
    ]}
  }},
  {"cmd": "cam_machine_put", "machine": {
    "id": "router-2",
    "machine": {"name": "Router 2", "controller": "grbl",
                "travel": {"min": [0, 0, -100], "max": [500, 500, 0]},
                "spindle": {"min_rpm": 8000, "max_rpm": 24000, "nose_diameter": 50, "nose_length": 80},
                "max_feed": 5000, "rapid_feed": 6000},
    "tools": {"tools": [
      {"number": 1, "name": "flat 2-01", "shape": {"kind": "flat"}, "diameter": 6, "flute_length": 10, "length": 30},
      {"number": 6, "name": "flat 2-06", "shape": {"kind": "flat"}, "diameter": 8, "flute_length": 10, "length": 30}
    ]}
  }},
  {"cmd": "cam_setup_add", "setup": {"bodies": ["F2.b0"], "machine": "router",
    "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 1}}},
  {"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "facing"}, "tool": 3}},
  {"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "facing"}, "tool": 5}}
]
EOF
# A tool library's records: a flat end mill in millimetres (number 4), a
# ball end mill in inches (number 5) and a holder, which is not read.
cat > "$WORK/shop-tools.json" << 'EOF'
{"version": 14, "data": [
  {"type": "flat end mill", "unit": "millimeters", "description": "shop flat 4",
   "geometry": {"DC": 4, "LCF": 12, "LB": 25, "NOF": 3}, "post-process": {"number": 4}},
  {"type": "ball end mill", "unit": "inches", "description": "shop ball 1/8",
   "geometry": {"DC": 0.125, "LCF": 0.5, "LB": 1, "NOF": 2}, "post-process": {"number": 5}},
  {"type": "holder", "description": "ER20 collet chuck"}
]}
EOF
"$CLI" run "$WORK/cam-tool-library.json" --save "$WORK/cam-tool-library.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
mkdir -p "$WORK/cam-library"
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
ui_start_display

# run_script input [args…]: MitCad driven by the input script to its end;
# fails when the driver did not finish.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1
  shift
  ui_start_app --ui=qt --no-mcp "$@"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM tool library driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
}

echo "--- The tool table, tool files and your library"
run_script cam-tool-library.mitcad-ui --open "$WORK/cam-tool-library.mitcad"
ui_expect_log 'TestDriver: done' "found, copied, renumbered, kept from silent reuse, moved and undone, written and read"

# The spreadsheet: millimetres, degrees, rpm and mm/min in its headings,
# T2's values as the tool list has them (3 mm across, 10 mm flutes, 30 mm
# stick-out, no speeds and feeds).
csv=$WORK/flat-02.csv
[ -f "$csv" ] || ui_fail "the CSV was not written"
head -n 1 "$csv" | tr -d '\r' | grep -qx 'Number,Name,Shape,Diameter (mm),Shank Diameter (mm),Flute Length (mm),Stick-Out (mm),Flutes,Corner Radius (mm),Point Angle (deg),Angle (deg),Tip Diameter (mm),Holder,Spindle Speed (rpm),Feed (mm/min),Plunge Feed (mm/min)' ||
  ui_fail "the CSV's headings: $(head -n 1 "$csv")"
sed -n 2p "$csv" | tr -d '\r' | grep -qx '2,flat 02,flat end mill,3,,10,30,2,,,,,,,,' ||
  ui_fail "the CSV's row of T2: $(sed -n 2p "$csv")"
[ "$(wc -l < "$csv")" -eq 2 ] || ui_fail "the CSV has $(wc -l < "$csv") lines, not 2"
echo "ok   the CSV has T2's values in the tool list's units"
# The library's file of the copy: version 2 after the tool deleted there.
grep -q '"version": 2' "$WORK/cam-library/cam/machines/router-2-2.json" ||
  ui_fail "the library's file is not at version 2"
echo "ok   the library's machine was written in place"

echo "--- Your library without a design"
run_script cam-tool-library-no-design.mitcad-ui
ui_expect_log 'TestDriver: done' "Machine Library… shows your library without a design"

ui_finish "UI CAM tool library: find, copy, renumber, move, files, libraries edited in place"
