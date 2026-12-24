#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The icons mitcad#3440 drew, where they are offered (mitcad#3474): a
# visual check (its name is not ui-*-test.sh, so no check picks it up by
# itself; the picture tests below run it, mitcad#5640). A design that mitcad-cli makes in
# a Git project (a plate with a length annotation, Sketch2 with a QR code
# and an inserted SVG drawing, an empty component Part) is opened in the
# Floating and the Docked layout, on the light and the dark theme (Qt's GTK
# platform theme, MITCAD_TEST_COLOR_SCHEME), and each place is saved by the
# test driver's screenshots: the main window with the open menu over it,
# and the menu or window by itself (-menu, -window):
#   <state>-toolbar-solid-insert   Solid tab, Insert group: Insert SVG
#   <state>-toolbar-manage-share   Manage tab, Share group: Web Viewer…
#   <state>-toolbar-manage-design  Manage tab, Design group: Design Properties…
#                                  (collapsed: Recompute All's icon and label)
#   <state>-family-insert-files    the families side by side (mitcad#5503,
#   <state>-family-insert-components  Floating only): Import…, Insert Mesh,
#   <state>-family-manage-design   Insert DXF, Insert SVG, Insert Points;
#                                  Insert from Library, Insert Component,
#                                  From an Open Design…, Component from
#                                  Web…, Insert Board…; the Design group's
#                                  four commands. Each icon at 16, at 24
#                                  and 30 with the thin outline and muted.
#   <state>-family-view            the pairs mitcad#5640's review compares
#   <state>-family-move-pose       (Floating only, as the families above):
#   <state>-family-help            Fit, Zoom to Scale…, Full Screen,
#                                  Toolbar Panel; Move/Copy, Pose
#                                  Component…, Replace Component… (the
#                                  component's box), Envelope; Diagnostics…,
#                                  Send Feedback…, My Reports…, MitCad on
#                                  Discord.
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
#   <state>-view-body              the view's menu on the body (selected by
#                                  its Browser row, then right-clicked in
#                                  the view): Property Sets…
#   <state>-view-annotation        an annotation's menu: Annotations…
#   <state>-browser-linked         Bracket:1's menu (a linked design shown
#                                  by its envelope) with its Link ▸ open:
#                                  Show as Envelope…, Show in Full,
#                                  Choose Linked Parts…
#   <state>-browser-mesh           the imported mesh body's menu (a body of
#                                  a base feature): Find Repeated Parts
#   <state>-window-annotations     the Annotations window, Offset1's row
#                                  selected (only -window: see below)
#   <state>-window-property-sets   the Property Sets window, a Computed
#                                  row selected (only -window)
#   <state>-sketch                 Sketch2 edited: the step list (QR Code,
#                                  Insert SVG) and the Sketch Palette
#                                  scrolled to its Create part (QR Code
#                                  counted as often started)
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
# What each picture shows (mitcad#5577): a submenu's pictures show it
# beside the menus it was opened from (the test driver draws every open
# menu); each part starts with nothing selected, and each menu of the
# Browser and the view is closed with the selection its right-click made
# cleared, so no selection card of an earlier place shows; Autoselect is
# not offered (Preferences › Sketch › Show Autoselect after sketching off
# in the settings each start begins with: Sketch2, unused, would have it
# offered over every picture). The Browser's and the view's menus are
# taken in a window as tall as the screen (1280 x 1200), so that the
# whole-window pictures hold the whole menu; the Start page is saved as
# its window, not as the screen.
#
# What each picture shows (mitcad#5606): every toolbar group's menu and
# every menu of the Browser and the view is pictured with its first
# command row highlighted (the Down key in the open menu, which highlights
# a row as the pointer over it does), so that the highlighted row's colour
# and shape can be judged; the main menus show the row their submenu was
# opened from highlighted. The Solid tab's Insert menu is taken in a window
# as wide as the screen (1600 x 800), so that the whole-window picture
# holds the menu (at 1280 its right border fell outside the window in
# Floating). The Annotations and Property Sets windows are pictured with a
# row selected, so that the selected row's band can be judged, and only by
# themselves (-window): a whole-window picture shows only the main window,
# not the window over it, so none is taken. The design links Bracket, a
# design of the project, shown by its envelope, and has a mesh imported
# from an STL file, so that the linked component's and the base feature
# body's entries are offered.
#
# Taken by the checks (mitcad#5640): the UI tests
# tools/ui-icon-review-pictures-<state>-test.sh run this script for one
# state each, with a folder in the test's log folder as <dir>
# (tools/ui-icon-review-pictures-lib.sh), and check that the run took every
# picture named above. With states after <dir> only those are taken (in
# the order given); without, all four.
#
# Runs headless on Xvfb (see ui-test-lib.sh), a screen of 1600 x 1200 (the
# window starts at 1280 x 800 as on any screen as large).
# Usage: tools/ui-icon-review-look.sh <dir> [<state>...]

