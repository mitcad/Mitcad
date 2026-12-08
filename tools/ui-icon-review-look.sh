#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The icons mitcad#3440 drew, where they are offered (mitcad#3474): a
# one-off visual check, not a recurring test (its name is not
# ui-*-test.sh, so no check picks it up). A design that mitcad-cli makes in
# a Git project (a plate with a length annotation, Sketch2 with a QR code
# and an inserted SVG drawing, an empty component Part) is opened in the
# Floating and the Docked layout, on the light and the dark theme (Qt's GTK
# platform theme, MITCAD_TEST_COLOR_SCHEME), and each place is saved by the
# test driver's screenshots: the main window with the open menu over it,
# and the menu or window by itself (-menu, -window):
#   <state>-toolbar-solid-insert   Solid tab, Insert group: Insert SVG
#   <state>-toolbar-manage-share   Manage tab, Share group: Web Viewer…
#   <state>-toolbar-manage-design  Manage tab, Design group: Design Properties…
#   <state>-toolbar-make-annotate  3D Print tab, Annotate group: Annotations…
#   <state>-menu-file              ☰ › File: Design Properties…
#   <state>-menu-file-project      File › Project: Open in Browser
#   <state>-menu-file-share        File › Share: Web Viewer…
#   <state>-menu-view              ☰ › View: Annotations…
#   <state>-menu-view-camera       View › Camera: Orthographic beside Perspective
#   <state>-menu-help              ☰ › Help: User Guide, Tutorials…
#   <state>-browser-root           the root's menu: Reorient Design…,
#                                  Design Policy…, Property Sets…
#   <state>-browser-component      Part:1's menu: Design Policy…, Property Sets…
#   <state>-browser-body           Body1's menu: Property Sets…
#   <state>-browser-annotations    the Annotations folder (its row) and its
#                                  menu: Annotations… beside Measure
#   <state>-view-body              the view's menu on the body: Property Sets…
#   <state>-view-annotation        an annotation's menu: Annotations…
#   <state>-window-annotations     the Annotations window
#   <state>-window-property-sets   the Property Sets window
#   <state>-sketch                 Sketch2 edited: the step list (QR Code,
#                                  Insert SVG) and the Sketch Palette (QR
#                                  Code counted as often started)
#   <state>-sketch-insert          Sketch tab, Insert group: Insert SVG
#   <state>-sketch-text            Sketch tab, Create › Text: QR Code
#   <state>-start-page             the Start page: the User Guide tile
# where <state> is <layout>-<theme> (floating-light, floating-dark,
# docked-light, docked-dark), each a .png in <dir>, with the app's log of
# each start as <state>-<part>.log and the driver's scripts in
# <dir>/scripts. A window's icon is the window manager's (the hidden display
# has none, so the window pictures show the window without its frame).
# A place that fails is reported at the end and the others are still
# taken; the run fails when any did.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-icon-review-look.sh <dir>

source "$(dirname "$0")/ui-test-lib.sh"

DIR=${1:?usage: tools/ui-icon-review-look.sh <dir>}
mkdir -p "$DIR/scripts" "$DIR/work"
DIR=$(cd "$DIR" && pwd)
WORK=$DIR/work
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The palettes of Qt's GTK platform theme: the generic one has no dark
# scheme (tools/ui-theme-test.sh).
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME MITCAD_START_PAGE
trap 'ui_cleanup' EXIT
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
VIEW='{"direction": [-1, 1, -1], "up": [0, 0, 1]}'

# The SVG drawing Sketch2 inserts: one curve.
cat > "$WORK/curve.svg" << 'EOF'
<svg xmlns="http://www.w3.org/2000/svg" width="30mm" height="20mm" viewBox="0 0 30 20">
  <path d="M2 18 C8 2 22 2 28 18" fill="none" stroke="#000000" stroke-width="0.5"/>
</svg>
EOF

# F1/F2: the plate (F2.b0, Body1); F3: Sketch2 with the QR code and the
# SVG drawing; Offset1: the plate's length; Part: an empty component.
cat > "$WORK/icons.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 120, "height": 70},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_code", "sketch": "F3", "text": "MitCad", "at": [10, 80], "module": 1},
  {"cmd": "sketch.import_svg", "sketch": "F3", "path": "$WORK/curve.svg", "at": [50, 80]},
  {"cmd": "add_annotation", "name": "Offset1", "kind": "offset", "view": $VIEW,
    "a": {"body": "F2.b0", "face": "F2:side(c4[c3,c1])"}, "b": {"body": "F2.b0", "face": "F2:side(c2[c1,c3])"}},
  {"cmd": "create_component", "name": "Part", "activate": false}
]
EOF

