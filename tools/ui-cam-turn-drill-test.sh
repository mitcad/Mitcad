#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam app/resources/layout/default.json
# check-all sources: core/model/src/cam core/model-cam/src/cam core/model-cam/src/document/cam.rs core/model-cam/src/document/cam/ core/cam/src/turning
# check-all sources: tools/ui-scripts/cam-turn-drill.mitcad-ui tools/ui-scripts/cam-turn-drill.json
# Turn Drill in the CNC group (app/COMMANDS-3.md, "Turning in the CNC
# group"), the input script tools/ui-scripts/cam-turn-drill.mitcad-ui on a
# solid bar without a model (tools/ui-scripts/cam-turn-drill.json): the
# hole drilled on center on a lathe without live tools and bored after it,
# generated, simulated, changed, refused when too shallow, and posted. The
# posted LinuxCNC program is checked here: a constant spindle speed, the
# drill down at X0 only, no canned drill cycle, then the bore tapped in one
# synchronised block.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-turn-drill-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-turn-drill.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-turn-drill.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
"$CLI" run "$here/ui-scripts/cam-turn-drill.json" --save "$WORK/cam-turn-drill.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-turn-drill.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Turn Drill driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Turn Drill, the boring after it, generate, simulate, edit and post"

python3 - "$WORK/setup1.ngc" << 'EOF' || { ui_fail "the posted drilling is not as it should be"; exit 1; }
import re, sys
text = open(sys.argv[1]).read()
drilling = text[text.index("(TURN DRILL 1)"):text.index("(TURN ROUGHING 1)")]
assert re.search(r"^G97 S[1-9]", drilling, re.M), drilling
assert not re.search(r"^G(96|7[0-9]|8[1-9])\b", drilling, re.M), drilling
x = z = None
deepest, feeds = 0.0, 0
for line in drilling.splitlines():
    if line.startswith("(") or "G53" in line:
        continue
    words = dict(re.findall(r"([XZ])(-?[0-9.]+)", line))
    x, z = float(words.get("X", x if x is not None else "nan")), float(words.get("Z", z if z is not None else "nan"))
    if z < 1:  # in the stock: on center, whatever the move
        assert x == 0, line
        deepest = min(deepest, z)
        feeds += line.startswith("G1") or "Z" in words
# 21 mm to the full diameter, the 118 degree point of 12 mm below it.
assert abs(deepest + 24.605) < 0.002, deepest
assert feeds > 4, drilling  # pecks of 5 mm

# The tapping: straight in at X0 at the tap's pitch, at a constant speed.
tapping = text[text.index("(TAPPING 1)"):]
assert re.search(r"^G97 S120 M3$", tapping, re.M), tapping
before, after = tapping.split("G33.1", 1)
assert after.startswith(" Z-15. K2.\n"), tapping
assert re.search(r"(^| )X0\.$", before.rstrip().splitlines()[-1]), tapping
assert re.match(r"G0 X[1-9]", after.splitlines()[1]), tapping
assert not re.search(r"^G(96|1|33)\b(?!\.)", tapping, re.M), tapping
EOF
ui_finish "UI CAM Turn Drill: a solid bar drilled on center, bored and tapped"
