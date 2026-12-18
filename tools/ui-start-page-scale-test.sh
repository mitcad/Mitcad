#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/MainWindowStart.cpp app/framework/PaintWatch.cpp
# check-all sources: app/framework/PaintWatch.hpp app/OcctViewer.cpp app/view/ViewViewport.hpp
# check-all sources: app/view/ViewportSamples.hpp app/framework/InterfaceSize.cpp
# check-all sources: tools/ui-scripts/start-page-scale.mitcad-ui tools/ui-scripts/start-page-open-fixture.mitcad-ui tools/cli
# The Start page at a display scale other than 100 % (mitcad#2975, GitHub
# mitcad/Mitcad#979: on Windows at 125 % the welcome area stayed white), as
# tools/ui-windows-start-page-scale-test.ps1 on Windows: two designs that
# mitcad-cli makes, put in the recent list by
# start-page-open-fixture.mitcad-ui, then MitCad on the Start tab with
# those settings at each scale (QT_SCALE_FACTOR) and layout:
#   - Floating at 1, at 1.25 in German (the reporter's language) and at
#     1.5;
#   - Docked at 1.25.
# The steps (start-page-scale.mitcad-ui): the page at launch, open-a's
# card, the design's view drawn, Home, a repaint of the whole window, the
# window made smaller and New Design. This test then checks:
#   - every "Start page geometry" line: the page over the whole view (at
#     its corner and at least its size: at launch, before the window is
#     laid out, the view is still small and the page keeps its own least
#     size), at the run's scale;
#   - "Paint check after the window was shown": the Start page painted and
#     presented, at the run's scale;
#   - each "Paint check after a repaint of the whole window" after the
#     driver's request (at launch, after Home, after the resize): the Start
#     page painted and presented, nothing shown left unpainted or not
#     presented, no opaque widgets over the whole window (mitcad#4349).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-page-scale-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-start-page-scale.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
for name in a b; do
  "$cli" run "$here/ui-scripts/start-page.json" --save "$work/open-$name.mitcad" || exit 1
done
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"
unset QT_SCALE_FACTOR MITCAD_USER_QT_SCALE_FACTOR
ui_start_display

run_script() {
  local name=$1 script=$2
  shift 2
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script
  ui_start_app --ui=qt --no-mcp "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name: the driver failed"; }
  UI_RUNNER=""
  grep -q '^TestDriver: FAIL' "$UI_LOG" && { cat "$UI_LOG" >&2; ui_fail "$name: a failed driver step"; exit 1; }
  ui_expect_log 'TestDriver: done' "$name: the steps"
}

REQUESTED='TestDriver: a repaint of the whole window requested'
ROUND='Paint check after a repaint of the whole window: '
SHOWN='Paint check after the window was shown: '

# round_problem line scale strict: what is wrong with a paint check line
# for the Start page at that scale (strict=1: nothing shown may be left
# unpainted or not presented); nothing when it is right.
round_problem() {
  local line=$1 scale=$2 strict=$3 presented
  if [ -z "$line" ]; then
    echo "no paint check"
    return
  fi
  [[ $line == *"(the window exposed, platform "*", scale $scale)" ]] ||
    echo "not the exposed window at scale $scale;"
  presented=""
  if [[ $line == *"painted and presented: "* ]]; then
    presented=${line#*painted and presented: }
    presented=${presented%%;*}
    presented=${presented%% (the window*}
  fi
  [[ ", $presented, " == *", Start page, "* ]] || echo "the Start page not painted and presented;"
  [[ $line != *"opaque widgets cover the whole window"* ]] || echo "opaque widgets cover the whole window;"
  if [ "$strict" = 1 ]; then
    [[ $line != *"not painted: "* ]] || echo "widgets shown and not painted;"
    [[ $line != *"painted, not presented: "* ]] || echo "widgets painted, not presented;"
  fi
}

# check_run title scale: the run's geometry and paint check lines.
check_run() {
  local title=$1 scale=$2 line problem count=0
  local geometry='^Start page geometry: (-?[0-9]+),(-?[0-9]+) ([0-9]+)x([0-9]+) over the view at (-?[0-9]+),(-?[0-9]+) ([0-9]+)x([0-9]+), window ([0-9]+)x([0-9]+), scale ([0-9.]+)$'
  while IFS= read -r line; do
    [[ $line =~ $geometry ]] || ui_fail "$title: unexpected line: $line"
    [ "${BASH_REMATCH[1]},${BASH_REMATCH[2]}" = "${BASH_REMATCH[5]},${BASH_REMATCH[6]}" ] &&
      [ "${BASH_REMATCH[3]}" -ge "${BASH_REMATCH[7]}" ] && [ "${BASH_REMATCH[4]}" -ge "${BASH_REMATCH[8]}" ] ||
      ui_fail "$title: the Start page does not cover the view: $line"
    [ "${BASH_REMATCH[11]}" = "$scale" ] || ui_fail "$title: the Start page not at scale $scale: $line"
    count=$((count + 1))
  done < <(grep '^Start page geometry: ' "$UI_LOG")
  [ "$count" -ge 2 ] || ui_fail "$title: $count Start page geometry line(s), at launch and after Home wanted"
  echo "ok   $title: the Start page over the whole view at scale $scale ($count times)"
  line=$(grep -m 1 "^$SHOWN" "$UI_LOG")
  problem=$(round_problem "$line" "$scale" 0)
  [ -z "$problem" ] || ui_fail "$title, after the window was shown: $problem ${line:-}"
  echo "ok   $title: ${line#Paint check }"
  count=0
  while IFS= read -r line; do
    problem=$(round_problem "$line" "$scale" 1)
    [ -z "$problem" ] || ui_fail "$title, a repaint of the whole window: $problem $line"
    count=$((count + 1))
    echo "ok   $title: ${line#Paint check }"
  done < <(awk -v req="$REQUESTED" -v round="$ROUND" \
    'index($0, req) == 1 { want = 1; next } want && index($0, round) == 1 { print; want = 0 }' "$UI_LOG")
  [ "$count" = 3 ] || ui_fail "$title: $count repaint round(s) after the driver's requests, 3 wanted"
}

export MITCAD_START_PAGE=0
run_script fixture start-page-open-fixture.mitcad-ui --chrome=floating --open "$work/open-a.mitcad"
# Each run starts from the fixture's settings (its recent designs), not
# from the window size the run before left.
cp "$UI_CONFIG/Mitcad/Mitcad.conf" "$work/fixture.conf" || ui_fail "the fixture's settings were not saved"
export MITCAD_START_PAGE=1

# scale_run chrome scale [arguments…]
scale_run() {
  local chrome=$1 scale=$2 title
  shift 2
  title="$chrome at scale $scale"
  cp "$work/fixture.conf" "$UI_CONFIG/Mitcad/Mitcad.conf"
  if [ "$scale" = 1 ]; then
    unset QT_SCALE_FACTOR
  else
    export QT_SCALE_FACTOR=$scale
  fi
  run_script "$title" start-page-scale.mitcad-ui --chrome="$chrome" "$@"
  ui_expect_log 'Start page chosen: open open-a.mitcad' "$title: open-a's card chosen at launch"
  check_run "$title" "$scale"
}

scale_run floating 1
scale_run floating 1.25 --language de
scale_run floating 1.5
scale_run docked 1.25
unset QT_SCALE_FACTOR
ui_finish 'UI Start page at display scales 1, 1.25 and 1.5'