# The design in a Git project, so that File › Project offers Open in
# Browser (as tools/ui-start-page-look.sh makes its projects).
printf '[user]\n\tname = Look Tester\n\temail = look@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
AUTHOR="Look Tester <look@example.invalid>"
export MITCAD_PROJECTS_DIR=$WORK/projects
PROJECT=$MITCAD_PROJECTS_DIR/Icons
DESIGN=$PROJECT/icons.mitcad
mkdir -p "$MITCAD_PROJECTS_DIR" "$WORK/remotes"
pcli() { "$CLI" "$@" >> "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli $*"; }; }
[ -d "$WORK/remotes/icons.git" ] || git init -q --bare "$WORK/remotes/icons.git"
[ -d "$PROJECT" ] || pcli project create "$PROJECT" --author "$AUTHOR" --url "$WORK/remotes/icons.git"
pcli run "$WORK/icons.json" --save "$DESIGN"
pcli version save "$DESIGN" -m "Add the design" --author "$AUTHOR"

# settings: the settings each start begins with: QR Code and Text counted
# as often started, so that the Sketch Palette shows them.
settings() {
  mkdir -p "$XDG_CONFIG_HOME/Mitcad"
  printf '[sketchToolCounts]\nsketch.add_code=40\nsketch.text=30\n' > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
}

FAILED=()

# run_part state part layout steps: a start in the layout with the driver
# running the steps (after the design is open), its log kept; a failing
# part is noted and the run goes on.
run_part() {
  local state=$1 part=$2 layout=$3 steps=$4 script status
  script=$DIR/scripts/$state-$part.mitcad-ui
  {
    echo "# SPDX-License-Identifier: MIT"
    echo "# $state: $part (tools/ui-icon-review-look.sh)"
    echo "expect-ever 'View area' 30"
    echo "wait-idle"
    printf '%s\n' "$steps"
  } > "$script"
  settings
  export MITCAD_TEST_INPUT=$script MITCAD_TEST_STEP_MS=100
  echo "--- $state: $part"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome="$layout" --open "$DESIGN"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  if kill -0 "$UI_RUNNER" 2> /dev/null; then
    ui_stop_app
    status=124
  else
    wait "$UI_RUNNER"
    status=$?
  fi
  UI_RUNNER=""
  unset MITCAD_TEST_INPUT
  cp -f "$UI_LOG" "$DIR/$state-$part.log"
  if [ "$status" = 0 ]; then
    echo "ok   $state: $part"
  else
    echo "FAIL $state: $part (exit $status; $DIR/$state-$part.log)"
    grep -F "TestDriver: FAIL" "$UI_LOG" | tail -3
    FAILED+=("$state-$part")
  fi
}

# shots name: the main window with what is open over it, and the open
# menu by itself.
shots() {
  printf "sleep 500\nscreenshot '%s'\nscreenshot-popup '%s'\n" "$DIR/$1.png" "$DIR/$1-menu.png"
}

# group_menu state tab/group: the toolbar group's menu opened, saved, closed.
group_menu() {
  printf "mark\nclick-logged '^Ribbon %s at '\nwait-log '^Ribbon menu %s: '\n" "$2" "$2"
  shots "$1"
  printf "key Escape\nwait-idle\n"
}

# context_menu name regex: a right-click on the logged place, the menu
# saved, closed.
context_menu() {
  printf "mark\nclick-logged '%s' right\nwait-log '^Context menu: '\n" "$2"
  shots "$1"
  printf "key Escape\nwait-idle\n"
}

# The main menus by the ☰ button: the menu, then each submenu given
# ("File" "Share": ☰ › File, then its Share), each saved; Escape closes
# them all.
main_menu() {
  local name=$1
  shift
  printf "mark\nclick-logged '^Menu bar button at '\nwait-log '^Context menu: File'\n"
  for entry in "$@"; do
    printf "popup '%s'\n" "$entry"
  done
  shots "$name"
  printf "key Escape Escape Escape Escape\nwait-idle\n"
}

