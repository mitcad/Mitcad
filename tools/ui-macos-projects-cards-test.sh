#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/projects app/framework/GlassCard app/framework/FloatingLayout app/framework/TestDriver app/framework/Ribbon
# Actual native tool-window bounds as well as requested slots (mitcad#681).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 2 ] && [ "$#" -ne 3 ] && [ "$#" -ne 7 ]; then
  echo "usage: $0 <app> <cli> [output directory [project count chrome scale appearance]]" >&2
  exit 2
fi
project_counts='0 1 24'
chrome_styles='floating docked'
scale_factors='1 2'
case_scheme=''
if [ "$#" = 7 ]; then
  case $4 in 0|1|24) project_counts=$4 ;; *) echo 'invalid project count' >&2; exit 2 ;; esac
  case $5 in floating|docked) chrome_styles=$5 ;; *) echo 'invalid chrome' >&2; exit 2 ;; esac
  case $6 in 1|2) scale_factors=$6 ;; *) echo 'invalid scale' >&2; exit 2 ;; esac
  case $7 in light|dark) case_scheme=$7 ;; *) echo 'invalid appearance' >&2; exit 2 ;; esac
  if [ "$4" != 1 ] && [ "$case_scheme" = dark ]; then
    echo 'the dark layout variants use one project' >&2
    exit 2
  fi
fi
cli=$2
ui_init "$1" "${3:-ui-macos-projects-cards}"
export MITCAD_LIBRARIES_DIR=$UI_ROOT/library-cache
sed '/^collapse-card /d' "$here/ui-scripts/macos-projects-cards.mitcad-ui" > "$UI_OUT/docked.mitcad-ui"
cat >> "$UI_OUT/docked.mitcad-ui" <<'DRIVER'
# A VM's 2x workspace can leave just 394 logical points for the window's
# frame. Exercise that allowance in this process, including the real native
# titlebar margins, without changing the physical display resolution. The
# Docked layout of the shared Qt UI has the Floating layout's top bar and
# toolbar panel above its docks (mitcad#2082), as on Windows and Linux,
# higher than the old Docked toolbar: the frame is 394 points high, or the
# window's own minimum where the top bar and the docks cannot be that short
# (`least`, mitcad#1590).
fit-main-frame 916 394 least
expect-main-frame 916 394 least
expect-ribbon-labels Start Solid Surface Mesh 'Sheet Parts' Assembly Build Static Modal Buckling Thermal 'Thermal Stress' Nonlinear Fatigue 'Drop Test' Vibration Topology 'Print Strength' Aircraft Propeller 'Wind Turbine' Fan Pump 'External Flow' '3D Print' Laser Saw CNC Manage
expect-projects-layout ${MITCAD_TEST_PROJECT_COUNT}
focus-widget projectsTree
key Home Right
expect-projects-layout ${MITCAD_TEST_PROJECT_COUNT}
key End
expect-projects-layout ${MITCAD_TEST_PROJECT_COUNT}
expect-ribbon-labels Start Solid Surface Mesh 'Sheet Parts' Assembly Build Static Modal Buckling Thermal 'Thermal Stress' Nonlinear Fatigue 'Drop Test' Vibration Topology 'Print Strength' Aircraft Propeller 'Wind Turbine' Fan Pump 'External Flow' '3D Print' Laser Saw CNC Manage
screenshot ${MITCAD_TEST_SHOTS}/short-frame.png
# Below the width of all group captions: the toolbar panel puts the groups
# that do not fit even collapsed into its page's » menu (it has no Classic
# scroll arrows); every caption in sight whole, with its group's menu.
fit-main-frame 500 394 least
expect-main-frame 500 394 least
expect-ribbon-labels Start Solid Surface Mesh 'Sheet Parts' Assembly Build Static Modal Buckling Thermal 'Thermal Stress' Nonlinear Fatigue 'Drop Test' Vibration Topology 'Print Strength' Aircraft Propeller 'Wind Turbine' Fan Pump 'External Flow' '3D Print' Laser Saw CNC Manage
screenshot ${MITCAD_TEST_SHOTS}/ribbon-overflow.png
DRIVER
for chrome in floating docked; do
  template=$here/ui-scripts/macos-projects-cards.mitcad-ui
  [ "$chrome" = docked ] && template=$UI_OUT/docked.mitcad-ui
  { echo 'command view.projects'; cat "$template"; } > "$UI_OUT/empty-$chrome.mitcad-ui"