export UI_SCREEN_HEIGHT=${UI_SCREEN_HEIGHT:-1200}
source "$(dirname "$0")/ui-test-lib.sh"

DIR=${1:?usage: tools/ui-icon-review-look.sh <dir>}
mkdir -p "$DIR/scripts" "$DIR/work"
DIR=$(cd "$DIR" && pwd)
WORK=$DIR/work
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$WORK"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The palettes of Qt's GTK platform theme: the generic one has no dark
# scheme (tools/ui-theme-test.sh).
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME MITCAD_START_PAGE
trap 'ui_cleanup' EXIT
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
VIEW='{"direction": [-1, 1, -1], "up": [0, 0, 1]}'
# The project the design lives in (below), set before icons.json names it
# as its links' base (mitcad#5724: under `set -u` the run stopped there).
export MITCAD_PROJECTS_DIR=$WORK/projects
PROJECT=$MITCAD_PROJECTS_DIR/Icons
DESIGN=$PROJECT/icons.mitcad

# The SVG drawing Sketch2 inserts: one curve.
cat > "$WORK/curve.svg" << 'EOF'
<svg xmlns="http://www.w3.org/2000/svg" width="30mm" height="20mm" viewBox="0 0 30 20">
  <path d="M2 18 C8 2 22 2 28 18" fill="none" stroke="#000000" stroke-width="0.5"/>
</svg>
EOF

# The mesh the design imports (mitcad#5606): a tetrahedron beside the
# plate, one base feature with one mesh body, whose menu offers Find
# Repeated Parts.
cat > "$WORK/block.stl" << 'EOF'
solid Block
  facet normal 0 0 -1
    outer loop
      vertex 140 40 0
      vertex 140 60 0
      vertex 160 40 0
    endloop
  endfacet
  facet normal 0 -1 0
    outer loop
      vertex 140 40 0
      vertex 160 40 0
      vertex 140 40 15
    endloop
  endfacet
  facet normal -1 0 0
    outer loop
      vertex 140 40 0
      vertex 140 40 15
      vertex 140 60 0
    endloop
  endfacet
  facet normal 0.577 0.577 0.577
    outer loop
      vertex 160 40 0
      vertex 140 60 0
      vertex 140 40 15
    endloop
  endfacet
endsolid Block
EOF

# Bracket, the design the setup links (mitcad#5606): a block of its own in
# the project, linked beside the plate and shown by its envelope, so that
# its component's menu offers Show as Envelope…, Show in Full and Choose
# Linked Parts….
cat > "$WORK/bracket.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 20, "width": 20, "height": 20, "operation": "new_body"}}
]
EOF

# F1/F2: the plate (F2.b0, Body1); F3: Sketch2 with the QR code and the
# SVG drawing; Offset1: the plate's length; Part: an empty component;
# Bracket: the linked design, shown by its envelope; the imported mesh.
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
  {"cmd": "create_component", "name": "Part", "activate": false},
  {"cmd": "insert_component", "path": "Bracket.mitcad", "base": "$PROJECT",
    "transform": {"translation": [140, 0, 0]}},
  {"cmd": "set_link_envelope", "occurrence": "Bracket:1", "detail": 4, "base": "$PROJECT"},
  {"cmd": "import_file", "path": "$WORK/block.stl"}
]
EOF

