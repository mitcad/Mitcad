#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamToolLibraryDialog.cpp app/cam/CamToolEditor.cpp app/cam/CamLibrariesDialog.cpp app/cam/CamLibraryPanel.cpp
# check-all sources: core/model/src/cam/tool_library.rs core/model-cam/src/cam/tool_files.rs core/model-cam/src/document/cam/tool_libraries.rs
# check-all sources: resources/cam/tools/mitcad-turning-metric.json resources/cam/tools/earlier/mitcad-turning-metric.json tools/ui-scripts/cam-lathe-tool-library.mitcad-ui
# Lathe tools in the standard tool libraries (docs/cam.md, "Standard tool
# libraries and tool cribs"), the input script
# tools/ui-scripts/cam-lathe-tool-library.mitcad-ui: MitCad started without
# a design on a new library folder with one lathe, 8 stations and no live
# tools. Turning (metric) is there as an older MitCad copied it, and gets
# the default tools it has not; a new tool made from its holder's code; a left hand turning tool of it
# duplicated, its copy's insert code edited, added to the lathe's crib with
# its insert, and a U-drill added too, on center in a static holder.
# The files are checked here.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-lathe-tool-library-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-lathe-tool-library.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-lathe-tool-library.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
# The default libraries copied, as a new user has them.
export MITCAD_DEFAULT_TOOL_LIBRARIES=1
mkdir -p "$MITCAD_CAM_LIBRARY_DIR/cam/machines"
cat > "$MITCAD_CAM_LIBRARY_DIR/cam/machines/plain-lathe.json" << EOF
{"format": "mitcad-cam-machine", "version": 1, "machine": {"name": "Plain lathe", "controller": "linuxcnc_turning",
  "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
  "spindle": {"min_rpm": 50, "max_rpm": 3000, "spin_up_seconds": 2, "nose_diameter": 0, "nose_length": 0},
  "max_feed": 5000, "rapid_feed": 20000,
  "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50, "axes": {}}}, "tools": {"tools": []}}
EOF
# The turning library copied by an older MitCad: without two tools and two
# bars' smallest bores, the second bar's overhang changed by the user.
mkdir -p "$MITCAD_CAM_LIBRARY_DIR/cam/tools"
python3 - "$ROOT/resources/cam/tools/mitcad-turning-metric.json" "$MITCAD_CAM_LIBRARY_DIR/cam/tools" << 'EOF'
import json, sys
library = json.load(open(sys.argv[1]))
gone = ("t-tn-groove-r-1616-2", "t-tn-groove-r-1616-3")
library["tools"] = [t for t in library["tools"] if t["id"] not in gone]
bar = next(t for t in library["tools"] if t["id"] == "t-tn-bore-s10k-sclcr06")
bar["version"] = 1
del bar["tool"]["min_bore"]
bar = next(t for t in library["tools"] if t["id"] == "t-tn-bore-s16q-sclcr09")
bar["version"] = 1
del bar["tool"]["min_bore"]
bar["tool"]["length"] = 77.0
json.dump(library, open(f"{sys.argv[2]}/mitcad-turning-metric.json", "w"))
open(f"{sys.argv[2]}/.mitcad-default-libraries", "w").write("mitcad-turning-metric\n")
EOF
ui_start_display
ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM lathe tool library driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "lathe tools of Turning (metric) edited and added to a lathe"
python3 - "$MITCAD_CAM_LIBRARY_DIR/cam" << 'EOF' || { ui_fail "the library or the lathe is not as it should be"; exit 1; }
import json, sys
cam = sys.argv[1]
library = json.load(open(f"{cam}/tools/mitcad-turning-metric.json"))["tools"]
assert len(library) == 88, len(library)
by_id = {t["id"]: t for t in library}
assert "t-tn-groove-r-1616-2" in by_id and "t-tn-groove-r-1616-3" in by_id
assert by_id["t-tn-bore-s10k-sclcr06"]["tool"]["min_bore"] == 13, by_id["t-tn-bore-s10k-sclcr06"]
mine = by_id["t-tn-bore-s16q-sclcr09"]  # the user's change kept
assert mine["tool"]["length"] == 77 and "min_bore" not in mine["tool"], mine
new = library[-2]["tool"]  # from its code
assert new["shape"]["kind"] == "grooving" and new["shape"]["width"] == 3 and new["shape"]["inside"], new
assert new["diameter"] == 20 and new["min_bore"] == 25, new
assert new["catalog"]["part_number"] == "MGIVL 2520-3", new
copy = library[-1]["tool"]
first = next(t["tool"] for t in library if t["id"] == "t-tn-pclnl-2525m12")
assert first["insert"]["insert"] == "CNMG 120408" and first["shape"]["nose_radius"] == 0.8, first
assert copy["insert"]["insert"] == "CNMG 120412" and copy["insert"]["hand"] == "left", copy
assert abs(copy["shape"]["nose_radius"] - 1.2) < 1e-9, copy  # the new code's radius
crib = json.load(open(f"{cam}/machines/plain-lathe.json"))["tools"]["tools"]
by = {t["number"]: t for t in crib}
assert sorted(by) == [1, 2], by
assert by[1]["insert"] == copy["insert"] and by[1]["source"]["file"] == "mitcad-turning-metric", by[1]
assert by[2]["shape"]["kind"] == "drill" and by[2]["diameter"] == 20 and "mount" not in by[2], by[2]
EOF
ui_finish "UI CAM lathe tool library: Turning (metric), an insert edited, a turning tool and a drill into a plain lathe's crib"