done
for count in $project_counts; do
  if [ "$count" != 0 ]; then
    start=1
    # The full matrix keeps Project-01 from its one-project phase. An
    # independent 24-project case must create that same Cloud/lock fixture.
    if [ "$count" = 24 ] && [ -d "$MITCAD_PROJECTS_DIR/Project-01" ]; then start=2; fi
    for ((i=start; i<=count; i++)); do
      folder=$(printf '%s/Project-%02d' "$MITCAD_PROJECTS_DIR" "$i")
      if [ "$i" = 1 ]; then
        # A local bare repository stands in for the Cloud: no network.
        git init -q --bare "$UI_ROOT/remote.git"
        "$cli" project create "$folder" --author 'UI Tester <ui@example.invalid>' --design base.mitcad \
          --url "$UI_ROOT/remote.git" >> "$UI_OUT/setup.log" 2>&1 || exit 1
        "$cli" project settings "$folder" --set '{"local":{"name":"Project-01"}}' \
          >> "$UI_OUT/setup.log" 2>&1 || exit 1
        "$cli" lock take "$folder/base.mitcad" --author 'UI Tester <ui@example.invalid>' \
          >> "$UI_OUT/setup.log" 2>&1 || exit 1
        "$cli" lock status "$folder" >> "$UI_OUT/setup.log" 2>&1 || exit 1
      else
        "$cli" project create "$folder" --author 'UI Tester <ui@example.invalid>' --design base.mitcad \
          >> "$UI_OUT/setup.log" 2>&1 || exit 1
      fi
      "$cli" project mkdir "$folder" parts >> "$UI_OUT/setup.log" 2>&1 || exit 1
      "$cli" project new-design "$folder" parts/bracket.mitcad >> "$UI_OUT/setup.log" 2>&1 || exit 1
    done
  fi
  # The panel lists the open projects only (mitcad#2469): the first
  # project's bracket opens at the start (its base holds the command line's
  # lock), each other project's in a tab of its own, and the steps go on in
  # the last one's tab.
  open_first=()
  opens=$UI_OUT/open-$count.mitcad-ui
  : > "$opens"
  if [ "$count" != 0 ]; then
    open_first=(--open "$MITCAD_PROJECTS_DIR/Project-01/parts/bracket.mitcad")
    for ((i=2; i<=count; i++)); do
      design=$(printf '%s/Project-%02d/parts/bracket.mitcad' "$MITCAD_PROJECTS_DIR" "$i")
      printf "open-file '%s'\nwait-log '^Opened .*/Project-%02d/parts/bracket[.]mitcad$' 60\n" "$design" "$i" >> "$opens"
    done
    if [ "$count" -gt 1 ]; then
      printf "focus-document-path '%s'\nwait-idle\n" "$design" >> "$opens"
    fi
  fi
  export MITCAD_TEST_PROJECT_COUNT=$count
  for chrome in $chrome_styles; do
    if [ "$chrome" = docked ]; then
      cat "$opens" "$UI_OUT/docked.mitcad-ui" > "$UI_OUT/run-$count-$chrome.mitcad-ui"
    else
      cat "$opens" "$here/ui-scripts/macos-projects-cards.mitcad-ui" > "$UI_OUT/run-$count-$chrome.mitcad-ui"
    fi
    export MITCAD_TEST_INPUT=$UI_OUT/run-$count-$chrome.mitcad-ui
    for scale in $scale_factors; do
      schemes=light
      [ "$count" = 1 ] && schemes='light dark'
      [ -z "$case_scheme" ] || schemes=$case_scheme
      for scheme in $schemes; do
        export MITCAD_SETTINGS_DIR=$UI_ROOT/settings-$count-$chrome-${scale}x-$scheme
        mkdir -p "$MITCAD_SETTINGS_DIR"
        if [ "$count" = 0 ]; then
          export MITCAD_TEST_INPUT=$UI_OUT/empty-$chrome.mitcad-ui
        else
          # Shown at the start, as for a user who turned it on (mitcad#1020:
          # hidden until then, also with projects configured), in the
          # macOS settings file mitcad.org/Mitcad.ini, for both layouts
          # (the Floating top bar has its own choice, mitcad#1990).
          mkdir -p "$MITCAD_SETTINGS_DIR/mitcad.org"
          printf '[projects]\npanel=true\npanelTopBar=true\n' > "$MITCAD_SETTINGS_DIR/mitcad.org/Mitcad.ini"
        fi
        export MITCAD_TEST_SHOTS=$UI_OUT/$count-$chrome-${scale}x-$scheme
        mkdir -p "$MITCAD_TEST_SHOTS"
        QT_SCALE_FACTOR=$scale MITCAD_TEST_COLOR_SCHEME=$scheme \
          ui_run_app "$count-$chrome-${scale}x-$scheme" --ui=qt --chrome="$chrome" --no-recovery --no-mcp \
          ${open_first[@]+"${open_first[@]}"}
        ui_expect_log 'TestDriver: done' "$count projects, $chrome, ${scale}x, $scheme: layout completed"
        ui_expect_no_log 'TestDriver: FAIL' "$count projects, $chrome, ${scale}x, $scheme: no overlap or clipping"
      done
    done
  done
done
[ "$UI_FAILURES" = 0 ] || exit 1
if [ -n "$case_scheme" ]; then
  echo "PASS: Projects and Browser slots and actual bounds, $project_counts projects, $chrome_styles, ${scale_factors}x, $case_scheme"
else
  echo "PASS: Projects and Browser slots and actual bounds, 0/1/24 projects, Floating/Docked, 1x/2x"
fi
