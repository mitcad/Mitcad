#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Shared by the icon review's picture tests (mitcad#5640):
# tools/ui-icon-review-pictures-<state>-test.sh, one for each state of
# tools/ui-icon-review-look.sh (floating-dark, floating-light, docked-dark,
# docked-light). Source this file; it is not a script.
#
# The icon look is a visual check that no check ran, so its pictures were
# left to hand runs, and the review of mitcad#5620, #5625, #5604, #5601 and
# #5574 waited for one. Each test runs the look for its state with a folder
# of its own as the look's <dir>: MITCAD_UI_LOG_DIR/ui-icon-review-pictures-
# <state> when the check gives a log folder, else
# build/ui-icon-review-pictures-<state>. The look's design project is in the
# test's own temporary folder when it has one (TMPDIR), not with the
# pictures, which a node writes over the network (mitcad#7444); without one
# it is kept beside them for the next run. A state a test of its own, so
# that the four run side by side and each stays inside a UI test's time limit (the look starts
# MitCad twice a state, mitcad#6529, mitcad#6532: once with the design, for
# every place in it, and once on the Start page). A look review takes the
# pictures from there (look-reviews/ in the test files) and judges them
# against
# docs/ui-conventions.md.

# icon_review_pictures state: runs the look for the state and checks that
# this run took every picture the look names for it (the Floating states
# also the families side by side): each .png there, not empty and newer
# than the run's start. The look's own steps check what the review needs
# offered (the linked component's Link ▸ entries, Find Repeated Parts, the
# body's and the linked component's menus in one column inside the screen)
# and fail the run when one is missing.
icon_review_pictures() {
  local state=$1 here root pictures started name picture missing=0
  here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
  root=$(cd "$here/.." && pwd)
  if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
    pictures=$MITCAD_UI_LOG_DIR/ui-icon-review-pictures-$state
  else
    pictures=$root/build/ui-icon-review-pictures-$state
  fi
  mkdir -p "$pictures/logs"
  started=$pictures/started.stamp
  touch "$started"
  if [ -n "${TMPDIR:-}" ]; then
    ICON_REVIEW_WORK=$(mktemp -d "$TMPDIR/ui-icon-review-$state.XXXXXX") || return 1
    export ICON_REVIEW_WORK
    trap 'rm -rf -- "${ICON_REVIEW_WORK:?}"' EXIT
  fi

  # The look's own failure pictures and kept logs apart from the pictures.
  if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
    if ! MITCAD_UI_LOG_DIR=$pictures/logs bash "$here/ui-icon-review-look.sh" "$pictures" "$state"; then
      echo "FAIL tools/ui-icon-review-look.sh $state (its logs in $pictures and $pictures/logs)"
      return 1
    fi
  elif ! bash "$here/ui-icon-review-look.sh" "$pictures" "$state"; then
    echo "FAIL tools/ui-icon-review-look.sh $state (its logs in $pictures)"
    return 1
  fi

  # Each place: the main window with the open menu over it and the menu by
  # itself (-menu); the windows, the sketch, the Start page and the
  # families: one picture each.
  local names=()
  for name in toolbar-solid-insert toolbar-manage-share toolbar-manage-design toolbar-make-annotate \
    menu-file menu-file-share menu-view menu-view-camera menu-help menu-file-project \
    browser-root browser-component browser-body browser-annotations view-body view-annotation \
    browser-linked browser-mesh sketch-insert sketch-text; do
    names+=("$name" "$name-menu")
  done
  names+=(window-annotations-window window-property-sets-window sketch start-page)
  case $state in
    floating-*)
      names+=(family-insert-files family-insert-components family-manage-design
        family-view family-move-pose family-help)
      ;;
  esac
  for name in "${names[@]}"; do
    picture=$pictures/$state-$name.png
    if [ ! -s "$picture" ]; then
      echo "FAIL no picture $state-$name.png"
      missing=1
    elif [ ! "$picture" -nt "$started" ]; then
      echo "FAIL $state-$name.png is an earlier run's, not this one's"
      missing=1
    fi
  done
  [ "$missing" = 0 ] || return 1
  echo "ok   ${#names[@]} pictures of $state in $pictures"
  echo "PASS the icon review's look pictures, $state, in $pictures"
}