# The design in a Git project, so that File › Project offers Open in
# Browser (as tools/ui-start-page-look.sh makes its projects).
printf '[user]\n\tname = Look Tester\n\temail = look@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
AUTHOR="Look Tester <look@example.invalid>"
mkdir -p "$MITCAD_PROJECTS_DIR" "$WORK/remotes"
pcli() { "$CLI" "$@" >> "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli $*"; }; }
[ -d "$WORK/remotes/icons.git" ] || git init -q --bare "$WORK/remotes/icons.git"
[ -d "$PROJECT" ] || pcli project create "$PROJECT" --author "$AUTHOR" --url "$WORK/remotes/icons.git"
# Without edit locks (mitcad#5490): every part is a start of its own,
# which the test driver ends without closing the window (TestDriver::leave),
# so the lock the first start took on the remote stayed, and every later
# start found the design open elsewhere (the Edit Lock dialog over the
# window). Also on a <dir> an earlier run left a lock in.
pcli project settings "$PROJECT" --set '{"shared": {"edit_locks": {"enabled": false}}}' --author "$AUTHOR"
# Bracket first, in the project beside the design, so that the design's
# link finds it there (and the app reads it again as the design opens).
pcli run "$WORK/bracket.json" --save "$PROJECT/Bracket.mitcad"
pcli version save "$PROJECT/Bracket.mitcad" -m "Add the linked design" --author "$AUTHOR"
pcli run "$WORK/icons.json" --save "$DESIGN"
pcli version save "$DESIGN" -m "Add the design" --author "$AUTHOR"

# settings: the settings each start begins with: QR Code and Text counted
# as often started, so that the Sketch Palette shows them; Autoselect not
# offered (mitcad#5577: Sketch2 is the newest unused sketch, and its
# Autoselect card stood over the view or in the Command panel in every
# picture).
settings() {
  mkdir -p "$XDG_CONFIG_HOME/Mitcad"
  printf '[sketchToolCounts]\nsketch.add_code=40\nsketch.text=30\n\n[sketch]\nshowAutoselectAfterSketching=false\n' \
    > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
}

FAILED=()

