#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp app/framework/Command.hpp app/framework/CommandSession.cpp
# check-all sources: app/framework/CommandSession.hpp app/MainWindow.cpp app/OcctViewer.cpp app/OcctViewer.hpp
# check-all sources: core/model/src/features/hole.rs core/model/src/features/extrude_scope.rs tools/cli
# check-all sources: tools/ui-scripts/hole-rapid-points.mitcad-ui tools/ui-scripts/hole-rapid-points.json
# check-all sources: tools/ui-scripts/hole-rapid-points-reported.mitcad-ui
# Many sketch points picked quickly for one Hole (mitcad#7526, cloud report
# #2648) through the real UI: the picks show at once, without a preview
# between them, and one preview shows them all once they pause.
#   1. The input script tools/ui-scripts/hole-rapid-points.mitcad-ui on the
#      design mitcad-cli makes of tools/ui-scripts/hole-rapid-points.json:
#      points and circles over two thicknesses of a plate and over another
#      component, a pick taken out, Enter at once, the edit's Diameter,
#      Undo and Esc; in the Floating layout, and in the Docked one in this
#      test's Docked run. The saved hole has exactly the picks left.
#   2. The reported design, when the private test files have it
#      (MITCAD_MITCAD_REPORTED, cloud-2648/; never committed; its archive
#      and design found by their content ids, this part skipped without
#      them): its six circle centers
#      (tools/ui-scripts/hole-rapid-points-reported.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hole-rapid-points-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-hole-rapid-points.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/hole-rapid-points.json" --save "$work/points.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

# run_script <script> <design> <what> <layout>: the input script on the
# design, until its driver ends.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$4" --open "$2"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the rapid hole points driver timed out ($3)"
  wait "$UI_RUNNER" ||
    ui_fail "the rapid hole points driver failed ($3): $(grep -E 'TestDriver|^Hole |^Added|^Preview Hole|^Computing preview' "$UI_LOG" | tail -20)"
  UI_RUNNER=""
  ui_expect_log 'Added 5 hole(s)' "one Hole at the picks left ($3)"
  ui_expect_log 'TestDriver: done' "six quick picks, one taken out and Enter at once ($3)"
}

# saved_points <file> <sketch and points as JSON> <what>: one hole on that
# sketch, at just those points or circles, in the order they were picked.
saved_points() {
  jq -e --argjson picks "$2" '[.features[] | select(.type == "hole" and .placement.sketch == $picks.sketch)
      | .placement.points] == [$picks.points]' "$1" > /dev/null ||
    ui_fail "$3: the saved hole is not at the picks left: $(jq -c '[.features[] | select(.type == "hole") | .placement]' "$1")"
  echo "ok   $3: one Hole at exactly the picks left"
}

# run_layout <layout>: the steps on a fresh copy of the design.
run_layout() {
  local design=$work/points-$1.mitcad picks
  cp "$work/points.mitcad" "$design"
  run_script hole-rapid-points.mitcad-ui "$design" "$1" "$1"
  # The first point, then the one over the thin half, the first circle by
  # its rim, the second one's center and the point over the rail.
  picks=$(jq -c '.features[] | select(.uid == "F5") | .entities as $e
      | ($e | map(select(.type == "circle" and ((.reference // false) | not)))) as $circles
      | def at($x; $y): first($e[] | select(.type == "point" and .at == [$x, $y])) | .id;
        {sketch: "F5", points: [at(10; 10), at(60; 20), $circles[0].id, $circles[1].center, at(20; 50)]}' "$design")
  saved_points "$design" "$picks" "$1"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi

echo "--- The reported design"
archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/cloud-2648/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 4ede1515 ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-2648)"
else
  mkdir -p "$work/reported"
  (cd "$work/reported" && cmake -E tar xf "$archive") || ui_fail 'the reported archive was not unpacked'
  design=""
  while IFS= read -r candidate; do
    [ "$(content_id "$candidate")" = d3d8c6c9 ] && { design=$candidate; break; }
  done < <(find "$work/reported" -name '*.mitcad' | sort)
  [ -n "$design" ] || ui_fail 'the reported archive holds no design d3d8c6c9'
  cp "$design" "$work/reported-picked.mitcad"
  run_script hole-rapid-points-reported.mitcad-ui "$work/reported-picked.mitcad" "the reported design" floating
  previews=$(grep -c '^Preview Hole: ok' "$UI_LOG")
  [ "$previews" = 3 ] ||
    ui_fail "the reported design: $previews previews for the first pick, the five after it and the one taken out, not 3"
  echo "ok   the reported design: 3 previews for seven clicks"
  saved_points "$work/reported-picked.mitcad" '{"sketch": "F11", "points": ["p8", "p18", "p14", "p12", "p10"]}' \
    "the reported design"
fi
ui_finish 'UI Hole at many sketch points picked quickly'
