#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/PointerNotice.cpp app/framework/PointerNotice.hpp app/MainWindowPointerNotice.cpp
# check-all sources: app/framework/MessageBand.cpp app/framework/MessageLog.cpp app/browser/BrowserController.cpp
# check-all sources: app/view/ViewController.cpp app/MainWindow.cpp app/browser/BrowserPanel.cpp
# check-all sources: tools/ui-scripts/pointer-warnings.mitcad-ui tools/ui-scripts/pointer-warnings.json tools/cli
# Warnings at the pointer (mitcad#4510, GitHub mitcad/Mitcad#1576) through
# the real UI, in the Floating and the Docked layout, with the shared input
# script tools/ui-scripts/pointer-warnings.mitcad-ui on a design mitcad-cli
# makes (tools/ui-scripts/pointer-warnings.json):
#   - Warnings at cursor off: Rename from a Browser row is refused in the
#     band and the status line only, and no menu offers Show Warning
#     History;
#   - on: Rename from the timeline item with Fillet's panel open and from the
#     Browser row with a sketch open (Floating shows a sketch's item list in
#     the timeline's place) is refused
#     beside the pointer (Auto, then Close) for the time set, no rename
#     editor opens, the band keeps the error;
#   - the slow second click on the Browser row's name with the sketch open
#     (mitcad#5426) is refused as the menu's Rename, once, off in the band
#     only, on beside the pointer;
#   - Show Warning History at the click lists the refusal, a click elsewhere
#     closes it; View › Message History still lists every level.
# Here each notice's place is checked: entirely clear of the pointer, with
# Auto also of the protected region around the row or item, and near the
# pointer (within 120 px of it).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pointer-warnings-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-pointer-warnings.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/pointer-warnings.mitcad-ui
"$cli" run "$here/ui-scripts/pointer-warnings.json" --save "$work/pointer-warnings.mitcad" || exit 1

# check_places layout: every notice of the run clear of the pointer's box
# (as pointerCursorBox makes it), of the protected region logged before it
# (Auto), and within 120 px of the pointer.
check_places() {
  local layout=$1 out
  out=$(awk -v layout="$layout" '
    function overlap(ax, ay, aw, ah, bx, by, bw, bh) {
      return ax < bx + bw && bx < ax + aw && ay < by + bh && by < ay + ah
    }
    /^Pointer notice place: protected / {
      split($5, p, ","); split($6, s, "x"); zx = p[1]; zy = p[2]; zw = s[1]; zh = s[2]; zone = 1; next
    }
    /^Pointer notice: (warning|error) .* at -?[0-9]+,-?[0-9]+ [0-9]+x[0-9]+ near / {
      n = split($0, w, " ")
      for (i = 1; i <= n; ++i) if (w[i] == "near") k = i
      split(w[k - 2], a, ","); split(w[k - 1], b, "x"); split(w[k + 1], c, ",")
      x = a[1]; y = a[2]; wd = b[1]; ht = b[2]; px = c[1]; py = c[2]
      auto = ($0 ~ /[(]auto, /)
      ++count
      if (overlap(x, y, wd, ht, px - 12, py - 12, 36, 40)) { print "covers the pointer: " $0; bad = 1 }
      if (auto && (!zone || overlap(x, y, wd, ht, zx, zy, zw, zh))) { print "covers the protected region: " $0; bad = 1 }
      dx = (px < x) ? x - px : ((px > x + wd - 1) ? px - (x + wd - 1) : 0)
      dy = (py < y) ? y - py : ((py > y + ht - 1) ? py - (y + ht - 1) : 0)
      if (dx > 120 || dy > 120) { print "far from the pointer: " $0; bad = 1 }
      zone = 0
    }
    END { if (count < 3) { print "only " count + 0 " notices at the pointer"; bad = 1 } exit bad }
  ' "$UI_LOG") || { ui_fail "$layout: $out"; return 1; }
  echo "ok   $layout: each notice beside the pointer, clear of it and of the row or item"
}

ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "=== $chrome"
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/pointer-warnings.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: pointer warnings driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Status error: Finish the command or the sketch first.' "$chrome: Rename refused while the sketch is open"
  ui_expect_log 'Browser slow click rename of Root/Bodies/Body1 refused: Finish the command or the sketch first.' \
    "$chrome: the slow second click refused while the sketch is open (mitcad#5426)"
  # Each refusal said once: the five menu Renames' and each slow click's.
  refusals=$(grep -cE '^Status error: Finish the command or the sketch first[.]$' "$UI_LOG")
  slow=$(grep -cE '^Browser slow click rename of .* refused: ' "$UI_LOG")
  if [ "$refusals" = $((5 + slow)) ] && [ "$slow" -ge 2 ]; then
    echo "ok   $chrome: $refusals refusals in the band, $slow of them the slow clicks', each once"
  else
    ui_fail "$chrome: $refusals refusals in the band for 5 menu Renames and $slow slow clicks"
  fi
  ui_expect_log 'Pointer notice: closed' "$chrome: the notice closed after its time"
  ui_expect_log 'Warning history row 1: error Finish the command or the sketch first.' \
    "$chrome: the warning history lists the refusal first"
  ui_expect_log 'Warning history: closed' "$chrome: a click elsewhere closed the warning history"
  check_places "$chrome" || exit 1
  ui_expect_log 'TestDriver: done' "$chrome: warnings at the pointer"
done
ui_finish 'UI Warnings at the pointer'