# run_part state part layout steps: a start in the layout with the driver
# running the steps (after the design is open, with nothing selected), its
# log kept; a failing part is noted and the run goes on.
run_part() {
  local state=$1 part=$2 layout=$3 steps=$4 script status
  script=$DIR/scripts/$state-$part.mitcad-ui
  {
    echo "# SPDX-License-Identifier: MIT"
    echo "# $state: $part (tools/ui-icon-review-look.sh)"
    echo "expect-ever 'View area' 30"
    echo "wait-idle"
    no_selection
    printf '%s\n' "$steps"
  } > "$script"
  settings
  export MITCAD_TEST_INPUT=$script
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

# hover: the open menu's first command row highlighted (mitcad#5606), as
# the pointer over it highlights it: the Down key in a menu with no row
# active makes its first row that can be chosen the active one.
hover() {
  printf "key Down\nwait-idle\n"
}

# group_menu state tab/group: the toolbar group's menu opened, its first
# row highlighted, saved, closed.
group_menu() {
  printf "mark\nclick-logged '^Ribbon %s at '\nwait-log '^Ribbon menu %s: '\n" "$2" "$2"
  hover
  shots "$1"
  printf "key Escape\nwait-idle\n"
}

# no_selection: Esc in the main window, which clears the selection, and
# nothing selected then (mitcad#5577: a place showed the selection, and its
# card, that the one before it left).
no_selection() {
  printf "key Escape\nwait-idle\nexpect-selection 0 0\n"
}

# context_menu name regex [entries]: the menu of the logged place, its
# first row highlighted, saved, closed, and what opening it selected
# cleared; with entries (a regex), the menu's entries are checked first
# (expect-popup-entries). A Browser row's menu comes from a context-menu
# event (a right click alone opens none there, mitcad#5490), which
# context-menu-logged sends, the menu kept open for the shots; the view
# opens its menu on a right click's release.
context_menu() {
  case $2 in
    '^Browser '*) printf "mark\ncontext-menu-logged '%s' keep-open\nwait-log '^Context menu: '\n" "$2" ;;
    *) printf "mark\nclick-logged '%s' right\nwait-log '^Context menu: '\n" "$2" ;;
  esac
  if [ -n "${3:-}" ]; then
    printf "expect-popup-entries '%s'\n" "$3"
  fi
  hover
  shots "$1"
  printf "key Escape\nwait-idle\n"
  no_selection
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

  # The toolbar: the Design workspace's groups. The Solid tab's Insert menu
  # in a window as wide as the screen (mitcad#5606: in Floating, at 1280
  # its right border lay outside the window and the whole-window picture
  # cut it there), the Manage tab's groups at 1280 again, as before.
  steps=$(
    echo "window-resize 1600 800"
    echo "wait-idle"
    echo "sleep 500"
    echo "show-workspace DESIGN"
    echo "click-logged '^Ribbon tab SOLID at '"
    echo "wait-idle"
    group_menu "$state-toolbar-solid-insert" SOLID/INSERT
    echo "window-resize 1280 800"
    echo "wait-idle"
    echo "sleep 500"
    echo "click-logged '^Ribbon tab MANAGE at '"
    echo "wait-idle"
    group_menu "$state-toolbar-manage-share" MANAGE/SHARE
    group_menu "$state-toolbar-manage-design" MANAGE/DESIGN
  )
  run_part "$state" toolbar "$layout" "$steps"

  # The families compared side by side (mitcad#5503), once per theme (the
  # icons are the same in both layouts): each command's icon at 16, at 24
  # and 30 with the thin outline and muted, enlarged four times.
  if [ "$layout" = floating ]; then
    steps=$(
      echo "screenshot-command-icons '$DIR/$state-family-insert-files.png'" \
        "file.import insert.mesh insert.dxf insert.svg insert.points"
      echo "screenshot-command-icons '$DIR/$state-family-insert-components.png'" \
        "insert.library_component insert.component insert.open_design insert.component_web insert.board"
      echo "screenshot-command-icons '$DIR/$state-family-manage-design.png'" \
        "manage.recompute_all manage.units file.design_properties file.optimize_design"
    )
    run_part "$state" families "$layout" "$steps"
    # The icons mitcad#5640's review compares (a part of its own, so that a
    # command missing here leaves the families above taken): Fit beside
    # Zoom to Scale… (mitcad#5625), Move/Copy beside Pose Component… and the
    # component's box beside the Envelope (mitcad#5620); the flat icons whose
    # top face is a faint tint on the dark theme (mitcad#5604): Full Screen,
    # Toolbar Panel and the Help menu's four.
    steps=$(
      echo "screenshot-command-icons '$DIR/$state-family-view.png'" \
        "view.fit view.zoom_to_scale view.full_screen view.toolbar_panel"
      echo "screenshot-command-icons '$DIR/$state-family-move-pose.png'" \
        "solid.move assemble.pose assemble.replace_component solid.envelope"
      echo "screenshot-command-icons '$DIR/$state-family-help.png'" \
        "help.diagnostics help.send_feedback help.my_reports help.discord"
    )
    run_part "$state" families-review "$layout" "$steps"
  fi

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

  # The Browser's and the view's menus, in a window as tall as the screen
  # (mitcad#5577: the component's and the body's menus reach below a
  # window of 800, and the whole-window pictures cut them there; the menu
  # opens within the screen, so within this window). The view's menu on
  # the body: the body selected by its Browser row, then right-clicked in
  # the view, where the click lands on a face of it: a right-click within
  # what is selected keeps the selection (MainWindow::showContextMenu), so
  # the menu is the body's, not its top face's.
  steps=$(
    echo "window-resize 1280 1200"
    echo "wait-idle"
    echo "sleep 500"
    context_menu "$state-browser-root" '^Browser Root at '
    context_menu "$state-browser-component" '^Browser Root/Part:1 at '
    context_menu "$state-browser-body" '^Browser Root/Bodies/Body1 at '
    context_menu "$state-browser-annotations" '^Browser Root/Annotations at '
    echo "mark"
    echo "click-logged '^Browser Root/Bodies/Body1 at '"
    echo "wait-log '^Selected: 1 body '"
    echo "wait-idle"
    printf "mark\nclick-logged '%s' right\nwait-log '^Context menu: '\nexpect-selection 1 0\n" '^Body F2[.]b0 at '
    # Not the face's menu: no Create Sketch at Face Center.
    echo "expect-popup-entries '^(?!.*Face Center)'"
    # In one column inside the screen (mitcad#5601: it wrapped Recent
    # Commands into a second column).
    echo "expect-popup-fits"
    hover
    shots "$state-view-body"
    echo "key Escape"
    echo "wait-idle"
    no_selection
    context_menu "$state-view-annotation" '^Annotation label Offset1 at '
  )
  run_part "$state" context-menus "$layout" "$steps"

  # The linked design's and the imported mesh's menus (mitcad#5606), a
  # part of their own so that a missing entry leaves the other places
  # taken; in the window as tall as the screen, as the Browser's other
  # menus. Bracket:1 is shown by its envelope: Show as Envelope…, Show in
  # Full and Choose Linked Parts… in its menu's Link ▸ (BrowserController's
  # component menu, mitcad#5640), saved with Link open; the
  # mesh is the base feature's body in Bodies beside Body1: Find Repeated
  # Parts (its body menu).
  steps=$(
    echo "window-resize 1280 1200"
    echo "wait-idle"
    echo "sleep 500"
    printf "mark\ncontext-menu-logged '%s' keep-open\nwait-log '^Context menu: '\n" '^Browser Root/Bracket:1 at '
    echo "expect-log '^Context menu Link: (?=.*Show as Envelope…)(?=.*Show in Full)(?=.*Choose Linked Parts…)'"
    echo "expect-popup-entries '[|] Link [|]'"
    # In one column inside the screen (mitcad#5640, as the body's menu).
    echo "expect-popup-fits"
    echo "popup 'Link'"
    shots "$state-browser-linked"
    printf "key Escape Escape\nwait-idle\n"
    no_selection
    context_menu "$state-browser-mesh" '^Browser Root/Bodies/(?!Body1 at )[^/]+ at ' \
      'Find Repeated Parts'
  )
  run_part "$state" links "$layout" "$steps"

  # The windows, each with a row selected (mitcad#5606), so that the
  # selected row's band can be judged: Offset1's row of the Annotations
  # window, a computed value's row of the Property Sets window (a click on
  # its value, which only selects a row that is not a print setting's).
  # Only the windows themselves: the main window's picture shows none of
  # them.
  steps=$(
    echo "mark"
    echo "command view.annotations"
    echo "focus-dialog '^Annotations\$' 10"
    echo "wait-log '^Annotations row Offset1 at ' 10"
    echo "dialog-click-logged '^Annotations row Offset1 at '"
    echo "wait-idle"
    echo "sleep 500"
    echo "screenshot-dialog '$DIR/$state-window-annotations-window.png'"
    echo "key Escape"
    echo "focus-main"
    echo "wait-idle"
    echo "mark"
    echo "context-menu-logged '^Browser Root at ' 'Property Sets…'"
    echo "focus-dialog '^Property Sets\$' 10"
    echo "wait-log '^Property sets [a-z]+ Computed/[^ ]+ value at ' 10"
    echo "dialog-click-logged '^Property sets [a-z]+ Computed/[^ ]+ value at '"
    echo "wait-idle"
    echo "sleep 500"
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
    # The Palette's Create part with QR Code in sight (mitcad#5577: the
    # Palette showed its Settings, the Create part below them out of sight).
    echo "reveal-widget paletteCreate"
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

  # The Start page, saved from the display as its window (mitcad#5577: the
  # whole screen, larger than the window, had black bands at the right and
  # below).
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
    if xwd -id "$UI_WINDOW" -silent > "$WORK/start-page.xwd" &&
      python3 "$(dirname "$0")/xwd2png.py" "$WORK/start-page.xwd" "$DIR/$state-start-page.png"; then
      echo "ok   $DIR/$state-start-page.png"
    else
      FAILED+=("$state-start-page")
    fi
  else
    FAILED+=("$state-start-page")
  fi
  cp -f "$UI_LOG" "$DIR/$state-start-page.log"
  ui_stop_app
}

# The states to take (mitcad#5640): those named after <dir>, else all
# four. The dark theme first: the owner judges an icon there first.
STATES=("${@:2}")
[ "${#STATES[@]}" -gt 0 ] || STATES=(floating-dark floating-light docked-dark docked-light)
for state in "${STATES[@]}"; do
  case $state in
    floating-dark | floating-light | docked-dark | docked-light) ;;
    *)
      echo "unknown state $state (floating-dark, floating-light, docked-dark or docked-light)" >&2
      exit 2
      ;;
  esac
done

ui_start_display
for state in "${STATES[@]}"; do
  picture "${state%-*}" "${state#*-}"
done
if [ "${#FAILED[@]}" -gt 0 ]; then
  echo "FAIL: not taken: ${FAILED[*]}"
  exit 1
fi
ui_finish "Icon review pictures in $DIR"