# picture layout theme: every part in the layout and theme.
picture() {
  local layout=$1 theme=$2 state=$1-$2 steps
  export MITCAD_TEST_COLOR_SCHEME=$theme

  # The toolbar: the Design workspace's groups.
  steps=$(
    echo "show-workspace DESIGN"
    echo "click-logged '^Ribbon tab SOLID at '"
    echo "wait-idle"
    group_menu "$state-toolbar-solid-insert" SOLID/INSERT
    echo "click-logged '^Ribbon tab MANAGE at '"
    echo "wait-idle"
    group_menu "$state-toolbar-manage-share" MANAGE/SHARE
    group_menu "$state-toolbar-manage-design" MANAGE/DESIGN
  )
  run_part "$state" toolbar "$layout" "$steps"

  # The Make workspace's 3D Print tab, the workspace chosen by the selector
  # in both layouts: the Docked toolbar has the workspace block too since
  # mitcad#2082 (MainWindow's setWorkspaceSelector), and its row shows
  # only the chosen workspace's tabs, so MAKE_PRINT is out of sight in
  # Design (mitcad#3732: the step waited for it there in vain).
  steps=$(
    echo "workspace MAKE"
    echo "wait-log '^Ribbon workspace: MAKE ' 10"
    echo "click-logged '^Ribbon tab MAKE_PRINT at '"
    echo "wait-idle"
    group_menu "$state-toolbar-make-annotate" MAKE_PRINT/ANNOTATE
  )
  run_part "$state" toolbar-make "$layout" "$steps"

  # The menus.
  steps=$(
    main_menu "$state-menu-file" File
    main_menu "$state-menu-file-share" File Share
    main_menu "$state-menu-view" View
    main_menu "$state-menu-view-camera" View Camera
    main_menu "$state-menu-help" Help
  )
  run_part "$state" menus "$layout" "$steps"
  # File › Project, titled by the project ("Project menu: " logged as the
  # design opens).
  steps=$(
    echo "capture project '^Project menu: (.*)\$' 30"
    main_menu "$state-menu-file-project" File '${project}'
  )
  run_part "$state" menu-project "$layout" "$steps"

  # The Browser's and the view's menus.
  steps=$(
    context_menu "$state-browser-root" '^Browser Root at '
    context_menu "$state-browser-component" '^Browser Root/Part:1 at '
    context_menu "$state-browser-body" '^Browser Root/Bodies/Body1 at '
    context_menu "$state-browser-annotations" '^Browser Root/Annotations at '
    context_menu "$state-view-body" '^Body F2[.]b0 at '
    context_menu "$state-view-annotation" '^Annotation label Offset1 at '
  )
  run_part "$state" context-menus "$layout" "$steps"

  # The windows.
  steps=$(
    echo "mark"
    echo "command view.annotations"
    echo "focus-dialog '^Annotations\$' 10"
    echo "sleep 500"
    echo "screenshot '$DIR/$state-window-annotations.png'"
    echo "screenshot-dialog '$DIR/$state-window-annotations-window.png'"
    echo "key Escape"
    echo "focus-main"
    echo "wait-idle"
    echo "mark"
    echo "click-logged '^Browser Root at ' right"
    echo "wait-log '^Context menu: '"
    echo "popup 'Property Sets…'"
    echo "focus-dialog '^Property Sets\$' 10"
    echo "sleep 500"
    echo "screenshot '$DIR/$state-window-property-sets.png'"
    echo "screenshot-dialog '$DIR/$state-window-property-sets-window.png'"
    echo "key Escape"
    echo "focus-main"
    echo "wait-idle"
  )
  run_part "$state" windows "$layout" "$steps"

  # Sketch2: its step list and the Sketch Palette, then the Sketch tab's
  # menus.
  steps=$(
    echo "mark"
    echo "dblclick-logged '^Timeline Sketch2 at '"
    echo "wait-log '^Editing sketch ' 30"
    echo "wait-log '^Sketch steps: ' 30"
    echo "wait-idle"
    echo "sleep 800"
    echo "screenshot '$DIR/$state-sketch.png'"
    group_menu "$state-sketch-insert" SKETCH/INSERT
    echo "mark"
    echo "click-logged '^Ribbon SKETCH/CREATE at '"
    echo "wait-log '^Ribbon menu SKETCH/CREATE: '"
    echo "popup Text"
    shots "$state-sketch-text"
    echo "key Escape Escape"
    echo "wait-idle"
  )
  run_part "$state" sketch "$layout" "$steps"

  # The Start page, saved from the screen.
  echo "--- $state: start-page"
  settings
  export MITCAD_START_PAGE=1
  ui_start_app --no-native-dialogs --chrome="$layout"
  unset MITCAD_START_PAGE
  for _ in $(seq 1 50); do
    grep -q "^Start page shown" "$UI_LOG" && break
    sleep 0.2
  done
  if grep -q "^Start page shown" "$UI_LOG"; then
    xdotool mousemove 5000 5000
    ui_sync
    sleep 1
    ui_capture "$DIR/$state-start-page.png"
    echo "ok   $DIR/$state-start-page.png"
  else
    FAILED+=("$state-start-page")
  fi
  cp -f "$UI_LOG" "$DIR/$state-start-page.log"
  ui_stop_app
}

ui_start_display
# The dark theme first: the owner judges an icon there first.
for layout in floating docked; do
  for theme in dark light; do
    picture "$layout" "$theme"
  done
done
if [ "${#FAILED[@]}" -gt 0 ]; then
  echo "FAIL: not taken: ${FAILED[*]}"
  exit 1
fi
ui_finish "Icon review pictures in $DIR"
