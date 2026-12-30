#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/BodyStencil.cpp app/view/BodyStencil.hpp
# check-all sources: app/view/BodyFills.hpp app/framework/TestDriverViewPixels.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: tools/ui-scripts/selected-face-tint.mitcad-ui
# check-all sources: third_party/vcpkg-ports/opencascade/7905-tkopengl-position-computed-alike-in-every-program.patch
# The selected top face of GitHub mitcad/Mitcad#2091 (mitcad#7905) evenly
# tinted at three cameras, with four samples and without multisampling, when
# the private test files have the design (MITCAD_MITCAD_REPORTED,
# github-2091/, never committed; found by its content id, the first 8 hex
# digits of its SHA-256; skipped without the folder, failed when the folder
# does not hold it). The input script tools/ui-scripts/selected-face-tint.mitcad-ui
# says what is checked, in the Floating layout (the layouts draw the view
# alike).
#
# The software renderer computes a vertex alike in every program, so it never
# showed the reported gaps: the test keeps gaps and double blending of any
# other origin out, and shows the gaps where a graphics card draws it
# (MITCAD_UI_VISIBLE=1).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-selected-face-tint-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-selected-face-tint.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/unpacked"
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/github-2091"
if [ ! -d "$reported" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/github-2091)"
  echo "PASS: UI selected face evenly tinted (skipped)"
  exit 0
fi
for candidate in "$reported"/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 7623068f ]; then
    (cd "$work/unpacked" && cmake -E tar xf "$candidate") || { ui_fail 'the reported archive was not unpacked'; exit 1; }
    break
  fi
done
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = c8d2a341 ] && { design=$candidate; break; }
done < <(find "$work/unpacked" "$reported" -name '*.mitcad' 2> /dev/null | sort)
if [ -z "$design" ]; then
  ui_fail "the test files' folder of the report holds neither the archive 7623068f nor the design c8d2a341"
  exit 1
fi
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/selected-face-tint.mitcad-ui
export MITCAD_TEST_CHROME=floating
ui_start_display
for aa in msaa4 off; do
  echo "--- $aa"
  export MITCAD_VIEWPORT_AA=$aa
  cp "$design" "$work/design-$aa.mitcad"
  ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/design-$aa.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the selected face driver timed out ($aa)"; exit 1; }
  wait "$UI_RUNNER" || {
    grep -n "TestDriver\|View fills\|View selection fills\|View body faces\|Viewport MSAA\|^Selected\|shader" "$UI_LOG" | tail -40 >&2
    ui_fail "the driver failed ($aa)"
    exit 1
  }
  UI_RUNNER=""
  if [ "$aa" = off ]; then
    ui_expect_log 'Viewport MSAA off (MITCAD_VIEWPORT_AA=off)' "the view draws without multisampling"
  else
    ui_expect_log 'Viewport MSAA 4 samples (MITCAD_VIEWPORT_AA=msaa4)' "the view draws with four samples"
  fi
  ui_expect_log 'TestDriver: done' "the selected face is evenly tinted at each camera ($aa)"
done
ui_finish "UI selected face evenly tinted"
