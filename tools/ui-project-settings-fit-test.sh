#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/ProjectSettings.cpp app/files/ProjectDesignPolicySection.cpp
# check-all sources: app/files/ProjectInstructionsSection.cpp app/files/CloudSection.cpp
# check-all sources: app/framework/FitToScreen.cpp app/framework/FitToScreen.hpp
# check-all sources: app/projects/MainWindowProjectsPanel.cpp app/files/MainWindowProjects.cpp
# check-all sources: app/framework/TestDriverEnvironment.cpp app/framework/TestDriverWindowFit.cpp
# check-all sources: tools/ui-scripts/project-settings-fit.mitcad-ui tools/cli
# Project Settings within the screen (mitcad#7822, cloud report #2710), the
# input script tools/ui-scripts/project-settings-fit.mitcad-ui, in the
# Floating and the Docked layout: the reported Git project on 1920 x 1080
# with a taskbar, then a screen's room of 1024 x 600 and a tall one, the
# current project's settings and those of another project's row, a Local
# project with the Git sharing fields shown, a window made low by hand and
# larger text. The window and its Close stay on the screen, every section is
# reached by scrolling and by the keyboard, and the form scrolls only where
# the screen is too low for it. tools/ui-projects-settings-test.sh tests what
# the settings do.
#
# git's configuration and HOME are the test's own; gear's remote is a bare
# repository in the test's folder (no network). Runs headless on Xvfb (see
# ui-test-lib.sh, ui-project-lib.sh).
# Usage: tools/ui-project-settings-fit-test.sh

# Room for the tall screen of the script.
export UI_SCREEN_WIDTH=1920 UI_SCREEN_HEIGHT=1600
source "$(dirname "${BASH_SOURCE[0]}")/ui-project-lib.sh"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$UI_LIB_DIR/ui-scripts/project-settings-fit.mitcad-ui

make_robot_and_gear
# Both projects open at once, each design in a tab (the Projects panel lists
# the open projects), and the panel shown at the start.
mkdir -p "$UI_CONFIG/Mitcad"
printf '[documents]\nopenInCurrentWindow=false\n[projects]\npanel=true\npanelTopBar=true\n' \
  >> "$UI_CONFIG/Mitcad/Mitcad.conf"

# wait_driver what: waits for the driver's run of the application to end.
wait_driver() {
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$1: the driver timed out"
  wait "$UI_RUNNER" || { grep 'TestDriver' "$UI_LOG" | tail -20 >&2; ui_fail "$1: the driver failed"; }
  UI_RUNNER=""
}

ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "--- Project Settings on each screen, $layout"
  UI_MARK=0 # a new log
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$layout" --open "$GEAR/gear.mitcad"
  wait_driver "$layout"
  ui_expect_log 'TestDriver: done' "$layout: on the screen, scrolled and reached by the keyboard, whole where it fits"
  # Only looked at: nothing was shared.
  [ -z "$(in_git "$ROBOT" remote)" ] || ui_fail "$layout: the Local project has a remote"
done

ui_finish 'UI Project Settings fit test'
