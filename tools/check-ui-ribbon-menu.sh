#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The Linux UI test library chooses a toolbar group menu's entry by its
# place in the menu as logged, a submenu counting as one row (mitcad#4010;
# the ctest repo.ui-ribbon-menu). The ribbon logs a submenu as
# "Mirror > [Plane | Line]" (menuEntries in app/framework/Ribbon.cpp), and
# ui_ribbon_menu_choose split the line on every " | ": each of the
# submenu's entries counted as a row, so every entry below the submenu got
# too many Down presses. Checked without the app: small scripts source the
# library (tools/ui-test-lib.sh) with stand-ins for xdotool (which notes its
# arguments, and on the click on a group's caption logs the menu the case
# gives, as the app would) and Xvfb, and then:
#
# - rows: ui_ribbon_menu_rows names each row once, a submenu (nested ones
#   too) by its name without its entries, a separator as "-";
# - below-submenu, below-nested: an entry below a submenu of several
#   entries is reached with one Down press per row above it and its own;
# - disabled-below-submenu, disabled-submenu: the disabled rows logged just
#   before the menu are passed over by name, a disabled submenu as one row,
#   and a disabled entry's name inside a submenu does not hide a row;
# - plain, same-name: menus without submenus, as the current callers have
#   them, are counted as before (an ellipsis matching three dots, a name
#   another command shares matching its place "Name (…)");
# - missing: an entry that is not in the menu ends the test at its step
#   without a key press.
#
# Usage: tools/check-ui-ribbon-menu.sh [DIR]
#   its scratch files in DIR, overwritten by each run (default
#   build/ui-ribbon-menu-self-test). The runs keep their failed logs in DIR's
#   kept/ (MITCAD_UI_LOG_DIR), so that none is left in /tmp.
set -u

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
WORK=${1:-$ROOT/build/ui-ribbon-menu-self-test}
mkdir -p "$WORK/bin" "$WORK/kept" || exit 2
WORK=$(cd "$WORK" && pwd)
failures=0

# Stand-ins: Xvfb is only looked for; xdotool notes each call's arguments,
# and a click logs the case's menu lines (menu.log) in the app's log.
printf '#!/bin/sh\nexit 0\n' > "$WORK/bin/Xvfb"
cat > "$WORK/bin/xdotool" << 'EOF'
#!/bin/sh
printf '%s\n' "$*" >> "$WORK/xdotool.args"
if [ "$1" = mousemove ] && [ -f "$WORK/menu.log" ]; then
  cat "$WORK/menu.log" >> "$UI_LOG"
fi
exit 0
EOF
chmod +x "$WORK/bin/Xvfb" "$WORK/bin/xdotool"

# The test script: sources the library, logs the group's caption, and
# chooses ENTRY from GROUP's menu (or, for CASE rows, prints the rows of
# MENU).
cat > "$WORK/ribbon-menu-child-test.sh" << 'EOF'
#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
source "$UI_TEST_LIB"
# The window's place on the screen (ui_start_app sets it).
X=100
Y=50
export UI_LOG
if [ "$CASE" = rows ]; then
  ui_ribbon_menu_rows "$MENU"
  exit 0
fi
printf '%s\n' "Ribbon $GROUP at 10,20" > "$UI_LOG"
ui_ribbon_menu_choose "$ENTRY" "$GROUP"
echo "went on after the step"
exit 0
EOF

fail() {
  echo "FAIL: $1"
  failures=$((failures + 1))
}

# run CASE ENTRY GROUP [MENU-LINE…]: the script's output in $WORK/out, its
# status in $status, the xdotool calls in $WORK/xdotool.args. The menu
# lines are what the app logs when the menu opens.
status=0
run() {
  local case=$1 entry=$2 group=$3
  shift 3
  : > "$WORK/xdotool.args"
  printf '%s\n' "$@" > "$WORK/menu.log"
  env PATH="$WORK/bin:$PATH" CASE="$case" ENTRY="$entry" GROUP="$group" MENU="" WORK="$WORK" \
    UI_TEST_LIB="$ROOT/tools/ui-test-lib.sh" MITCAD_UI_LOG_DIR="$WORK/kept" DISPLAY= \
    bash "$WORK/ribbon-menu-child-test.sh" > "$WORK/out" 2>&1
  status=$?
}

