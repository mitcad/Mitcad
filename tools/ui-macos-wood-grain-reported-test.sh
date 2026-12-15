#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/TexturedBody.hpp app/render/GrainProjection.hpp app/OcctViewer.cpp
# check-all sources: app/render/CyclesRenderer.cpp app/render/RenderMode.cpp core/model-base/src/appearance/grain.rs
# check-all sources: core/model-base/src/appearance/wood_textures.rs core/model-base/textures
# check-all sources: app/framework/TestDriver.cpp tools/ui-wood-grain-joint.py
# Each body its own part of a wood's grain (mitcad#2605, mitcad#2624,
# GitHub mitcad/Mitcad#663) on the reported design, in the Qt frontend on
# macOS (mitcad#3775): the counterpart of tools/ui-wood-grain-reported-test.sh
# (Linux), with the same checks, when the private test files have the
# design (MITCAD_MITCAD_REPORTED, github-663/; never committed; its archive
# and design found by their content ids, skipped (77) without them): two
# 3 mm plates of the built-in Pine side by side in a component, joined
# along their long sides, whose grain read as one board.
#   - The shaded view draws both with the texture, each with a grain offset
#     of its own (`View textured body <uid>: 1 textured looks, grain offset
#     <u> <v>`), different for the two.
#   - Seen from below (Bottom View, orthographic), the stripes' direction
#     in a strip 10 mm wide on each side next to the joint differs by
#     clearly more than between two strips the same distance apart on one
#     body: at least 3 degrees on average and twice as much
#     (tools/ui-wood-grain-joint.py, on the 3D view's picture).
#   - After a redraw (Wireframe, then the shaded style again) the view
#     shows the same, and no other grain offset is logged.
#   - The rendered view (32 samples, on the CPU) of the same faces from
#     below: the directions differ across the joint by at least 1 degree
#     more than within a body.
#   - Body2 moved 15 mm with Move/Copy, the design saved and opened again:
#     each body keeps the grain offset it had.
# The steps are tools/ui-scripts/wood-grain-reported.mitcad-ui and
# wood-grain-reported-reopen.mitcad-ui. The pictures (bottom-shaded.png,
# bottom-redrawn.png, bottom-rendered.png) stay in <out>/pictures.
# Usage: bash tools/ui-macos-wood-grain-reported-test.sh <app> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
if [ $# -lt 1 ] || [ $# -gt 2 ]; then
  echo "usage: $0 <app> [out directory]" >&2
  exit 2
fi

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  shasum -a 256 "$1" | cut -c1-8
}

archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/github-663/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 46d2c230 ] && { archive=$candidate; break; }
done
if [ -z "$archive" ] || ! command -v unzip > /dev/null; then
  echo "SKIP: the reported design of the private test files (MITCAD_MITCAD_REPORTED/github-663) or unzip is not here"
  exit 77
fi
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
ui_init "$1" "${2:-ui-macos-wood-grain-reported}"
UI_TIMEOUT=900
export MITCAD_TEST_WORK=$UI_OUT/files
export MITCAD_TEST_PICTURES=$UI_OUT/pictures
export MITCAD_TEST_STEP_MS=100
export MITCAD_NO_UPDATE_CHECK=1
export MITCAD_RENDER_SAMPLES=32
# A run before this one left its design and pictures there.
rm -rf -- "${MITCAD_TEST_WORK:?}" "${MITCAD_TEST_PICTURES:?}"
mkdir -p "$MITCAD_TEST_WORK/reported" "$MITCAD_TEST_PICTURES"
unzip -o -q "$archive" -d "$MITCAD_TEST_WORK/reported" || {
  echo "FAIL: the reported archive was not unpacked" >&2
  exit 1
}
reported=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 1037c354 ] && { reported=$candidate; break; }
done < <(find "$MITCAD_TEST_WORK/reported" -name '*.mitcad' -type f | sort)
if [ -z "$reported" ]; then
  echo "FAIL: the reported archive holds no design 1037c354" >&2
  exit 1
fi
# A name of the test's own: the file is saved and opened again.
FILE=$MITCAD_TEST_WORK/plates.mitcad
cp "$reported" "$FILE" || {
  echo "FAIL: the reported design was not copied" >&2
  exit 1
}
# The rendered view on the CPU, as the other macOS tests of it: the VM's
# paravirtual GPU is no Metal render device to rely on.
mkdir -p "$MITCAD_SETTINGS_DIR/nocodo.fi"
printf '[render]\ndevice=cpu\n' > "$MITCAD_SETTINGS_DIR/nocodo.fi/Mitcad.ini"

# offsets log: each pine body's grain offsets the view logged, "<uid> <u>
# <v>" per line, sorted; a body drawn with two offsets has two lines.
offsets() {
  grep -o "^View textured body F[34]\.b0: [0-9]* textured looks, grain offset [-0-9.]* [-0-9.]*" "$1" |
    sed 's/^View textured body \([^:]*\): .* grain offset /\1 /' | LC_ALL=C sort -u
}

# expect_offsets log what: both bodies drawn with one offset each, as at
# first.
expect_offsets() {
  local now
  now=$(offsets "$1")
  if [ "$now" = "$first" ]; then
    ui_pass "$2: each body keeps its grain offset"
  else
    ui_fail "$2: the grain offsets changed: '$(tr '\n' ';' <<< "$now")', first '$(tr '\n' ';' <<< "$first")'"
  fi
}

