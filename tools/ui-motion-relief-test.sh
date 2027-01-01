#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/MotionRelief.hpp app/view/NavigationTiming.hpp
# check-all sources: app/view/FrameGpuTimer.hpp
# check-all sources: app/view/ViewNavigation.hpp app/view/BodyStencil.cpp app/view/BodyStencil.hpp tools/cli
# check-all sources: tools/ui-scripts/motion-relief.json tools/ui-scripts/motion-relief.mitcad-ui
# check-all sources: tools/ui-scripts/motion-relief-path.mitcad-ui tools/ui-motion-relief-lib.sh
# check-all alone: the frame times of its two runs are compared with each other
# Lighter frames while the camera of a large view moves (mitcad#7385, MitCad
# Cloud report 2616), on an assembly of 240 bodies, half of them instanced
# copies (tools/ui-scripts/motion-relief.json). The same orbit
# (motion-relief-path.mitcad-ui) in two runs of one machine: with every frame
# in full (MITCAD_VIEWPORT_MOTION=full) and with lighter ones (no-edges, for
# every moving frame, so that the machine's speed does not decide). The
# lighter frames take at most a third of the passes over the bodies, and less
# time. Then motion-relief.mitcad-ui: after a release, wheel bursts, a drag
# that stops, and one left for another tab, the view is drawn in full, and
# the picture is the one a fresh drawing gives: with edges, a transparent
# body, a section and a selection. When the view decides this by itself is
# the unit test navigationTimingTests'.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-motion-relief-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
# shellcheck source=tools/ui-motion-relief-lib.sh
. "$here/ui-motion-relief-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-motion-relief.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/motion-relief.json" --save "$work/design.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design"; exit 1; }
path=$here/ui-scripts/motion-relief-path.mitcad-ui
cat "$path" "$here/ui-scripts/motion-relief.mitcad-ui" > "$work/lighter.mitcad-ui"
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  motion_run "$layout-full" full "$path" 300 --chrome="$layout"
  full=$(motion_cost orbit 1)
  motion_run "$layout-lighter" no-edges "$work/lighter.mitcad-ui" 300 --chrome="$layout"
  lighter=$(motion_cost orbit 1)
  motion_compare "$layout" "$full" "$lighter" 3
  # The graphics card's time on those frames (mitcad#8168).
  grep -qE '; GPU [0-9]+\.[0-9]\)' <<< "$lighter" || ui_fail "$layout: no GPU time in: $lighter"
done
ui_finish 'UI lighter frames while the camera moves'