# expect_downs CASE N: the case clicked the caption, pressed Down N times
# and Return, and went on.
expect_downs() {
  local want
  want=$(printf '%s\n' "mousemove 110 70 click 1" "key --delay 80 --repeat $2 Down" "key --delay 50 Return")
  [ "$status" = 0 ] || fail "$1: status $status, not 0 ($(grep -m1 "^FAIL" "$WORK/out"))"
  [ "$(cat "$WORK/xdotool.args")" = "$want" ] ||
    fail "$1: xdotool called with '$(tr '\n' '|' < "$WORK/xdotool.args")', not '$(tr '\n' '|' <<< "$want")'"
  grep -qF "went on after the step" "$WORK/out" || fail "$1: the test did not go on after the choice"
}

# The rows of a logged menu.
: > "$WORK/xdotool.args"
env PATH="$WORK/bin:$PATH" CASE=rows ENTRY="" GROUP="" WORK="$WORK" \
  MENU="Press Pull | Mirror > [Plane | Line | Point] | - | Pattern > [Rectangular | Along > [Path | Curve] | Circular] | Fillet… | Shell" \
  UI_TEST_LIB="$ROOT/tools/ui-test-lib.sh" MITCAD_UI_LOG_DIR="$WORK/kept" DISPLAY= \
  bash "$WORK/ribbon-menu-child-test.sh" > "$WORK/out" 2>&1
status=$?
want=$(printf '%s\n' "Press Pull" "Mirror" "-" "Pattern" "Fillet…" "Shell")
[ "$status" = 0 ] || fail "rows: status $status, not 0"
[ "$(cat "$WORK/out")" = "$want" ] ||
  fail "rows: '$(tr '\n' '|' < "$WORK/out")', not '$(tr '\n' '|' <<< "$want")'"

# An entry below a submenu of three entries: Press Pull, Mirror, Fillet
# (splitting on every " | " counted five rows).
run below-submenu Fillet SOLID/MODIFY \
  "Ribbon menu SOLID/MODIFY: Press Pull | Mirror > [Plane | Line | Point] | - | Fillet | Shell"
expect_downs below-submenu 3
# Below a submenu with a submenu of its own: A, Pattern, Shell.
run below-nested Shell SOLID/MODIFY \
  "Ribbon menu SOLID/MODIFY: A | Pattern > [Rectangular | Along > [Path | Curve] | Circular] | - | Shell"
expect_downs below-nested 3
# A disabled row below the submenu is passed over; the disabled list names
# rows only, so "Line" (an entry of the submenu too) is the row Line: Press
# Pull, Mirror, (Line), Fillet.
run disabled-below-submenu Fillet SOLID/MODIFY \
  "Ribbon menu disabled SOLID/MODIFY: Line" \
  "Ribbon menu SOLID/MODIFY: Press Pull | Mirror > [Plane | Line] | Line | Fillet"
expect_downs disabled-below-submenu 3
# A disabled submenu is one row passed over: Press Pull, (Mirror), Fillet.
run disabled-submenu Fillet SOLID/MODIFY \
  "Ribbon menu disabled SOLID/MODIFY: Mirror" \
  "Ribbon menu SOLID/MODIFY: Press Pull | Mirror > [Plane | Line | Point] | Fillet"
expect_downs disabled-submenu 2
# The current callers' menus, without submenus: an ellipsis and three dots
# match; a name another command shares has its place after it.
run plain "Add Revision…" DRAWING/SHEET \
  "Ribbon menu DRAWING/SHEET: Sheet... | - | Add Revision..."
expect_downs plain 2
run same-name "Bill of Materials" DRAWING/TABLES \
  "Ribbon menu DRAWING/TABLES: Hole Table | Bill of Materials (Drawing)"
expect_downs same-name 2
# Not in the menu: the test ends at its step, no key pressed.
run missing Extrude SOLID/MODIFY \
  "Ribbon menu SOLID/MODIFY: Press Pull | Mirror > [Extrude | Line] | Fillet"
[ "$status" = 1 ] || fail "missing: status $status, not 1"
grep -qF "FAIL: Extrude is not in the SOLID/MODIFY menu" "$WORK/out" || fail "missing: no FAIL line naming the entry"
! grep -qF "went on after the step" "$WORK/out" || fail "missing: the test went on after the failed step"
! grep -q "^key " "$WORK/xdotool.args" || fail "missing: a key was pressed ($(tr '\n' '|' < "$WORK/xdotool.args"))"

if [ "$failures" != 0 ]; then
  echo "$failures check(s) failed; the last case's output:"
  cat "$WORK/out"
  exit 1
fi
echo "ok   a toolbar group menu's entry is chosen by its row, a submenu counting as one"