# joint log picture [column]: the measurement of tools/ui-wood-grain-joint.py
# (JSON).
joint() {
  python3 "$here/ui-wood-grain-joint.py" measure "$1" "$MITCAD_TEST_PICTURES/$2.png" ${3:+"$3"}
}

# expect_joint json what minimum factor margin: the stripes' directions
# differ across the joint by at least `minimum` degrees, `factor` times and
# `margin` degrees more than within a body.
expect_joint() {
  local verdict
  if verdict=$(python3 "$here/ui-wood-grain-joint.py" expect "$1" "$3" "$4" "$5"); then
    ui_pass "$2: ${verdict#ok }"
  else
    ui_fail "$2: $verdict"
  fi
}

echo "--- The shaded view, a redraw and the rendered view from below; a move and a save"
MITCAD_TEST_INPUT=$here/ui-scripts/wood-grain-reported.mitcad-ui ui_run_app grain \
  --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$FILE"
log=$UI_LOG_FILE
ui_expect_log 'Opened .*plates[.]mitcad' 'the reported design opened'
for body in F3.b0 F4.b0; do
  ui_expect_log "^View textured body $body: 1 textured looks, grain offset" "$body is drawn with the pine's texture"
done
# The offsets drawn before the first picture, as the Linux test's "first".
sed -n '/^TestDriver: line [0-9]*: screenshot-view .*bottom-shaded\.png/q;p' "$log" > "$UI_OUT/grain-first.log"
first=$(offsets "$UI_OUT/grain-first.log")
echo "     grain offsets: $(tr '\n' ';' <<< "$first")"
if [ "$(grep -c . <<< "$first")" != 2 ]; then
  ui_fail "not one grain offset for each body: '$first'"
elif [ "$(cut -d' ' -f2- <<< "$first" | LC_ALL=C sort -u | grep -c .)" != 2 ]; then
  ui_fail "the two bodies have the same grain offset"
else
  ui_pass "each body has a grain offset of its own"
fi
ui_expect_log '^Camera direction 0 0 1 up .*\(orthographic' 'seen from below, orthographic'

shaded=""
if [ -s "$MITCAD_TEST_PICTURES/bottom-shaded.png" ]; then
  shaded=$(joint "$log" bottom-shaded) || ui_fail "the shaded view was not measured: $shaded"
  echo "     shaded: $shaded"
  expect_joint "$shaded" "the shaded view: the two plates' grain differs across the joint" 3.0 2.0 0.0
else
  ui_fail "no picture of the shaded view"
fi

if [ -s "$MITCAD_TEST_PICTURES/bottom-redrawn.png" ] && [ -n "$shaded" ]; then
  redrawn=$(joint "$log" bottom-redrawn) || ui_fail "the redrawn view was not measured: $redrawn"
  echo "     redrawn: $redrawn"
  if python3 "$here/ui-wood-grain-joint.py" same "$shaded" "$redrawn"; then
    ui_pass "the redrawn view shows the same grain"
  else
    ui_fail "the redrawn view shows other grain: $redrawn, first $shaded"
  fi
else
  ui_fail "no picture of the redrawn view"
fi

if [ -s "$MITCAD_TEST_PICTURES/bottom-rendered.png" ] && [ -n "$shaded" ]; then
  column=$(python3 "$here/ui-wood-grain-joint.py" field "$shaded" joint)
  rendered=$(joint "$log" bottom-rendered "$column") || ui_fail "the rendered view was not measured: $rendered"
  echo "     rendered: $rendered"
  expect_joint "$rendered" "the rendered view: the two plates' grain differs across the joint" 1.0 1.0 1.0
else
  ui_fail "no picture of the rendered view"
fi
ui_expect_log '^Render worker ready: Cycles' 'the worker runs Cycles'
ui_expect_log "^Render view [0-9]+: $MITCAD_RENDER_SAMPLES samples in " "the view rendered $MITCAD_RENDER_SAMPLES samples"
ui_expect_log '^Moved 1 bodies \(' 'Body2 moved'
ui_expect_log 'Saved .*plates[.]mitcad' 'saved'
# The redraw, the rendered view and the move logged no other offset.
expect_offsets "$log" "the redraw, the rendered view and the move"
ui_expect_log '^TestDriver: done' 'every step of tools/ui-scripts/wood-grain-reported.mitcad-ui'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'

echo "--- Opened again"
MITCAD_TEST_INPUT=$here/ui-scripts/wood-grain-reported-reopen.mitcad-ui ui_run_app reopen \
  --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$FILE"
ui_expect_log 'Opened .*plates[.]mitcad' 'the moved design opened again'
for body in F3.b0 F4.b0; do
  ui_expect_log "^View textured body $body: 1 textured looks, grain offset" "$body is drawn with the pine's texture"
done
expect_offsets "$UI_LOG_FILE" "the reopen"
ui_expect_log '^TestDriver: done' 'every step of tools/ui-scripts/wood-grain-reported-reopen.mitcad-ui'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'

if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: wood grain per body on the reported design; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: wood grain per body on the reported design (pictures in $MITCAD_TEST_PICTURES)"
