# SPDX-License-Identifier: MIT
# Shared helpers for the UI tests. Source this file; it is not a script.
#
# The tests run Mitcad on a private Xvfb display, so no window appears on the
# desktop. OpenGL then uses Mesa's software renderer. Set MITCAD_UI_VISIBLE=1
# to use the current $DISPLAY instead (for example WSLg) and watch.

set -u

UI_APP=${UI_APP:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/build/dev/app/mitcad}
UI_LOG=$(mktemp /tmp/mitcad-ui.log.XXXXXX)
UI_XVFB_PID=""
UI_RUNNER=""
UI_WINDOW=""
# Settings of our own (shortcuts), so the user's do not change the tests.
UI_CONFIG=$(mktemp -d /tmp/mitcad-ui-config.XXXXXX)
export XDG_CONFIG_HOME=$UI_CONFIG
# Application data of our own: autosave's recovery folder
# ($XDG_DATA_HOME/Mitcad/Mitcad/autosave), which a test that kills the app
# leaves behind, and which neither the user's nor another test's may see.
UI_DATA=$(mktemp -d /tmp/mitcad-ui-data.XXXXXX)
export XDG_DATA_HOME=$UI_DATA
unset MITCAD_AUTOSAVE_DIR
# A cache of our own: the store of computed results
# ($XDG_CACHE_HOME/Mitcad/Mitcad/results, P7d), so that each test starts
# with an empty one. The store is off unless a test turns it on
# (MITCAD_RESULT_STORE=$UI_RESULTS): what a slow debug build stores would
# otherwise change how many features later steps compute.
UI_CACHE=$(mktemp -d /tmp/mitcad-ui-cache.XXXXXX)
export XDG_CACHE_HOME=$UI_CACHE
# Slow steps (mitcad#5740): every step over 1 s goes into
# MITCAD_TEST_SLOW_LOG, a line each, "<source><TAB><place><TAB><seconds>
# <TAB><step>": the test driver's steps (app/framework/TestDriver.hpp: its
# script and line), mitcad-cli's commands (tools/cli/main.cpp: the design
# made for the test) and this file's own time outside the driver
# (ui_slow_note: the application's start, its exit after the driver's end,
# its stop and the driver's step it stopped, and the test's own time while
# no application of it runs, ui_alone_note; the test script's line).
# ui_cleanup prints them at the test's end (ui_slow_report), from where the
# check takes them into its table and the check history
# (tools/testrun/src/slow_steps.rs). The files are in the test's settings
# folder, which ui_cleanup removes: UI_LAUNCHES counts the application's
# starts, and each start has a file into which its driver writes when it
# ends the application (UI_LEFT, MITCAD_TEST_LEFT_FILE) and one with the
# driver's step in progress (UI_STEP, MITCAD_TEST_STEP_FILE), both given to
# that start alone (ui_start_app).
export MITCAD_TEST_SLOW_LOG=$UI_CONFIG/ui-slow-steps.tsv
# A design window's title: "<document> - MitCad <version>", or a trial
# version's "<document> - MitCad Trial — <channel>" (mitcad#5973); started
# with --experimental, " Experimental" after it (mitcad#7998).
UI_TITLE_PATTERN=' - MitCad ([^ ]+|Trial — [^ ]+)( Experimental)?$'
UI_LAUNCHES=0
UI_LEFT=""
UI_STEP=""
UI_ALONE_MS=""
UI_RESULTS=$UI_CACHE/Mitcad/Mitcad/results
export MITCAD_RESULT_STORE=off
unset MITCAD_RESULT_STORE_MIN_MS
# The layout's run (mitcad#5991): the tests start the app in its own default
# layout, Floating, and a test that also has Docked passes runs them as a
# test of its own, ui-<name>-docked (tools/ui-<name>-docked-test.sh, which
# tools/ui-docked-split.py writes; in the twice-daily category of
# tools/test-categories.tsv). UI_LAYOUT_PASS is docked in a test whose name
# has the word "docked" (that twin, ui-docked-ribbon, ...), else floating;
# a value given from outside wins (UI_LAYOUT_PASS=docked runs a test's Docked
# passes under its own name). In the Docked run ui_start_app starts the app
# Docked where the test leaves the layout to the default, as all tests did
# before.
if [ -z "${UI_LAYOUT_PASS:-}" ]; then
  case -$(basename "$0" .sh)- in
  *-docked-*) UI_LAYOUT_PASS=docked ;;
  *) UI_LAYOUT_PASS=floating ;;
  esac
fi
# Git's configuration of our own (empty), so that versions saved in a
# project (P12d) never take the user's name and email: a test that records
# versions gives its author itself (tools/ui-version-test.sh).
export GIT_CONFIG_GLOBAL=$UI_CONFIG/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL
# No desktop of the caller's: run from a GNOME or KDE session, Qt would take
# that desktop's platform theme (on GNOME, Return presses the focused check
# box instead of the dialog's default button), and through the session bus
# its portal's colour scheme and file dialogs instead of the test's.
unset XDG_CURRENT_DESKTOP GNOME_DESKTOP_SESSION_ID DESKTOP_SESSION KDE_FULL_SESSION WAYLAND_DISPLAY
export DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent/mitcad-ui-test-bus
# No printers of the machine's either (mitcad#1591): Qt's QPrinter takes the
# print system's default printer, or its first one, and CUPS lists the
# network printers it finds on the local network. For one it has not used
# lately it sets up a queue first and waits for that printer to answer, up
# to a minute when it sleeps, so File › Print waited on the network. With
# no print server the tests' printer is a PDF one at once
# (MITCAD_TEST_PRINT_PDF names its file).
export CUPS_SERVER=/nonexistent/mitcad-ui-test-cups.sock
# Where faces, edges and vertices can be clicked, logged when a command's
# input takes them ("Pick face F2.b0/F2:end(...) at x,y"; ui_click_pick).
export MITCAD_LOG_PICKS=1
# The bodies' volumes before and after each change ("Body Body1 (F2.b0):
# volume a -> b mm3"; ui_expect_volume).
export MITCAD_LOG_VOLUMES=1
# The sync key (ui_sync): Pause answered with "Sync <n>" (app/framework/TestSync.hpp).
export MITCAD_TEST_SYNC=1
# What typed-in fields hold: "File dialog <title>: <text>", "Dialog field
# <title>: <text>", "Panel field <input>: <text>"
# (app/framework/TypedTextLog.hpp; ui_type_field, ui_type_in).
export MITCAD_LOG_TYPED_TEXT=1
# The app's scale (QT_SCALE_FACTOR, a whole number): with UI_SCALE=2 it runs
# at device pixel ratio 2 on a screen twice as large. The app logs places in
# logical pixels; the helpers below click at UI_SCALE times them.
UI_SCALE=${UI_SCALE:-1}
if [ "$UI_SCALE" != 1 ]; then
  export QT_SCALE_FACTOR=$UI_SCALE
fi
# The test screen's logical height (UI_SCREEN_HEIGHT, default 1000): a test
# of a tall dialog that must not scroll sets a larger one before
# ui_start_display. Its width (UI_SCREEN_WIDTH, default 1600): a test of
# two screens side by side sets twice that and splits it
# (tools/ui-orbit-screens-test.sh).
# No update checks (mitcad#9): the tests make no network requests;
# tools/ui-update-test.sh checks against a local server of its own.
export MITCAD_NO_UPDATE_CHECK=1
# The first dimension of a drawn sketch scales nothing (mitcad#860): the
# tests' sketches keep the sizes they are drawn at, as their clicks expect.
export MITCAD_SKETCH_FIRST_DIMENSION_SCALE=0
# A new sketch on a face starts empty (mitcad#2051): the tests' sketches on
# faces hold what their steps draw. A test of the face's outline sets it to
# 1 after sourcing this file.
export MITCAD_SKETCH_PROJECT_FACE=0
# Create Sketch and the Construct commands on another component's face ask
# nothing (mitcad#960): the tests' picks stay as they were. A test of the
# question sets it to 1 after sourcing this file.
export MITCAD_ASK_ACTIVATE_COMPONENT=0
# Command panels start from their defaults, not from the values given on
# an earlier OK (mitcad#1028): a step's fillet never changes where a later
# step's Fillet starts. A test of the remembered values sets it to 1 before
# ui_start_app.
export MITCAD_REMEMBER_PANEL_VALUES=0
export MITCAD_PANEL_DEFAULTS=0
# Each start opens its design as if for the first time (mitcad#6572): the
# Browser's rows and the timeline's groups are not as an earlier start of the
# test, in the other layout for one, left them, nor are the cards collapsed.
# A test of that memory sets it to 1 after sourcing this file.
export MITCAD_REMEMBER_DESIGN_FOLDS=0
# Designs outside projects get no owner file beside them (mitcad#5170): the
# tests count the files of their folders, kill MitCad and open one design in
# two. A test of the lock sets it to 1 before ui_start_app.
export MITCAD_DESIGN_LOCKS=0
# The test's CAM library starts empty: MitCad's default tool libraries
# are not copied into it.
export MITCAD_DEFAULT_TOOL_LIBRARIES=0
# MitCad starts on an empty design, not on the Start tab (mitcad#1258), as
# the tests were written for. A test of the Start page sets it to 1 before
# ui_start_app (the page then shows by its Show start page at launch).
export MITCAD_START_PAGE=0
# A new design opens in the exact isometric view with its origin hidden, as
# the tests were written for, not in the default view with the origin shown
# (mitcad#1683). A test of the new design's start sets it to 1 after
# sourcing this file.
export MITCAD_NEW_DESIGN_VIEW=0
# Quick New and the Projects panel's New Design make Hybrid designs without
# the preset question (mitcad#3547), as the tests were written for. A test
# of the question sets it to "ask" after sourcing this file.
export MITCAD_DESIGN_PRESET=hybrid
# The interface in English whatever the machine's language (mitcad#1460):
# the tests read English texts. A test of the language passes --language,
# which comes first.
export MITCAD_LANGUAGE=en
# The component picker's Standards filter starts on All, whatever country
# the machine's locale names (mitcad#7833). A test of its start names a
# region here, or unsets it and sets its own locale.
export MITCAD_STANDARDS_REGION=all
# The guard against internal identifiers in text a person sees
# (mitcad#1741, app/framework/VisibleTextGuard.hpp): at each sync the app
# reads every visible text and logs "Identifier in visible text: <widget's
# object path>: <identifier>: <text>" for a topological name, a region key
# or an internal id in one, which fails the test (ui_guard_check). The
# allow-list holds only tokens that are a test's own typed data, each with
# its reason.
export MITCAD_TEST_TEXT_GUARD="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/ui-visible-text-allow.txt"
# No browser either: an address the app would open (a report's issue form,
# mitcad#61) is logged instead ("Open URL (test, not opened): <url>").
export MITCAD_TEST_LOG_URLS=1
# This file's folder (the guard's list is beside it).
UI_LIB_DIR=${MITCAD_TEST_TEXT_GUARD%/*}
# A picture of the screen at a failure (mitcad#5742): with MITCAD_UI_LOG_DIR
# (check-all gives every UI test one), the app's test driver saves one at
# its failed step and ui_fail at the test's own failure while the app is up
# (ui_failure_picture), as ui-<name>.fail-<line>.png beside the test's log. Never of
# the caller's own desktop (MITCAD_UI_VISIBLE=1). A passing test takes none.
unset MITCAD_TEST_FAILURE_PICTURE
if [ -n "${MITCAD_UI_LOG_DIR:-}" ] && [ "${MITCAD_UI_VISIBLE:-0}" != 1 ]; then
  # ui_kept_log_name's ui-<name>, without a subshell.
  UI_FAILURE_PICTURE=${0##*/}
  UI_FAILURE_PICTURE=${UI_FAILURE_PICTURE%.sh}
  export MITCAD_TEST_FAILURE_PICTURE=$MITCAD_UI_LOG_DIR/${UI_FAILURE_PICTURE%-test}
fi
# A crash's backtrace of every thread (mitcad#5742): a test that check-all
# runs on this machine (MITCAD_UI_LOG_DIR, no tag of the test runner's)
# tags its processes (MITCAD_TEST_CORE_TAG), lets them dump core (the soft
# core limit raised to the hard one), and when it fails, the test runner
# reads each core dump with the tag into ui-<name>.crash-<n>.txt beside its
# log (ui_keep_backtraces). A test the runner starts (on a node through
# --on-node, or as a ctest) has the runner's tag, and the runner does it.
UI_CORE_TAG=""
UI_CORE_SINCE=${EPOCHSECONDS:-0}
if [ -n "${MITCAD_UI_LOG_DIR:-}" ] && [ -z "${MITCAD_TEST_CORE_TAG:-}" ]; then
  UI_CORE_TAG=${0##*/}
  UI_CORE_TAG=${UI_CORE_TAG%.sh}-$$-$UI_CORE_SINCE
  export MITCAD_TEST_CORE_TAG=$UI_CORE_TAG
  ulimit -S -c "$(ulimit -H -c)" 2> /dev/null
fi
# Where the application starts (mitcad#5782): a relative plain core_pattern
# (the cluster nodes' `core`, core_uses_pid 0) writes the dump as `core` into
# the crashed process's working folder, and the kernel writes none where that
# name is taken by a folder, as in the source tree (core/), from where
# check-all runs the UI tests. Then the application starts in a folder of the
# crash's own, UI_CORE_DIR (ui_exec_app): for a test the test runner tagged
# (on a node through --on-node), the runner's folder that it reads the dumps
# from (MITCAD_TEST_CORE_DIR); for a test this library tagged, a folder of the
# test's own, given to the runner by ui_keep_backtraces before ui_cleanup
# removes it. Elsewhere it starts where the test runs, as before.
ui_core_blocked() {
  local pattern uses_pid
  pattern=$(cat /proc/sys/kernel/core_pattern 2> /dev/null) || return 1
  uses_pid=$(cat /proc/sys/kernel/core_uses_pid 2> /dev/null) || uses_pid=0
  case $pattern in
    "" | /* | "|"* | *%* | */*) return 1 ;;
  esac
  [ "$uses_pid" = 0 ] && [ -e "$PWD/$pattern" ] && [ ! -f "$PWD/$pattern" ]
}
UI_CORE_DIR=""
if [ -n "${MITCAD_TEST_CORE_TAG:-}" ] && ui_core_blocked; then
  if [ -n "$UI_CORE_TAG" ]; then
    UI_CORE_DIR=$UI_CACHE/cores
    mkdir -p "$UI_CORE_DIR" || UI_CORE_DIR=""
  elif [ -d "${MITCAD_TEST_CORE_DIR:-}" ]; then
    UI_CORE_DIR=$MITCAD_TEST_CORE_DIR
  fi
fi
unset MITCAD_TEST_CRASH MITCAD_CRASH_DIR MITCAD_CRASH_PARENT
unset MITCAD_UPDATE_URL MITCAD_UPDATE_RELEASES_URL MITCAD_UPDATE_TEST_KEY MITCAD_UPDATE_TEST_CA MITCAD_TEST_VERSION

# The view's samples (mitcad#7583). The test display draws on a software
# renderer, where four samples a pixel are most of a frame's cost, so a test
# that reads no pixel of the 3D view draws without them
# (MITCAD_VIEWPORT_AA=off). The rule reads the test itself: it keeps the four
# samples a user gets when its name says look or picture, when it was given a
# picture or a folder to save for a person, or when its script, or a library,
# a driver script or a Python script that names, reads or compares pixels or
# is about the samples (UI_VIEW_SAMPLE_WORDS, comment lines left out).
#
# A test without the samples also draws the view at half its width and height
# (MITCAD_VIEWPORT_SCALE=0.5, mitcad#7624, mitcad#7633): in the Floating
# layout the view is as large as the window, and its frames cost by their
# pixels. The view's size, its picks and the logged places are the same. Not
# a test that saves a picture of the view, though no check reads it, makes a
# rendered view or is about the drawing itself (UI_VIEW_PICTURE_WORDS; a picture saved
# only when a file is given, on a line that asks for "$SHOT", does not
# count), nor one whose name says what the view looks like.
#
# A test that the rule reads wrongly says UI_VIEW_SAMPLES=4 (keep the
# samples), off (without them, at the view's size) or half before it sources
# this file, with its reason, as UI_VIEW_SAMPLES=${UI_VIEW_SAMPLES:-half}:
# from outside the same variable chooses for one run. A MITCAD_VIEWPORT_AA from
# outside or set later by the test decides over all of it, and so does a
# MITCAD_VIEWPORT_SCALE over the half.
# tools/check-ui-view-samples.sh --list tells what each test gets.
UI_VIEW_SAMPLE_WORDS='(capture|expect)-view-(image|pixel|point-pixel|smooth|stepped|background|point-tint|edge-contrast|line-[a-z]+|luminance|face-unstepped|color-[a-z]+|area)'
UI_VIEW_SAMPLE_WORDS+='|view-(line-width|point-size|point-footprint|image-difference)|expect-(view-origin|colors-near|screen-beside-cards|screen-shows-view)|look-picture|save-library-preview'
UI_VIEW_SAMPLE_WORDS+='|ui-image-stats|import .*zlib|(import|from) PIL|(^|[^A-Za-z_])(xwd|QImage)([^A-Za-z_]|$)|(cmp|compare|convert|identify) .*[.](png|xwd|ppm|jpg)|(^|[^A-Za-z_])(compare|convert|identify) -'
UI_VIEW_SAMPLE_WORDS+='|Viewport MSAA|viewportAntialiasing|[Aa]nti-aliasing|[Ff]our samples|MITCAD_RECORD_LOOKUPS|motion-relief'
UI_VIEW_PICTURE_WORDS='(^|[^A-Za-z_-])screenshot(-now|-view|-screen|-widget)?([^A-Za-z_-]|$)|--screenshot|ui_capture|ui_screenshot|model_render|"pictures"|picture of the view'
UI_VIEW_PICTURE_WORDS+='|[.](png|jpe?g|mp4)|[Tt]humbnail|MITCAD_RENDER_|LIBGL_|GALLIUM_|GL error|MITCAD_VIEWPORT_(MOTION|LAYER)|navigation cost|region image'

# ui_reads_view_pixels script...: whether a test of these scripts reads the
# view's pixels (above): 0 when it does, 2 when it only saves a picture of
# the view or is about its drawing (UI_VIEW_PICTURE_WORDS), else 1. A file
# name with a variable in it stands for every file it can name; one that is a
# variable alone ("$1.mitcad-ui"), for the driver scripts whose names the
# scripts write.
ui_reads_view_pixels() {
  local tools files=("$@") seen=" " next file name match text words="" named=0 none=1
  tools=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
  while [ ${#files[@]} -gt 0 ]; do
    next=()
    for file in "${files[@]}"; do
      case "$seen" in *" $file "*) continue ;; esac
      seen+="$file "
      [ -f "$file" ] || continue
      text=$(grep -vE '^[[:space:]]*#' "$file")
      grep -qE -e "$UI_VIEW_SAMPLE_WORDS" <<< "$text" && return 0
      # Without the lines that ask whether a picture's file was given.
      if [ "$none" = 1 ] && grep -vE -e '-[nz] "[$][{]?[A-Z_]*SHOTS?' <<< "$text" |
        grep -E -e "$UI_VIEW_PICTURE_WORDS" > /dev/null; then
        none=2
      fi
      words+=$text$'\n'
      while IFS= read -r name; do
        case $name in
          ui-test-lib.sh | ui-macos-*) continue ;;
          '*.mitcad-ui' | '*-*.mitcad-ui') named=1; continue ;;
          *.mitcad-ui) name=ui-scripts/$name ;;
        esac
        # The name as a pattern: unquoted on purpose. A Python script may
        # also be beside the driver scripts; a file that is not there is
        # passed over above.
        for match in "$tools"/$name "$tools"/ui-scripts/$name; do
          next+=("$match")
        done
      done < <(grep -oE '[A-Za-z0-9_.${}-]+([.]mitcad-ui|-lib[.]sh|-test[.]sh|[.]py)' <<< "$text" |
        sed -E 's/\$(\{[^}]*\}|[A-Za-z_0-9]+)/*/g; s/[${}]/*/g' | sort -u)
    done
    if [ "$named" = 1 ]; then
      # Each once: a script read already would keep the loop going.
      while IFS= read -r name; do
        match=$tools/ui-scripts/$name.mitcad-ui
        [ -f "$match" ] || continue
        case "$seen" in *" $match "*) ;; *) next+=("$match") ;; esac
      done < <(grep -oE '[a-z0-9]+(-[a-z0-9]+)*' <<< "$words" | sort -u)
    fi
    files=(${next[@]+"${next[@]}"})
  done
  return "$none"
}

# ui_view_samples script [arguments...]: 4, off (no samples) or half (no
# samples, at half the view's width and height), what a test gets.
ui_view_samples() {
  local script=$1 argument name reads=0
  shift
  if [ -n "${UI_VIEW_SAMPLES:-}" ]; then
    case $UI_VIEW_SAMPLES in
      4 | off | half) echo "$UI_VIEW_SAMPLES" ;;
      *) echo "FAIL: UI_VIEW_SAMPLES is 4, off or half, not $UI_VIEW_SAMPLES" >&2; return 1 ;;
    esac
    return 0
  fi
  name=${script##*/}
  case $name in *look* | *picture*) echo 4; return 0 ;; esac
  for argument in "$@" "${MITCAD_TEST_SHOTS:-}" "${MITCAD_TEST_PICTURES:-}"; do
    case $argument in *.png | */*) echo 4; return 0 ;; esac
  done
  ui_reads_view_pixels "$script" || reads=$?
  case $reads:$name in
    0:*) echo 4 ;;
    2:* | *render* | *appearance* | *texture* | *colour* | *color* | *highlight* | *shading*) echo off ;;
    *) echo half ;;
  esac
}
if [ -z "${MITCAD_VIEWPORT_AA:-}" ]; then
  # The outermost script is the test (a Docked twin's names the script it
  # sources, which is read with it).
  UI_SAMPLES=$(ui_view_samples "$0" "$@") || exit 2
  [ "$UI_SAMPLES" = 4 ] || export MITCAD_VIEWPORT_AA=off
  if [ "$UI_SAMPLES" = half ]; then
    export MITCAD_VIEWPORT_SCALE=${MITCAD_VIEWPORT_SCALE:-0.5}
  fi
else
  UI_SAMPLES=""
fi

for tool in xdotool Xvfb; do
  if ! command -v "$tool" > /dev/null; then
    echo "$tool is required (apt-get install xdotool xvfb x11-apps)" >&2
    exit 2
  fi
done

# ui_stop_app: stops this test's Mitcad, and only it: other tests may be
# running the same binary at the same time. Under gdb the app is gdb's child.
ui_stop_app() {
  if [ -n "$UI_RUNNER" ]; then
    # Its time (a slow step over 1 s, mitcad#5740) when it still ran, and
    # its driver's step in progress then (a test over its time), which has
    # no slow line of the driver's own.
    local stopping="" began="" place="" text=""
    if kill -0 "$UI_RUNNER" 2> /dev/null; then
      ui_now_ms
      stopping=$UI_NOW_MS
      if [ -n "${UI_STEP:-}" ] && [ -s "$UI_STEP" ]; then
        IFS=$'\t' read -r began place text < "$UI_STEP"
        : > "$UI_STEP"
        [[ $began =~ ^[0-9]+$ ]] && [ -n "$place" ] &&
          ui_slow_record TestDriver "$place" $((stopping - began)) \
            "$text (in progress when the test stopped the application)"
      fi
    fi
    pkill -P "$UI_RUNNER" 2> /dev/null
    kill "$UI_RUNNER" 2> /dev/null
    # gdb can stop the app on the first signal and then neither end it nor
    # exit: kill both when gdb has not exited in a few seconds.
    for _ in $(seq 1 50); do
      grep -qs '^State:[[:space:]]*[^Z]' "/proc/$UI_RUNNER/status" || break
      sleep 0.1
    done
    pkill -KILL -P "$UI_RUNNER" 2> /dev/null
    kill -KILL "$UI_RUNNER" 2> /dev/null
    builtin wait "$UI_RUNNER" 2> /dev/null
    [ -z "$stopping" ] || ui_slow_note "$stopping" "the application's stop (ui_stop_app)"
    ui_alone_since
  fi
  UI_RUNNER=""
}

# expect_exit description [seconds]: waits (10 s, or that long) for the app
# to end on its own, with exit code 0: a crash while quitting fails here
# (mitcad#825). The app must be a child of this shell: ui_start_app not
# called in a subshell.
expect_exit() {
  for _ in $(seq 1 $((${2:-10} * 5))); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$1: MitCad did not exit"
  if [ "${UI_GDB:-0}" = 1 ] && command -v gdb > /dev/null; then
    grep -q "exited normally" "$UI_LOG" || ui_fail "$1: abnormal exit"
  else
    wait "$UI_RUNNER" || ui_fail "$1: exit code $?"
  fi
  UI_RUNNER=""
  echo "ok   $1"
}

# ui_now_ms: UI_NOW_MS, the milliseconds since the epoch, without a
# subshell (bash's EPOCHREALTIME, whose decimal point is the locale's).
ui_now_ms() {
  local now=${EPOCHREALTIME:-}
  if [ -z "$now" ]; then
    UI_NOW_MS=$(date +%s%3N)
    # BSD date prints the milliseconds directive literally.
    case "$UI_NOW_MS" in
      *[!0-9]*)
        UI_NOW_MS=$(python3 -I -c 'from time import time_ns; print(time_ns() // 1_000_000)')
        ;;
    esac
    return 0
  fi
  now=${now//[.,]/}
  UI_NOW_MS=${now::-3}
}

# The test's own time while no application of it runs (mitcad#7439): from
# this file's start or the application's end (UI_ALONE_MS) to the next start
# (the test's designs, its display; a mitcad-cli command over 1 s in it has
# its own line too) or to the test's end (its last checks). Without it 13 s
# of a test of 22 s were in no line. What a test's seconds in the check have
# beyond all its lines and its steps under 1 s passed outside the script: on
# the way to the node and back.
# ui_alone_since: the application ended now. Not for a test of several
# instances (ui_instance), where another one may still run.
ui_alone_since() {
  [ -z "$UI_ALONE_MS" ] && [ -z "$UI_INSTANCES" ] || return 0
  ui_now_ms
  UI_ALONE_MS=$UI_NOW_MS
}
# ui_alone_note TEXT: that time ends now; a slow step when it is over 1 s.
ui_alone_note() {
  [ -z "$UI_ALONE_MS" ] || ui_slow_note "$UI_ALONE_MS" "$1"
  UI_ALONE_MS=""
}

# ui_slow_note START_MS TEXT: a slow step of this file's own (mitcad#5740),
# from START_MS (ui_now_ms) to now, when that is over 1 s: into
# MITCAD_TEST_SLOW_LOG, its place the test script's line that called into
# this file.
ui_slow_note() {
  local place="" i
  ui_now_ms
  for ((i = 1; i < ${#BASH_SOURCE[@]}; i++)); do
    if [ "${BASH_SOURCE[$i]}" != "${BASH_SOURCE[0]}" ]; then
      place="${BASH_SOURCE[$i]##*/}:${BASH_LINENO[$((i - 1))]}"
      break
    fi
  done
  ui_slow_record ui-test-lib "${place:-ui-test-lib.sh}" $((UI_NOW_MS - $1)) "$2"
}

# ui_slow_record SOURCE PLACE MILLISECONDS TEXT: a line of
# MITCAD_TEST_SLOW_LOG when the time is over 1 s (the seconds with one
# decimal, in whole numbers: no locale's decimal comma).
ui_slow_record() {
  local tenths
  [ -n "${MITCAD_TEST_SLOW_LOG:-}" ] && [ "$3" -gt 1000 ] || return 0
  tenths=$((($3 + 50) / 100))
  printf '%s\t%s\t%d.%d\t%s\n' "$1" "$2" $((tenths / 10)) $((tenths % 10)) "${4//$'\t'/ }" \
    >> "$MITCAD_TEST_SLOW_LOG"
}

# ui_slow_report: the test's slow steps (MITCAD_TEST_SLOW_LOG), a line each,
# "slow step <place> (<seconds> s, <source>): <step>", at its end
# (ui_cleanup), once: the check takes them from the test's log
# (tools/testrun/src/slow_steps.rs). The application's own log has the
# driver's lines in another form ("TestDriver: slow step …"), so a failed
# test that prints that log does not give a step twice.
ui_slow_report() {
  [ -s "${MITCAD_TEST_SLOW_LOG:-}" ] || return 0
  awk -F '\t' 'NF >= 4 {
      step = $4
      for (i = 5; i <= NF; i++) step = step " " $i
      printf "slow step %s (%s s, %s): %s\n", $2, $3, $1, step
    }' "$MITCAD_TEST_SLOW_LOG"
  : > "$MITCAD_TEST_SLOW_LOG"
}

# wait: the shell's wait (mitcad#5740). After `wait "$UI_RUNNER"` (that one
# argument: the test waits for the application whose driver ends it) it
# notes the application's exit, from the driver's end (UI_LEFT, which the
# driver writes) to now, when that is over 1 s, and a driver's step still
# in progress when the application ended without the driver (a crash).
# Every other use goes to the builtin unchanged (`wait`, `wait -n -p pid`,
# several processes), and the status is always the builtin's.
wait() {
  if [ "$#" = 1 ] && [ -n "${UI_RUNNER:-}" ] && [ "$1" = "$UI_RUNNER" ]; then
    local status left="" began="" place="" text=""
    builtin wait "$1"
    status=$?
    if [ -n "${UI_LEFT:-}" ] && [ -s "$UI_LEFT" ]; then
      read -r left < "$UI_LEFT"
      : > "$UI_LEFT"
      if [[ $left =~ ^[0-9]+$ ]]; then
        ui_slow_note "$left" "the application's exit after the driver's end"
      fi
    fi
    if [ -n "${UI_STEP:-}" ] && [ -s "$UI_STEP" ]; then
      IFS=$'\t' read -r began place text < "$UI_STEP"
      : > "$UI_STEP"
      if [[ $began =~ ^[0-9]+$ ]] && [ -n "$place" ]; then
        ui_now_ms
        ui_slow_record TestDriver "$place" $((UI_NOW_MS - began)) \
          "$text (in progress when the application ended)"
      fi
    fi
    ui_alone_since
    return "$status"
  fi
  builtin wait "$@"
}

# ui_cleanup: at the test's end (the EXIT trap below, or a test's own trap
# or cleanup function that calls it): stops the apps and Xvfb, removes the
# test's settings, data and cache folders, and the application's logs as
# ui_drop_logs says: a passed test leaves nothing in /tmp. Its first line
# reads the exit status (UI_EXIT_STATUS, which the trap function notes).
ui_cleanup() {
  local status=${UI_EXIT_STATUS:-$?}
  # A subshell's late failure (ui_fail_end) must not cut the cleanup short.
  builtin trap '' USR1
  ui_stop_app
  # The other instances of a test that runs several (ui_instance).
  local instance runner
  for instance in $UI_INSTANCES; do
    [ "$instance" = "$UI_CURRENT" ] && continue
    runner="UI_INSTANCE_${instance}_RUNNER"
    UI_RUNNER=${!runner:-}
    ui_stop_app
  done
  [ -n "$UI_XVFB_PID" ] && kill "$UI_XVFB_PID" 2> /dev/null
  ui_keep_crash_reports "$status"
  ui_keep_backtraces "$status"
  ui_alone_note "the test's own work up to its end, no application running"
  ui_slow_report
  rm -rf "$UI_CONFIG" "$UI_DATA" "$UI_CACHE"
  ui_drop_logs "$status"
}

# ui_keep_crash_reports status: a failed test's crash reports (mitcad#4881).
# The app's crash handler writes them into the test's own data folder
# (<UI_DATA>/…/crashes/crash-<time>-<pid>.crash, the import and model
# workers' there too), which ui_cleanup removes. With MITCAD_UI_LOG_DIR
# (check-all gives every UI test one) each is copied there as
# ui-<name>.crash (ui-<name>.<n>.crash for the n-th), its place printed;
# without that folder its stack is printed, as the report is gone after the
# test. A passed test's reports (a test of the crash reports) are left.
ui_keep_crash_reports() {
  [ "$1" != 0 ] || return 0
  local report name kept n=0
  name=$(basename "$0" .sh)
  name=${name%-test}
  while IFS= read -r report; do
    n=$((n + 1))
    if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
      kept=$MITCAD_UI_LOG_DIR/$name.crash
      [ "$n" = 1 ] || kept=$MITCAD_UI_LOG_DIR/$name.$n.crash
      if cp -f "$report" "$kept" 2> /dev/null; then
        echo "the crash report: $kept"
        continue
      fi
    fi
    echo "the crash report (removed with the test's data folder):"
    sed -n '/^signal: /p; /^stack:$/,/^actions:$/p' "$report" | head -n 40
  done < <(find "$UI_DATA" "$UI_CONFIG" "$UI_CACHE" -type f -name 'crash-*.crash' 2> /dev/null | sort)
}

# ui_keep_backtraces status: a failed test's crashes (mitcad#5742), when
# this library tagged its processes (UI_CORE_TAG above): the test runner
# (MITCAD_TESTRUN_BIN, a pinned pipeline's, else the build's
# core/mitcad-testrun beside the app's app/; the first one that knows
# --crash-backtraces, as a pinned or stale runner may be older) reads each
# core dump with the tag since the test began, with gdb, into
# MITCAD_UI_LOG_DIR/ui-<name>.crash-<n>.txt, and prints each one's place; it
# waits for a dump when the app's log names a crash. Nothing for a passed
# test, and nothing to do without a dump.
ui_keep_backtraces() {
  [ "$1" != 0 ] && [ -n "$UI_CORE_TAG" ] && [ -n "${MITCAD_UI_LOG_DIR:-}" ] || return 0
  local runner name out
  name=${0##*/}
  name=${name%.sh}
  for runner in "${MITCAD_TESTRUN_BIN:-}" "${UI_APP%/app/*}/core/mitcad-testrun"; do
    [ -n "$runner" ] && [ -x "$runner" ] || continue
    out=$("$runner" --crash-backtraces --tag "$UI_CORE_TAG" --since "$UI_CORE_SINCE" \
      --out "$MITCAD_UI_LOG_DIR/${name%-test}" --dir "$PWD" ${UI_CORE_DIR:+--dir "$UI_CORE_DIR"} \
      --log "$UI_LOG" 2>&1)
    case $out in
      *"unknown option --crash-backtraces"*) continue ;;
    esac
    [ -z "$out" ] || printf '%s\n' "$out"
    return 0
  done
  echo "note: no backtrace of a crash: no test runner that reads them (MITCAD_TESTRUN_BIN or the build's core/mitcad-testrun)"
}

# trap: the shell's trap, which notes the test's exit status in
# UI_EXIT_STATUS first when it sets an EXIT trap, for ui_cleanup
# (mitcad#3612). A test's own EXIT trap often runs other commands before
# ui_cleanup (`trap 'stop_server; ui_cleanup' EXIT`, a cleanup function that
# stops a server after it), which change $?; the status noted before them
# tells ui_cleanup whether the test passed. Every other use goes to the
# builtin unchanged (`trap - EXIT`, `trap -p`, signals alone), and the
# script's exit status stays what it was.
UI_EXIT_STATUS=""
trap() {
  local handler signal
  if [ "$#" -ge 2 ] && [[ $1 != -* ]] && [ -n "$1" ]; then
    handler=$1
    for signal in "${@:2}"; do
      if [ "$signal" = EXIT ] || [ "$signal" = 0 ]; then
        builtin trap "UI_EXIT_STATUS=\$?; $handler" "${@:2}"
        return
      fi
    done
  fi
  builtin trap "$@"
}
trap ui_cleanup EXIT
# A test stopped by a signal (check-all's time limit, Ctrl+C) exits with a
# failure's status, so that ui_cleanup keeps its log. A test may set its
# own traps of these signals instead (`trap 'ui_keep_log; exit 143' TERM`).
trap 'exit 143' TERM HUP
trap 'exit 130' INT
# A failure inside a subshell (a command substitution such as
# `xdotool mousemove $(ui_pick_at "face …") click 1`, a pipeline) ends the
# test too (mitcad#3688): ui_fail_end there signals the test's own shell,
# which exits with a failure's status. ui_cleanup ignores the signal.
trap 'exit 1' USR1

# Several instances of Mitcad at once (tools/ui-locks-test.sh): the helpers
# work on the current one, its process, log, window and mark (UI_RUNNER,
# UI_LOG, UI_WINDOW, X, Y, WIDTH, HEIGHT, UI_MARK). ui_instance NAME keeps
# the current instance's state and makes NAME the current one: an instance
# seen before gets its state back and its window raised and given the
# keyboard; a new one starts with a log of its own and no process, for
# ui_start_app. They share the display, the settings and the data folders.
UI_INSTANCES=""
ui_alone_since # from here to the first start
UI_CURRENT=""
# ui_app_pid: the current instance's process (gdb's child under gdb).
ui_app_pid() {
  local child
  child=$(pgrep -P "$UI_RUNNER" 2> /dev/null | head -1)
  echo "${child:-$UI_RUNNER}"
}
ui_instance() {
  local var
  if [ -n "$UI_CURRENT" ]; then
    for var in RUNNER LOG WINDOW MARK LEFT STEP; do
      local value="UI_$var"
      printf -v "UI_INSTANCE_${UI_CURRENT}_$var" '%s' "${!value:-}"
    done
    printf -v "UI_INSTANCE_${UI_CURRENT}_GEOMETRY" '%s %s %s %s' "${X:-0}" "${Y:-0}" "${WIDTH:-0}" "${HEIGHT:-0}"
  fi
  case " $UI_INSTANCES " in
  *" $1 "*)
    for var in RUNNER LOG WINDOW MARK LEFT STEP; do
      local saved="UI_INSTANCE_${1}_$var"
      printf -v "UI_$var" '%s' "${!saved:-}"
    done
    local geometry="UI_INSTANCE_${1}_GEOMETRY"
    read -r X Y WIDTH HEIGHT <<< "${!geometry}"
    ;;
  *)
    UI_INSTANCES="$UI_INSTANCES $1"
    if [ -n "$UI_CURRENT" ]; then
      UI_LOG=$(mktemp /tmp/mitcad-ui.log.XXXXXX)
    fi
    UI_RUNNER=""
    UI_WINDOW=""
    UI_MARK=0
    UI_LEFT=""
    UI_STEP=""
    ;;
  esac
  UI_CURRENT=$1
  if [ -n "$UI_WINDOW" ] && [ -n "$UI_RUNNER" ]; then
    xdotool windowraise "$UI_WINDOW" 2> /dev/null
    xdotool windowfocus --sync "$UI_WINDOW" 2> /dev/null
    ui_sync
  fi
}

# ui_lock_owner n: the PID in display n's lock file, which an X server
# creates atomically (link()) for its display number before it starts.
ui_lock_owner() { tr -dc 0-9 2> /dev/null < "/tmp/.X$1-lock"; }

# ui_plain_function_keys: makes F1 to F12 plain keys of one level on the
# test display. In newer xkeyboard-config data (2.46, for one) their key
# type maps Alt and Control to the first level explicitly, and xdotool
# (3.20160805) then presses Alt with them: "xdotool key F6" sends Alt+F6,
# which no shortcut takes. The server's keymap is read, the function keys'
# type replaced (their other levels only switch consoles) and loaded
# back; the server keeps it (-noreset). Older keymaps change nothing that
# a test notices.
ui_plain_function_keys() {
  local keymap
  keymap=$(xkbcomp -xkb "$DISPLAY" - 2> /dev/null) || return 0
  sed -E '/^ *key <FK[0-9]+> \{/,/\};/{s/type= "[^"]*"/type= "ONE_LEVEL"/;s/(symbols\[Group1\]= \[ *[A-Za-z0-9_]+),[^]]*\]/\1 ]/}' \
    <<< "$keymap" | xkbcomp -w 0 - "$DISPLAY" > /dev/null 2>&1 ||
    echo "note: the function keys' keymap was not changed"
}

ui_start_display() {
  if [ "${MITCAD_UI_VISIBLE:-0}" = 1 ]; then
    return
  fi
  # Several tests may start at once, also from different checkouts. Xvfb
  # gives up on a display number whose lock file another live X server owns,
  # so try numbers until our own server owns the lock and answers. (Xvfb
  # -displayfd does not work here: WSLg mounts /tmp/.X11-unix read-only, so
  # Xvfb serves only its abstract socket, and -displayfd then needs
  # -nolisten unix and takes :0 from WSLg.)
  # -noreset: the server stays up when its last client goes, so that a
  # test that ends the app and starts it again finds it at once.
  local display owner
  for display in $(seq 90 189); do
    owner=$(ui_lock_owner "$display")
    [ -n "$owner" ] && kill -0 "$owner" 2> /dev/null && continue
    Xvfb ":$display" -screen 0 $((${UI_SCREEN_WIDTH:-1600} * UI_SCALE))x$((${UI_SCREEN_HEIGHT:-1000} * UI_SCALE))x24 -nolisten tcp -noreset \
      > /dev/null 2>&1 &
    UI_XVFB_PID=$!
    # Up to 30 s: competing servers retry their lock every 2 s.
    for _ in $(seq 1 300); do
      kill -0 "$UI_XVFB_PID" 2> /dev/null || break # the number was taken
      if [ "$(ui_lock_owner "$display")" = "$UI_XVFB_PID" ] &&
        DISPLAY=":$display" xdotool getdisplaygeometry > /dev/null 2>&1; then
        export DISPLAY=":$display"
        # The GPU passthrough settings only work with WSLg's own display.
        unset GALLIUM_DRIVER MESA_D3D12_DEFAULT_ADAPTER_NAME
        # Mesa's software renderer by the launch's own choice: on a machine
        # with a graphics card MitCad would else start again to draw the 3D
        # view on it (mitcad#8086), and the tests' pictures and times would be
        # that card's.
        export LIBGL_ALWAYS_SOFTWARE=1
        ui_plain_function_keys
        return
      fi
      sleep 0.1
    done
    kill "$UI_XVFB_PID" 2> /dev/null
    wait "$UI_XVFB_PID" 2> /dev/null
    UI_XVFB_PID=""
  done
  echo "FAIL: Xvfb did not start" >&2
  exit 1
}

# ui_chooses_chrome [app arguments...]: whether the arguments choose the
# window's layout (--chrome=…, --chrome …).
ui_chooses_chrome() {
  local argument
  for argument in "$@"; do
    case "$argument" in
    --chrome | --chrome=*) return 0 ;;
    esac
  done
  return 1
}

# ui_layout_pass item: whether this run makes the pass of a loop over the
# layouts alone (`for layout in floating docked`, mitcad#5991): the item
# docked (any case) in the Docked run (UI_LAYOUT_PASS, above), any other item
# in the test's own run. tools/ui-docked-split.py puts
# `ui_layout_pass "$layout" || continue` at the head of such a loop's body.
ui_layout_pass() {
  case ${1,,} in
  *docked*) [ "$UI_LAYOUT_PASS" = docked ] ;;
  *) [ "$UI_LAYOUT_PASS" != docked ] ;;
  esac
}

# ui_layout_part item: whether this run makes a part of a test that has
# Docked parts (mitcad#5991): the test's own run leaves out a part whose item
# names the Docked layout (docked, "docked dark", reverse-pan-restored:docked);
# the Docked run makes every part, as the test did before, so that a Docked
# part that builds on an earlier one (presets saved, a place kept for the
# next start) still has it. tools/ui-docked-split.py wraps a test's Docked
# parts in `if ui_layout_part docked; then ... fi` and puts
# `ui_layout_part "$run" || continue` at the head of a loop whose items name
# a layout among other things.
ui_layout_part() {
  [ "$UI_LAYOUT_PASS" = docked ] && return 0
  case ${1,,} in
  *docked*) return 1 ;;
  *) return 0 ;;
  esac
}

# ui_layout_only layout why: the test is about that layout only (mitcad#5991;
# for docked, tools/ui-docked-split.py writes its twin): a run of the other layout passes
# at once, saying so. Called right after this file is sourced.
ui_layout_only() {
  [ "$UI_LAYOUT_PASS" = "$1" ] && return 0
  echo "skipped: the $1 layout only ($2); its test is $(basename "$0" -test.sh)-$1"
  exit 0
}

# ui_exec_app program [arguments...]: becomes the program, in a background
# job only (`ui_exec_app "$UI_APP" … > "$UI_LOG" 2>&1 &`, so that $! is the
# program's process): started in UI_CORE_DIR when there is one (above,
# mitcad#5782), where a crash's core dump can be written, with each argument
# that names a file or folder relative to the test's working folder made
# absolute; else where the test runs.
ui_exec_app() {
  if [ -n "$UI_CORE_DIR" ]; then
    local arg args=()
    for arg in "$@"; do
      case $arg in
        "" | /* | -*) ;;
        *) [ -e "$PWD/$arg" ] && arg=$PWD/$arg ;;
      esac
      args+=("$arg")
    done
    cd "$UI_CORE_DIR" || exit 1
    exec "${args[@]}"
  fi
  exec "$@"
}

# ui_start_app [app arguments...]: starts Mitcad, without gdb: gdb loads the
# debug build's symbols at every start, and the app's crash handler logs a
# crash's stack itself. UI_GDB=1 runs it under gdb (when available) for
# gdb's backtrace; tools/check-all.sh reruns a crashed test so.
# UI_WINDOW_WAIT is how long the window may take to appear (seconds, default 20; a large design opens first). The app
# does not offer to recover work at start-up (--no-recovery: a test that
# killed it and starts it again would get the question) unless
# UI_RECOVERY=1. The window has the app's own default layout, Floating
# (mitcad#429, mitcad#5991), unless the arguments choose a layout
# (--chrome…). In a test's Docked run (UI_LAYOUT_PASS=docked: a test named
# ui-<name>-docked) it is Docked (--chrome=docked) with the toolbar's icons
# only (ui_icons_only), as the tests had it before, unless the arguments
# choose a layout or UI_DEFAULT_CHROME=1 leaves it to the preference and the
# default.
# ui_open_in_current_window: New and Open replace the window's design, as
# they did before several designs could be open at once (Preferences >
# General > Open in the current window, mitcad#1172). For tests of that
# replacement and its questions (save, discard, locks); call it before
# ui_start_app.
ui_open_in_current_window() {
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '[documents]\nopenInCurrentWindow=true\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
}

# ui_icons_only: the toolbar's buttons without labels (Preferences >
# Display > Toolbar labels: Icons only), for a test in the Floating layout
# that clicks or counts toolbar buttons where they were laid out without
# labels: the Floating toolbar panel shows labels by default (mitcad#1990),
# which make its groups wider, and more of them fold. Call it before
# ui_start_app.
ui_icons_only() {
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '\n[appearance]\nribbonLabels=icons\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
}

ui_start_app() {
  local options=(--no-recovery) before=" " window pid
  # Never on the caller's desktop: a test that forgot ui_start_display
  # would show the window there and type its keys into whatever has focus.
  if [ -z "$UI_XVFB_PID" ] && [ "${MITCAD_UI_VISIBLE:-0}" != 1 ]; then
    echo "FAIL: ui_start_app without ui_start_display (the test's own Xvfb display)"
    exit 1
  fi
  [ "${UI_RECOVERY:-0}" = 1 ] && options=()
  if [ "$UI_LAYOUT_PASS" = docked ] && [ "${UI_DEFAULT_CHROME:-0}" != 1 ] && ! ui_chooses_chrome "$@"; then
    options+=(--chrome=docked)
    # Laid out as the tests were written: the Docked toolbar has the
    # toolbar panel's labels by default since mitcad#2082, which make its
    # groups wider and fold more of them.
    ui_icons_only
  fi
  # A driver script this start gets that reads the view's pixels and that the
  # test's text does not name (mitcad#7583): with the samples, as from here on;
  # one that saves a picture of the view, at the view's size (mitcad#7633).
  case $UI_SAMPLES in
  off | half)
    if [ -z "${UI_VIEW_SAMPLES:-}" ] && [ -n "${MITCAD_TEST_INPUT:-}" ]; then
      local reads=0
      ui_reads_view_pixels "$MITCAD_TEST_INPUT" || reads=$?
      if [ "$reads" != 1 ] && [ "$UI_SAMPLES" = half ]; then
        UI_SAMPLES=off
        unset MITCAD_VIEWPORT_SCALE
      fi
      if [ "$reads" = 0 ]; then
        UI_SAMPLES=4
        [ "${MITCAD_VIEWPORT_AA:-}" != off ] || unset MITCAD_VIEWPORT_AA
      fi
    fi
    ;;
  esac
  # The CAM panels in one long list, as the tests were written, unless the
  # test is about their tabs (UI_PANEL_TABS=1).
  # A new profile gets what the app writes into one itself (DesignSwitch.cpp:
  # Ctrl+Tab's order): with a setting in it, it would pass for an old one.
  if [ "${UI_PANEL_TABS:-0}" != 1 ]; then
    local conf=$UI_CONFIG/Mitcad/Mitcad.conf
    mkdir -p "$UI_CONFIG/Mitcad"
    [ -s "$conf" ] || printf '[documents]\ndesignSwitchOrder=recent\n' > "$conf"
    grep -q '^\[panelTabs\]' "$conf" || printf '\n[panelTabs]\non=false\n' >> "$conf"
  fi
  # Ignore windows from other instances. Xvfb can reuse a closed window's
  # XID when the next AppImage process opens, so record the PID too.
  for window in $(xdotool search --onlyvisible --name "$UI_TITLE_PATTERN" 2> /dev/null); do
    pid=$(xdotool getwindowpid "$window" 2> /dev/null) || continue
    before+="$window:$pid "
  done
  # The start's time and its files for the driver's end and its step in
  # progress (mitcad#5740): this start's own, given to it alone (not
  # exported; the driver takes them out of its environment).
  UI_LAUNCHES=$((UI_LAUNCHES + 1))
  UI_LEFT=$UI_CONFIG/ui-left.$UI_LAUNCHES
  UI_STEP=$UI_CONFIG/ui-step.$UI_LAUNCHES
  ui_alone_note "the test's own work before the application's start"
  ui_now_ms
  local launched=$UI_NOW_MS
  if [ "${UI_GDB:-0}" = 1 ] && command -v gdb > /dev/null; then
    # gdb's status is the app's (mitcad#1665): the backtrace only while the
    # app is stopped (on a signal), since a bt after a normal exit fails and
    # a batch gdb then exits non-zero although the test passed; a crash
    # still gives its backtrace and a non-zero status.
    MITCAD_TEST_LAUNCHED_MS=$launched MITCAD_TEST_LEFT_FILE=$UI_LEFT MITCAD_TEST_STEP_FILE=$UI_STEP \
      gdb -q -batch -return-child-result -ex "set debuginfod enabled off" -ex run \
      -ex "python (gdb.execute('bt') if gdb.selected_inferior().pid else None)" \
      --args "$UI_APP" "${options[@]}" "$@" > "$UI_LOG" 2>&1 &
  else
    # In UI_CORE_DIR where the system could not keep a crash's core dump
    # where the test runs (ui_exec_app, mitcad#5782). Not under gdb, which
    # takes the signal itself.
    MITCAD_TEST_LAUNCHED_MS=$launched MITCAD_TEST_LEFT_FILE=$UI_LEFT MITCAD_TEST_STEP_FILE=$UI_STEP \
      ui_exec_app "$UI_APP" "${options[@]}" "$@" > "$UI_LOG" 2>&1 &
  fi
  UI_RUNNER=$!
  # The main window is titled "<document> - MitCad <version>", "*" marking
  # changes (mitcad#1209: the version; ui_window_title leaves it out).
  UI_WINDOW=""
  for _ in $(seq 1 $((${UI_WINDOW_WAIT:-20} * 20))); do
    for window in $(xdotool search --onlyvisible --name "$UI_TITLE_PATTERN" 2> /dev/null); do
      pid=$(xdotool getwindowpid "$window" 2> /dev/null) || continue
      case "$before" in
      *" $window:$pid "*) ;;
      *)
        UI_WINDOW=$window
        break
        ;;
      esac
    done
    [ -n "$UI_WINDOW" ] && break
    sleep 0.05
  done
  if [ -z "$UI_WINDOW" ]; then
    echo "FAIL: Mitcad window did not appear"; cat "$UI_LOG"; exit 1
  fi
  ui_sync
  # Not while a progress dialog blocks the window (--set computing): Qt
  # would pass the focus on to the dialog, and has none when it closes.
  ui_wait_idle
  xdotool windowmove "$UI_WINDOW" 0 0 2> /dev/null
  xdotool windowfocus --sync "$UI_WINDOW" 2> /dev/null
  ui_sync
  eval "$(xdotool getwindowgeometry --shell "$UI_WINDOW")"
  # Without a driver, the start is this function's time; a driver notes
  # it itself, up to its first step (MITCAD_TEST_LAUNCHED_MS).
  [ -n "${MITCAD_TEST_INPUT:-}" ] ||
    ui_slow_note "$launched" "the application's start (its window shown, the application idle)"
}

# ui_sync [window]: waits until the app has handled the input sent so far
# and what it set going (a frame, a panel's layout logged, the camera at
# rest, a preview started): the Pause key, which the app answers with
# "Sync <n>" then (MITCAD_TEST_SYNC, app/framework/TestSync.hpp). The key
# goes through XTest like the input before it, so it comes after that;
# when no window of the app has the keyboard, it is not answered, and
# after a second it is sent once more straight to the main window (or the
# one given; XSendEvent, which would overtake input still queued). Up to
# UI_SYNC_WAIT seconds (default 20), noted when the app did not answer.
ui_sync() {
  local before i
  before=$(grep -c '^Sync [0-9]*$' "$UI_LOG")
  xdotool key Pause
  for i in $(seq 1 $((${UI_SYNC_WAIT:-20} * 50))); do
    [ "$(grep -c '^Sync [0-9]*$' "$UI_LOG")" -gt "$before" ] && return 0
    [ "$i" = 50 ] && xdotool key --window "${1:-$UI_WINDOW}" Pause 2> /dev/null
    # A crashed or ended app does not answer.
    [ $((i % 10)) = 0 ] && ui_crashed && return 0
    sleep 0.02
  done
  echo "note: no answer to the sync key in ${UI_SYNC_WAIT:-20} s"
}

# Screen position of a point given in percent of the window size.
ui_at() { echo $((X + WIDTH * $1 / 100)) $((Y + HEIGHT * $2 / 100)); }

ui_crashed() {
  grep -qE "SIGSEGV|SIGABRT|terminate called|Aborted|Segmentation fault" "$UI_LOG" ||
    ! kill -0 "$UI_RUNNER" 2> /dev/null
}

ui_fail() {
  ui_fail_begin
  echo "FAIL: $1"
  grep -vE "^\[(New|Thread|Detaching)|libthread_db|Using host|auto-load|debug_gdb_scripts" \
    "$UI_LOG" | tail -40
  ui_keep_log
  ui_fail_end
}

# ui_fail_begin and ui_fail_end: the first and the last step of ui_fail, and
# of a test's own ui_fail. Called inside a subshell (a command substitution:
# `xdotool mousemove $(ui_pick_at "face …") click 1`), ui_fail's exit ended
# only that subshell, and its FAIL line went into the substitution: xdotool
# took it as words ("Unknown command: pick") and the test went on as if the
# pick had worked, to fail later at an unrelated step (mitcad#3688). There
# ui_fail_begin sends the report to stderr, and ui_fail_end signals the
# test's shell (USR1, which exits with status 1) before the subshell exits.
ui_in_subshell() { [ "${BASH_SUBSHELL:-0}" -gt 0 ]; }
ui_fail_begin() {
  if ui_in_subshell; then exec >&2; fi
  ui_failure_picture
}

# ui_failure_picture: a picture of the screen at the test's failure
# (mitcad#5742; not ui_capture, a test's own picture of a step),
# taken by ui_fail_begin (every ui_fail, a test's own too) while the app is
# still up: MITCAD_TEST_FAILURE_PICTURE.fail-<line>.png (set above), <line>
# the test script's line of the call that failed, the display as `xwd -root`
# dumps it, PNG of at most about 300 kB (xwd2png.py --max-bytes makes it
# smaller to fit). None when the app has ended (a crash, its test driver's
# own end) or when its test driver took one at its failed step ("TestDriver:
# FAIL line" in the log, app/framework/TestDriver.hpp), and none without
# MITCAD_TEST_FAILURE_PICTURE. Its place is printed, as "the screen at the
# failure: <path>".
ui_failure_picture() {
  local prefix=${MITCAD_TEST_FAILURE_PICTURE:-} line=0 i picture dump
  [ -n "$prefix" ] && [ -n "$UI_RUNNER" ] && kill -0 "$UI_RUNNER" 2> /dev/null || return 0
  grep -q '^TestDriver: FAIL line' "$UI_LOG" 2> /dev/null && return 0
  # The innermost call from the test script itself (its helpers' calls are
  # in this file), not a test's own ui_fail calling ui_fail_begin. A Docked
  # run's twin sources the script (UI_PASS_OF, tools/ui-docked-split.py).
  for i in "${!BASH_SOURCE[@]}"; do
    if [ "$i" -gt 0 ] && { [ "${BASH_SOURCE[$i]}" = "$0" ] || [ "${BASH_SOURCE[$i]}" = "${UI_PASS_OF:-$0}" ]; } &&
      [ "${FUNCNAME[$((i - 1))]}" != ui_fail_begin ]; then
      line=${BASH_LINENO[$((i - 1))]}
      break
    fi
  done
  picture=$prefix.fail-$line.png
  # In the test's data folder, which ui_cleanup removes.
  dump=$UI_DATA/failure-screen.xwd
  if xwd -root -silent > "$dump" 2> /dev/null &&
    python3 -I "$UI_LIB_DIR/xwd2png.py" --max-bytes 300000 "$dump" "$picture" 2> /dev/null; then
    echo "the screen at the failure: $picture"
  else
    echo "note: no picture of the screen at the failure (the display could not be read)"
  fi
}
ui_fail_end() {
  if ui_in_subshell; then kill -USR1 "$$" 2> /dev/null; fi
  exit 1
}

# ui_failed_within output: the test's end after a helper failed inside a
# command substitution (`at=$(ui_pick_at "$1") || ui_failed_within "$at"`),
# at once, before anything uses the empty place. The output is what the
# helper printed there: nothing from this file's ui_fail (its report went to
# stderr), the FAIL line from a test's own ui_fail that prints to stdout.
ui_failed_within() {
  [ -z "$1" ] || echo "$1"
  ui_fail_end
}

# ui_keep_log [log [instance]]: with MITCAD_UI_LOG_DIR set (tools/check-all.sh
# sets it), a failed test keeps the application's whole log there, as
# ui-<name>.app.log (ui-<name>.<instance>.app.log): the one in /tmp is
# removed when the test ends (ui_drop_logs).
ui_keep_log() {
  [ -n "${MITCAD_UI_LOG_DIR:-}" ] || return 0
  local name
  name=$(ui_kept_log_name "${2:-}")
  cp -f "${1:-$UI_LOG}" "$name" 2> /dev/null && echo "the application's log: $name"
}

# ui_kept_log_name [instance]: where ui_keep_log keeps the application's log
# (of the instance) in MITCAD_UI_LOG_DIR.
ui_kept_log_name() {
  local name
  name=$(basename "$0" .sh)
  echo "$MITCAD_UI_LOG_DIR/${name%-test}${1:+.$1}.app.log"
}

# ui_drop_logs status: the application's logs in /tmp (each instance's,
# ui_instance) at the test's end, by its exit status (mitcad#3612). On the
# test nodes /tmp is in memory, and thousands of logs left there by passed
# tests held over a gigabyte of it. A passed test (status 0) removes them.
# A failed one keeps them for a look: with MITCAD_UI_LOG_DIR (check-all
# gives every UI test one) each is copied there as ui_keep_log does (again
# after ui_fail's copy, which then gains the log's last lines) and removed
# from /tmp; without that folder, or when the copy fails, it stays in /tmp
# and its path is printed.
ui_drop_logs() {
  local instance name kept new i
  local -a files=() instances=()
  if [ -z "${UI_INSTANCES// /}" ]; then
    files=("$UI_LOG")
    instances=("")
  else
    for instance in $UI_INSTANCES; do
      name="UI_INSTANCE_${instance}_LOG"
      if [ "$instance" = "$UI_CURRENT" ]; then
        files+=("$UI_LOG")
      else
        files+=("${!name:-}")
      fi
      instances+=("$instance")
    done
  fi
  for i in "${!files[@]}"; do
    [ -n "${files[$i]}" ] && [ -f "${files[$i]}" ] || continue
    if [ "$1" != 0 ]; then
      if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
        kept=$(ui_kept_log_name "${instances[$i]}")
        # Named once: ui_fail's copy has named it already.
        new=1
        [ -f "$kept" ] && new=0
        if cp -f "${files[$i]}" "$kept" 2> /dev/null; then
          [ "$new" = 1 ] && echo "the application's log: $kept"
          rm -f "${files[$i]}"
          continue
        fi
      fi
      echo "the application's log: ${files[$i]}"
      continue
    fi
    rm -f "${files[$i]}"
  done
}

# ui_wait_idle: waits (up to 60 s) until the app computes nothing: every job
# that logged "Computing <label> started" (one that took over 50 ms; P7)
# has logged its end. While a job's progress dialog shows, the window takes
# no input, so UI steps wait first, as they waited for the model
# before it computed in the background; tests that cancel a job send its
# Esc without a step. It looks as ui_poll_pause says (mitcad#5989: 0.05 s
# during the first second, where most previews end, not 0.2 s from the
# start, which every step after an input paid on average 0.1 s).
ui_wait_idle() {
  local started ended i
  for i in $(seq 1 315); do
    started=$(grep -c 'Computing .* started$' "$UI_LOG")
    ended=$(grep -cE 'Computing .* (done in|cancelled after) [0-9]+ ms' "$UI_LOG")
    [ "$started" -le "$ended" ] && return 0
    ui_poll_pause "$i"
  done
  echo "note: the app was still computing after 60 s"
}

# ui_guard_check "where": fails the test when the app logged an internal
# identifier in a visible text (MITCAD_TEST_TEXT_GUARD above), naming the
# widget and the text.
ui_guard_check() {
  local found
  found=$(grep -m 3 '^Identifier in visible text: ' "$UI_LOG")
  [ -z "$found" ] && return 0
  echo "$found"
  ui_fail "an internal identifier in text a person sees ($1; docs/ui/feedback.md, \"Explain and locate\")"
}

# ui_step "description" command...: runs a UI action (once the app computes
# nothing), waits until the app has handled it (ui_sync) and checks for
# crashes and for internal identifiers in the texts shown then. A step over
# 1 s is a slow step of the test's (ui_slow_note, mitcad#5989: a script's
# own steps had no time in the check's rows, only its starts).
ui_step() {
  local name=$1 began; shift
  ui_now_ms
  began=$UI_NOW_MS
  ui_wait_idle
  "$@"
  ui_sync
  ui_crashed && ui_fail "crashed during '$name'"
  ui_guard_check "after '$name'"
  ui_slow_note "$began" "ui_step: $name"
  echo "ok   $name"
}

# ui_poll_pause i: the pause after the i-th look at the log in a wait for a
# line: 0.05 s during the first second, where most lines come, then 0.2 s
# (mitcad#833). A wait of T seconds looks 5 * T + 15 times.
ui_poll_pause() {
  if [ "$1" -le 20 ]; then sleep 0.05; else sleep 0.2; fi
}

# ui_busy: the app computes now: a job logged "Computing <label> started"
# and not yet its end (ui_wait_idle's test).
ui_busy() {
  local started ended
  started=$(grep -c 'Computing .* started$' "$UI_LOG")
  ended=$(grep -cE 'Computing .* (done in|cancelled after) [0-9]+ ms' "$UI_LOG")
  [ "$started" -gt "$ended" ]
}

# ui_wait_busy pauses: while the app computes, one pause of 0.2 s that does
# not count towards a wait's time (mitcad#872): a wait for a line that
# follows a computation (a preview, an OK that adds a feature) waits for
# the computation first, up to 60 s in all (`pauses`, the pauses so far, as
# ui_wait_idle), then its own time. Under a full check's load a debug
# build's preview took 6 s and the line came just after a fixed 6 s wait
# (ui-pick's chamfer preview, ui-sweep's coil), and each such failure
# lowered the machine's cap of UI tests at once. Status 1 when the app is
# idle or the 60 s are spent. The pauses as ui_poll_pause's (mitcad#5989):
# 0.05 s for the first 20, then 0.2 s.
ui_wait_busy() {
  [ "$1" -lt 315 ] && ui_busy || return 1
  ui_poll_pause $(($1 + 1))
}

# ui_expect_log "text" "description": waits for a line in the application log
# (a single ellipsis and three dots match each other, mitcad#645), up to 6 s
# while the app is idle (the time it computes is not counted, ui_wait_busy).
# The text is fixed text: a regular expression fails here, as the only place
# that has its words is the driver's echo of the script's own wait-log step
# ("TestDriver: line <n>: wait-log '^…'"), which says nothing of the
# application. The script's wait-log takes one.
ui_expect_log() {
  local i=0 busy=0
  case "$1" in
    '^'* | *'[.]'* | *'[(]'* | *'[)]'* | *'[0-9'* | *'[^'* | *'\('*)
      ui_fail "$2: '$1' is a regular expression; ui_expect_log looks for fixed text"
      return
      ;;
  esac
  while [ "$i" -lt 45 ]; do
    # (No pipeline into grep -q under pipefail: ui_expect_new.)
    grep -qF -- "${1//…/...}" < <(sed "s/…/.../g" "$UI_LOG") && { echo "ok   $2"; return; }
    if ui_wait_busy "$busy"; then
      busy=$((busy + 1))
      continue
    fi
    i=$((i + 1))
    ui_poll_pause "$i"
  done
  ui_fail "$2: '$1' not in the log"
}

ui_click() { xdotool mousemove $(ui_at "$1" "$2") click "${3:-1}"; }

# ui_apart x y: before a drag's press at (x, y). Where the pointer is now,
# it may have clicked a moment ago, and Qt makes a press within 400 ms
# and a few pixels of the last one a double-click: when the pointer is
# that near, the press waits that long.
ui_apart() {
  local X Y SCREEN WINDOW
  eval "$(xdotool getmouselocation --shell 2> /dev/null)"
  if [ $(((X - $1) * (X - $1) + (Y - $2) * (Y - $2))) -le 100 ]; then
    sleep 0.45
  fi
}

# No --clearmodifiers: it restores the modifier state it sampled, which can
# leave Ctrl pressed after a Ctrl+key combination and turn the next key into
# a Ctrl shortcut.
ui_key() { xdotool key --delay 50 "$@"; }

# ui_type_ahead "text": types an item view's type-ahead search (a list's or
# a tree's row by its first letters). Qt joins the keys typed within its
# keyboard input interval (400 ms) into one search, also across steps: a
# search typed right after another ("W", then "Slot") would look for
# "WSlot" and find nothing. It waits that long first.
ui_type_ahead() {
  sleep 0.5
  xdotool type --delay 40 "$1"
}

# ui_drag button from-x% from-y% to-x% to-y% [modifier]
ui_drag() {
  local button=$1 modifier=${6:-}
  [ -n "$modifier" ] && xdotool keydown "$modifier"
  ui_apart $(ui_at "$2" "$3")
  xdotool mousemove $(ui_at "$2" "$3") mousedown "$button"
  for i in 1 2 3 4 5; do
    xdotool mousemove $(ui_at $(($2 + ($4 - $2) * i / 5)) $(($3 + ($5 - $3) * i / 5)))
    sleep 0.05
  done
  xdotool mouseup "$button"
  [ -n "$modifier" ] && xdotool keyup "$modifier"
  return 0
}

# The app logs where things are, in window coordinates: "View area x y w h",
# "Panel <command> input <id> at x,y", "Ribbon SOLID/CREATE at x,y",
# "Datum xy at x,y". The helpers below click there, so the tests do not
# depend on the layout of the window.

# ui_free_area: "x y w h" in window coordinates, the part of the 3D view no
# card covers (mitcad#5991). In the Floating layout the view takes the whole
# window and the cards lie over it: the room between them, as the view's
# own fit finds it (OcctViewer::freeArea), from the cards the app logged last
# ("Floating cards: window WxH, ... floating rows bottom B; name x,y wxh;
# ..."): the rows at the top end above it, a wide card or a small one in the
# lower middle (the navigation bar) ends it at the top or the bottom, the
# others at their side. In the Docked layout, the whole view ("View area").
ui_free_area() {
  local area cards
  area=$(grep -o "View area [0-9]* [0-9]* [0-9]* [0-9]*" "$UI_LOG" | tail -1)
  [ -n "$area" ] || return 1
  cards=$(grep "^Floating cards: window " "$UI_LOG" | tail -1)
  awk -v area="$area" -v cards="$cards" 'BEGIN {
    split(area, a, " "); vx = a[3]; vy = a[4]; vw = a[5]; vh = a[6]
    if (cards == "" || match(cards, /window [0-9]+x[0-9]+/) == 0) { print vx, vy, vw, vh; exit }
    split(substr(cards, RSTART + 7, RLENGTH - 7), win, "x"); W = win[1] + 0; H = win[2] + 0
    # A view smaller than the window: not the Floating layout (cards logged
    # before a switch to Docked).
    if (vx != 0 || vy != 0 || vw != W || vh != H) { print vx, vy, vw, vh; exit }
    left = 0; right = W; top = 0; bottom = H
    if (match(cards, /floating rows bottom [0-9]+/)) top = substr(cards, RSTART + 21, RLENGTH - 21) + 0
    n = split(cards, part, "; ")
    for (i = 2; i <= n; i++) {
      if (part[i] ~ /^(title|ribbon|messageBandRow)/) continue
      if (!match(part[i], / [0-9]+,[0-9]+ [0-9]+x[0-9]+$/)) continue
      split(substr(part[i], RSTART + 1), g, /[ ,x]/)
      cl = g[1] + 0; ct = g[2] + 0; cw = g[3] + 0; ch = g[4] + 0
      if (cw <= 0 || ch <= 0) continue
      cr = cl + cw - 1; cb = ct + ch - 1
      across = cl > 24 && cr < W - 24 && ct > H / 2
      if (cw > 0.6 * W || across) {
        if (ct + ch / 2 > H / 2) { if (ct < bottom) bottom = ct } else if (cb + 1 > top) top = cb + 1
      } else if (cl + cw / 2 < W / 2) { if (cr + 1 > left) left = cr + 1 } else if (cl < right) right = cl
    }
    if (right - left < 0.3 * W || bottom - top < 0.3 * H) { print vx, vy, vw, vh; exit }
    print left, top, right - left, bottom - top
  }'
}

# ui_view_covered x y: whether a window point lies under the cards over the
# view (outside ui_free_area's room; never in the Docked layout).
ui_view_covered() {
  local free fx fy fw fh
  free=$(ui_free_area) || return 1
  read -r fx fy fw fh <<< "$free"
  [ "$1" -lt "$fx" ] || [ "$1" -ge $((fx + fw)) ] || [ "$2" -lt "$fy" ] || [ "$2" -ge $((fy + fh)) ]
}

# ui_under_card x y: whether a card over the 3D view (the Floating layout),
# as the app logged them last, lies over a window point: a click there
# reaches the card (mitcad#7356). Never in the Docked layout.
ui_under_card() {
  local area
  area=$(grep -o "View area [0-9]* [0-9]* [0-9]* [0-9]*" "$UI_LOG" | tail -1)
  grep "^Floating cards: window " "$UI_LOG" | tail -1 | awk -v area="$area" -v x="$1" -v y="$2" '{
    split(area, a, " ")
    if (match($0, /window [0-9]+x[0-9]+/) == 0) exit
    split(substr($0, RSTART + 7, RLENGTH - 7), win, "x")
    if (a[3] + 0 != 0 || a[4] + 0 != 0 || a[5] + 0 != win[1] + 0 || a[6] + 0 != win[2] + 0) exit
    n = split($0, part, "; ")
    for (i = 2; i <= n; i++) {
      if (part[i] ~ /^messageBandRow/ || !match(part[i], / [0-9]+,[0-9]+ [0-9]+x[0-9]+$/)) continue
      split(substr(part[i], RSTART + 1), g, /[ ,x]/)
      if (x + 0 >= g[1] + 0 && x + 0 < g[1] + g[3] && y + 0 >= g[2] + 0 && y + 0 < g[2] + g[4]) found = 1
    }
  } END { exit !found }'
}

# ui_view_at x% y%: screen position of a point given in percent of the 3D view.
# A point under the Floating layout's cards (mitcad#5991) is taken in percent
# of the room they leave free instead (ui_free_area), as the view's part
# that the tests written for the Docked layout meant; so is every point
# while UI_VIEW_FREE=1 (a drag that starts or ends under a card).
ui_view_at() {
  local area vx vy vw vh px py free
  area=$(grep -o "View area [0-9]* [0-9]* [0-9]* [0-9]*" "$UI_LOG" | tail -1)
  [ -n "$area" ] || ui_fail "the app did not log its view area"
  read -r _ _ vx vy vw vh <<< "$area"
  px=$((vx + vw * $1 / 100))
  py=$((vy + vh * $2 / 100))
  if [ "${UI_VIEW_FREE:-0}" = 1 ] || ui_view_covered "$px" "$py"; then
    free=$(ui_free_area) && read -r vx vy vw vh <<< "$free"
    px=$((vx + vw * $1 / 100))
    py=$((vy + vh * $2 / 100))
  fi
  echo $((X + px * UI_SCALE)) $((Y + py * UI_SCALE))
}

# ui_view_drag_free from-x% from-y% to-x% to-y%: whether a drag between the
# two points starts or ends under a card; ui_view_drag then takes all its
# points in the free room, so that its shape stays.
ui_view_drag_free() {
  local area vx vy vw vh
  area=$(grep -o "View area [0-9]* [0-9]* [0-9]* [0-9]*" "$UI_LOG" | tail -1)
  [ -n "$area" ] || return 1
  read -r _ _ vx vy vw vh <<< "$area"
  ui_view_covered $((vx + vw * $1 / 100)) $((vy + vh * $2 / 100)) ||
    ui_view_covered $((vx + vw * $3 / 100)) $((vy + vh * $4 / 100))
}

ui_view_click() {
  local at
  at=$(ui_view_at "$1" "$2") || ui_failed_within "$at"
  xdotool mousemove $at click "${3:-1}"
}

# ui_view_drag button from-x% from-y% to-x% to-y%: a drag in the 3D view.
ui_view_drag() {
  local i at free=0
  ui_view_drag_free "$2" "$3" "$4" "$5" && free=1
  at=$(UI_VIEW_FREE=$free ui_view_at "$2" "$3") || ui_failed_within "$at"
  ui_apart $at
  xdotool mousemove $at mousedown "$1"
  for i in 1 2 3 4 5; do
    xdotool mousemove $(UI_VIEW_FREE=$free ui_view_at $(($2 + ($4 - $2) * i / 5)) $(($3 + ($5 - $3) * i / 5)))
    sleep 0.05
  done
  xdotool mouseup "$1"
}

# ui_place_valid "text": whether the last line about "<text>" gives its place
# ("<text> at x,y") and not that the thing left it ("<text> out of sight":
# a row of the browser scrolled away, folded, or gone).
ui_place_valid() {
  local last
  # (A single ellipsis and three dots match each other, mitcad#645.)
  last=$(sed "s/…/.../g" "$UI_LOG" | grep -F -e "${1//…/...} at " -e "${1//…/...} out of sight" | tail -1)
  [ -n "$last" ] && [[ $last != *" out of sight" ]]
}

# ui_browser_wheel down|up: four notches of the mouse wheel over the browser's
# rows (over the last row place the app logged), then the sync. Nothing when
# no row is in sight.
ui_browser_wheel() {
  local where px py
  where=$(grep -E '^Browser (eye |radio )?Root.* at [0-9]+,[0-9]+$' "$UI_LOG" | tail -1 |
    sed -n 's/.* at \([0-9]*\),\([0-9]*\)$/\1 \2/p')
  [ -n "$where" ] || return 0
  read -r px py <<< "$where"
  xdotool mousemove $((X + px * UI_SCALE)) $((Y + py * UI_SCALE)) click --repeat 4 --delay 30 \
    "$([ "$1" = up ] && echo 4 || echo 5)"
  ui_sync
}

# ui_browser_reveal "Browser <path>" (or "Browser eye|radio <path>"): scrolls
# the browser's rows with the wheel until that row is in sight, that is,
# until the app logs its place (it logs "... out of sight" for a row that
# scrolls away: BrowserPanel::logLayout). Down first, then up: the row may be
# on either side, and one never logged is below.
ui_browser_reveal() {
  local direction round
  ui_place_valid "$1" && return 0
  for direction in down up; do
    for round in 1 2 3 4 5 6 7 8; do
      ui_browser_wheel "$direction"
      ui_place_valid "$1" && return 0
    done
  done
  return 0
}

# ui_panel_reveal "Panel <command> input <id>": after a sync, a long panel
# scrolled, by wheel notches over its scroll bar, until the input's logged
# place is in its view (the Linux counterpart of Ui-PanelReveal in
# ui-windows-lib.ps1).
# A panel can be higher than its page (Timber's frame with its Corner and
# its fasteners), and a click on a place scrolled away hits whatever is
# there instead. The panel logs its view with its places ("Panel <command>
# view y A to B, scrolled S of M, bar at x,y"; the bar only while it
# scrolls) and logs them again when it scrolls (MainWindow). Nothing for a
# panel that does not scroll or a hidden input.
ui_panel_reveal() {
  local panel
  # Also a row of an inspection's result ("Panel <command> result <name>",
  # mitcad#1010) and the places of the Measure panel's own section
  # ("Measure history"), logged with the panel's; not its
  # buttons, which stay in view under the page.
  # A row's note action and value mark too ("Panel <command> action
  # purge.0", "Panel <command> mark <id>", mitcad#1440): they move with
  # their row when a row above it is laid out again.
  # And the title row's Edit Parameters button ("Panel <command>
  # parameters", CommandPanel::addHeaderAction): the title row is the
  # panel's first row and scrolls with it, so a message revealed at the
  # panel's end (an expression typed letter by letter, an error on each
  # name not yet whole) can leave it above the view.
  # And a row or check box of a cut's Affected components ("Cut target row
  # C2@O2", CutTargetsPanel::places, mitcad#5866), logged among the places
  # of the panel that holds it: the panel whose view was logged last. A row
  # logged at the view's last pixels is under the panel's OK row (Extrude's
  # Along row, mitcad#5760, put a row 3 px above it), and a click there reached no row.
  if [[ $1 =~ ^Panel\ (.+)\ (input|action|mark)\ [^\ ]+$ ]] || [[ $1 =~ ^Panel\ (.+)\ result\  ]] ||
    [[ $1 =~ ^Panel\ (.+)\ parameters$ ]]; then
    panel=${BASH_REMATCH[1]}
  elif [[ $1 == "Measure "* ]]; then
    panel=Measure
  # And a field of Place Component's options or its Supplier Articles
  # ("Placing options Size", "Placing options articles", PlacingOptions):
  # under the placing inputs, below a Floating card's view (mitcad#7356).
  elif [[ $1 =~ ^(Cut\ target\ (row|check)|Placing\ options)\  ]] &&
    [[ $(grep -E -- '^Panel .+ view y ' "$UI_LOG" | tail -1) =~ ^Panel\ (.+)\ view\ y\  ]]; then
    panel=${BASH_REMATCH[1]}
  else
    return 0
  fi
  local view="Panel $panel view y " line place top bottom bx by y count margin=12 i j
  local scrolled moved away button notches=0 step=0 before=0
  # The places and the view of one settled layout, logged whole: the panel
  # logs its places again 50 ms after a row of it moved (CommandPanel's
  # moved check, which the sync waits for), and a place read before that
  # is where the input was (mitcad#1440: the pencil of a row under a note
  # that wrapped again, clicked 34 px too low on a loaded machine). Also
  # for a panel that does not scroll.
  ui_sync >&2
  for i in $(seq 1 30); do
    line=$(grep -F -- "$view" "$UI_LOG" | tail -1)
    [[ $line =~ \ view\ y\ (-?[0-9]+)\ to\ (-?[0-9]+),\ scrolled\ ([0-9]+)\ of\ [0-9]+,\ bar\ at\ ([0-9]+),([0-9]+)$ ]] ||
      return 0
    top=${BASH_REMATCH[1]} bottom=${BASH_REMATCH[2]} scrolled=${BASH_REMATCH[3]}
    bx=${BASH_REMATCH[4]} by=${BASH_REMATCH[5]}
    # (A cut's row the page has scrolled away is "Cut target row C2@O2
    # scrolled away at x,y", where the page would show it, mitcad#5866: its
    # last "at" place can be one of an edit before.)
    place=$(grep -F -e "$1 at " -e "$1 scrolled away at " "$UI_LOG" | tail -1)
    # A place above the view is negative ("at 878,-98"): a new message
    # scrolled into view (mitcad#1884) can leave the panel's top rows there.
    [[ $place =~ \ at\ (-?[0-9]+),(-?[0-9]+) ]] && [[ $place != *"(hidden)" ]] || return 0
    y=${BASH_REMATCH[2]}
    [[ $place != *" scrolled away at "* ]] && [ "$y" -ge $((top + margin)) ] && [ "$y" -le $((bottom - margin)) ] &&
      return 0
    count=$(wc -l < "$UI_LOG")
    # Button 5 scrolls the panel down (a place below the view, or a row
    # scrolled away in the view's lower half), 4 up; `away` is how far the
    # place is from the view's nearer end.
    if [ "$y" -gt $((bottom - margin)) ] ||
      { [[ $place == *" scrolled away at "* ]] && [ "$y" -gt $(((top + bottom) / 2)) ]; }; then
      button=5 away=$((y - (bottom - margin)))
    else
      button=4 away=$((top + margin - y))
    fi
    # The first round is one notch, which tells how far a notch scrolls;
    # the next sends at once the notches still missing, the last of which
    # is the first that brings the place into the view, where notches one
    # at a time end too. Each round waits for the panel's places logged
    # whole, about 0.4 s: a check box 790 px under the view took 14 of
    # them, 6 s a click (mitcad#6805). A notch cut short by the panel's end
    # moves less: the longest seen counts.
    if [ "$notches" -gt 0 ]; then
      moved=$((scrolled - before))
      moved=$((${moved#-} / notches))
      [ "$moved" -le "$step" ] || step=$moved
    fi
    notches=1
    [ "$step" -eq 0 ] || [ "$away" -le "$step" ] || notches=$(((away + step - 1) / step))
    before=$scrolled
    xdotool mousemove $((X + bx * UI_SCALE)) $((Y + by * UI_SCALE)) sleep 0.08 \
      click --repeat "$notches" --delay 20 "$button"
    for j in $(seq 1 30); do
      grep -qF -- "$view" < <(tail -n +$((count + 1)) "$UI_LOG") && break
      sleep 0.1
    done
    ui_sync >&2
  done
  ui_fail "the panel did not scroll '$1' into its view"
}

# ui_sketch3d_side "3D sketch item k5 field": the wheel button (4 up, 5 down)
# towards a row or control of the 3D Sketch Palette that is out of the
# card's sight (mitcad#6062). The palette logs all its places together, the
# "3D sketch axis rows" line after them: a layout in which that row was in
# sight beside one that is in sight now tells on which side it is. Without
# one, a relation, dimension or drag control is taken to be above and a row
# of the lists, which are under the controls, below.
ui_sketch3d_side() {
  awk -v want="$1" '
    /^3D sketch (item|reference|edit control) .* (at [0-9]+,[0-9]+|out of sight)$/ {
      if (ended) { split("", y); ended = 0 }
      if (match($0, / at [0-9]+,[0-9]+$/)) {
        split(substr($0, RSTART + 4), place, ",")
        y[substr($0, 1, RSTART - 1)] = place[2] + 0
      }
      next
    }
    /^3D sketch axis rows: / {
      if (want in y) for (name in y) if (name != want) below[name] = (y[want] >= y[name])
      ended = 1
    }
    END {
      for (name in y) if (name in below) { print (below[name] ? 5 : 4); exit }
      print (want ~ /^3D sketch edit control / ? 4 : 5)
    }' "$UI_LOG"
}

# ui_sketch3d_reveal "3D sketch item k5 field": a row or control of the 3D
# Sketch Palette that the card's scrolling put out of sight ("… out of
# sight") is wheeled into it, over a place of the palette in sight: first
# towards the side ui_sketch3d_side gives, the other way when the card goes
# no further. Four notches at a time (240 px, under the card's height; one
# at a time to the card's end and all the way back took 15 s, mitcad#6062);
# in a card so short that this went past the row, once more both ways by
# single notches. The palette logs its places again after each scroll that
# moved them.
ui_sketch3d_reveal() {
  local i j last anchor count button moved notches=4 ends=0
  local places='^3D sketch (item|reference|edit control) .* at [0-9]+,[0-9]+$'
  ui_sync >&2
  button=$(ui_sketch3d_side "$1")
  for i in $(seq 1 120); do
    last=$(grep -F -e "$1 at " -e "$1 out of sight" "$UI_LOG" | tail -1)
    [[ $last == *" out of sight" ]] || return 0
    anchor=$(grep -E "$places" "$UI_LOG" | tail -1)
    [[ $anchor =~ \ at\ ([0-9]+),([0-9]+)$ ]] || return 0
    count=$(wc -l < "$UI_LOG")
    xdotool mousemove $((X + BASH_REMATCH[1] * UI_SCALE)) $((Y + BASH_REMATCH[2] * UI_SCALE)) sleep 0.08 \
      click --repeat "$notches" --delay 20 "$button"
    # The sync waits for the places logged after a scroll.
    ui_sync >&2
    moved=0
    for j in $(seq 1 8); do
      tail -n +$((count + 1)) "$UI_LOG" | grep -qE '^3D sketch (item|reference|edit control) ' && { moved=1; break; }
      sleep 0.1
    done
    if [ "$moved" = 0 ]; then
      # An end of the card: the other way, after both ends by one notch.
      ends=$((ends + 1))
      [ "$ends" -lt 4 ] || ui_fail "the 3D Sketch Palette did not scroll '$1' into sight"
      [ "$ends" -lt 2 ] || notches=1
      button=$((9 - button))
    fi
  done
  ui_fail "the 3D Sketch Palette did not scroll '$1' into sight"
}

# ui_palette_reveal "Palette palette3dSketch": a box, field or button of the
# Sketch Palette wheeled into the palette's view when its logged place lies
# outside it (mitcad#6078; on Windows Ui-PaletteReveal, in a driver script
# reveal-widget). The palette's rows scroll in the command card (mitcad#470,
# mitcad#2872), and the app logs a box's place also where it has scrolled
# away: the 3D Sketch box, low in the Settings, went under the card's Finish
# Sketch row with one more row above it, or in the shorter Floating card,
# and a click at its logged place reached no box. The view is the last
# "Palette view at x,y size WxH"; each scroll logs the places again
# ("Palette scrolled to ..."). A place not logged yet, or out of sight by
# the log (a folded section), is left to ui_logged_at.
ui_palette_reveal() {
  [[ $1 =~ ^Palette\ palette[A-Za-z0-9_]+$ ]] || return 0
  local i j view place vx top bottom y count button margin=8
  ui_sync >&2
  for i in $(seq 1 40); do
    view=$(grep -E '^Palette view at ' "$UI_LOG" | tail -1)
    [[ $view =~ ^Palette\ view\ at\ (-?[0-9]+),(-?[0-9]+)\ size\ [0-9]+x([0-9]+)$ ]] || return 0
    vx=${BASH_REMATCH[1]} top=${BASH_REMATCH[2]}
    bottom=$((top + BASH_REMATCH[3]))
    place=$(grep -F -e "$1 at " -e "$1 out of sight" "$UI_LOG" | tail -1)
    [[ $place =~ \ at\ -?[0-9]+,(-?[0-9]+) ]] || return 0
    y=${BASH_REMATCH[1]}
    if [ "$y" -gt $((bottom - margin)) ]; then
      button=5 # below the view: wheel down
    elif [ "$y" -lt $((top + margin)) ]; then
      button=4 # above it: wheel up
    else
      return 0
    fi
    count=$(wc -l < "$UI_LOG")
    # Near the view's left edge, over the boxes' labels: not over Dimension
    # text's drop-down or Look At on the right, which would take the wheel.
    xdotool mousemove $((X + (vx + 12) * UI_SCALE)) $((Y + (top + bottom) / 2 * UI_SCALE)) sleep 0.08 click "$button"
    for j in $(seq 1 30); do
      grep -q '^Palette scrolled to ' < <(tail -n +$((count + 1)) "$UI_LOG") && break
      # Nothing scrolled in 3 s: at its end a row in sight, however near
      # the view's edge, can be clicked; another one cannot.
      if [ "$j" = 30 ]; then
        [ "$y" -gt "$top" ] && [ "$y" -lt "$bottom" ] && return 0
        ui_fail "the Sketch Palette did not scroll '$1' into its view"
      fi
      sleep 0.1
    done
    ui_sync >&2
  done
  ui_fail "the Sketch Palette did not scroll '$1' into its view"
}

# ui_logged_at "text": screen position of the last "<text> at x,y" line. A
# row of the browser that is not in sight is scrolled into sight first
# (ui_browser_reveal), and so is an input, a note action, a mark or the
# Edit Parameters button of a long panel scrolled away, after a sync
# (ui_panel_reveal), and a box of the Sketch Palette (ui_palette_reveal);
# the place of anything else that "<text> out of sight"
# says has gone is not given: the test fails instead of clicking where it
# was. A place not logged at all yet is waited for up to 5 s: a widget logs
# a new row or control when it lays it out, which can come after the
# step's sync was answered (a feature just added reaches the timeline after
# the commit's display update, mitcad#3556).
ui_logged_at() {
  local last at px py lines
  case $1 in
    "Browser "*) ui_browser_reveal "$1" ;;
    "Panel "*" input "*|"Panel "*" action "*|"Panel "*" mark "*|"Panel "*" result "*|"Panel "*" parameters"|"Measure "*)
      ui_panel_reveal "$1" ;;
    # A list's plus sits on its input's row (mitcad#5991: the shorter
    # command card scrolls it out of sight).
    "Panel "*" add "*) ui_panel_reveal "${1/ add / input }" ;;
    "Cut target row "*|"Cut target check "*|"Placing options "*) ui_panel_reveal "$1" ;;
    "3D sketch item "*|"3D sketch reference "*|"3D sketch edit control "*) ui_sketch3d_reveal "$1" ;;
    "Drawing panel "*) ui_drawing_panel_reveal "$1" ;;
    "Palette palette"*) ui_palette_reveal "$1" ;;
  esac
  # (A single ellipsis and three dots match each other, mitcad#645.)
  for _ in $(seq 1 25); do
    last=$(sed "s/…/.../g" "$UI_LOG" | grep -F -e "${1//…/...} at " -e "${1//…/...} out of sight" -e "${1//…/...} folded" \
      -e "${1//…/...} scrolled away at " | tail -1)
    [ -n "$last" ] && break
    sleep 0.2
  done
  [[ $last != *" out of sight" ]] || ui_fail "'$1' is out of sight (scrolled away, folded or gone)"
  [[ $last != *" scrolled away at "* ]] || ui_fail "'$1' is scrolled away in its panel (not revealed)"
  [[ $last != *" folded" ]] || ui_fail "'$1' is folded into the tabs' » (ui_click_tab chooses it there)"
  at=$(sed -n 's/.* at \([0-9]*\),\([0-9]*\).*/\1 \2/p' <<< "$last")
  [ -n "$at" ] || ui_fail "no position logged for '$1'"
  read -r px py <<< "$at"
  # A body's or a sketch entity's place is logged wherever it lies: under a
  # command's card that came after the fit, the view is fitted once (F6)
  # into the room the cards leave, and its new place read (mitcad#7356).
  case $1 in
    "Body "*|"Sketch entity "*)
      if ui_under_card "$px" "$py"; then
        echo "note: '$1' lies under a card at $px,$py; the view fitted (F6) into the room they leave" >&2
        lines=$(wc -l < "$UI_LOG")
        xdotool key --delay 50 F6
        for _ in $(seq 1 25); do
          tail -n +$((lines + 1)) "$UI_LOG" | grep -qF -e "$1 at " && break
          sleep 0.2
        done
        sleep 0.3
        at=$(tail -n +$((lines + 1)) "$UI_LOG" | grep -F -e "$1 at " | tail -1 |
          sed -n 's/.* at \([0-9]*\),\([0-9]*\).*/\1 \2/p')
        [ -n "$at" ] && read -r px py <<< "$at"
      fi ;;
  esac
  echo $((X + px * UI_SCALE)) $((Y + py * UI_SCALE))
}

# ui_click_logged "text" [button]: a click at the last "<text> at x,y". When
# no place is given, ui_logged_at's failure ends the test there (inside the
# command substitution its ui_fail only ended that subshell, and its message
# went to xdotool as words, which then clicked nowhere, mitcad#3556;
# ui_failed_within, mitcad#3688).
ui_click_logged() {
  local at
  at=$(ui_logged_at "$1") || ui_failed_within "$at"
  xdotool mousemove $at click "${2:-1}"
}

# ui_workspace DESIGN|MAKE|RENDER|DRAWING: the workspace (mitcad#1990)
# chosen through its selector, the toolbar panel's or the Docked tab row's
# (mitcad#2082): a click on the selector ("Ribbon workspace at"), then on
# the workspace's entry in its list ("Ribbon workspace entry RENDER at");
# waited for until it is chosen.
ui_workspace() {
  local before chosen
  before=$(grep -c "^Ribbon workspace menu: " "$UI_LOG")
  chosen=$(grep -c "^Ribbon workspace chosen: $1$" "$UI_LOG")
  ui_click_logged "Ribbon workspace"
  for _ in $(seq 1 25); do
    [ "$(grep -c "^Ribbon workspace menu: " "$UI_LOG")" -gt "$before" ] && break
    sleep 0.2
  done
  [ "$(grep -c "^Ribbon workspace menu: " "$UI_LOG")" -gt "$before" ] || ui_fail "the workspace selector's list did not open"
  ui_sync
  ui_click_logged "Ribbon workspace entry $1"
  for _ in $(seq 1 25); do
    [ "$(grep -c "^Ribbon workspace chosen: $1$" "$UI_LOG")" -gt "$chosen" ] && break
    sleep 0.2
  done
  [ "$(grep -c "^Ribbon workspace chosen: $1$" "$UI_LOG")" -gt "$chosen" ] || ui_fail "the workspace $1 was not chosen"
  ui_sync
}

# ui_drawing_tool_group NAME: the toolbar panel's group of the drawing tool
# NAME on the Drawing tab ("Dimension" -> DRAWING/DIMENSIONS), as the app's
# toolGroup() (app/drawings/DrawingTools.cpp) sorts the tools.
ui_drawing_tool_group() {
  case "$1" in
  "Center Mark" | Centerline | Line | Arc | Circle | Rectangle | Hatch | "Center Pattern" | "Edge Extension") echo DRAWING/GEOMETRY ;;
  Dimension | Ordinate | Baseline | "Model Items") echo DRAWING/DIMENSIONS ;;
  Text | Note | "Hole Callout") echo DRAWING/TEXT ;;
  "Datum Label" | "Feature Control Frame" | "Surface Finish") echo DRAWING/SYMBOLS ;;
  "Hole Table" | "Bill of Materials" | "Bend Table" | Balloon) echo DRAWING/TABLES ;;
  *) echo DRAWING/CREATE ;;
  esac
}

# ui_drawing_tool_button NAME: whether the drawing tool NAME has a button of
# its own in the default layout (mitcad#2066: each group of the Drawing tab
# shows buttons for its main tools only, the others are rows of the
# group's menu).
ui_drawing_tool_button() {
  case "$1" in
  "Base View" | "Projected View" | "Section View" | "Center Mark" | Dimension | Text | Note | "Surface Finish" | "Bill of Materials") return 0 ;;
  *) return 1 ;;
  esac
}

# ui_drawing_group_collapsed TAB/GROUP: whether the toolbar panel's group
# is collapsed to its name, as logged last ("Ribbon collapsed DRAWING:
# GEOMETRY, DIMENSIONS").
ui_drawing_group_collapsed() {
  local collapsed
  collapsed=$(grep "^Ribbon collapsed ${1%%/*}: " "$UI_LOG" | tail -1)
  [[ ", ${collapsed#*: }, " == *", ${1#*/}, "* ]]
}

# ui_drawing_tool_place NAME [TAB/GROUP]: the logged place a click that
# starts the drawing tool NAME goes to: its button ("Drawing tool Line"),
# or, where the tool is a row of its group's menu only (mitcad#2066) or its
# group is collapsed, the group's name ("Ribbon DRAWING/GEOMETRY"). For a
# test's wait until that place has settled.
ui_drawing_tool_place() {
  local group=${2:-$(ui_drawing_tool_group "$1")}
  if ui_drawing_tool_button "$1" && ! ui_drawing_group_collapsed "$group"; then
    echo "Drawing tool $1"
  else
    echo "Ribbon $group"
  fi
}

# ui_ribbon_menu_rows ENTRIES: the rows of a menu as the ribbon logs its
# entries ("A | Mirror > [Plane | Line] | B", menuEntries in
# app/framework/Ribbon.cpp), one name a line ("A", "Mirror", "B"; a
# separator is "-"). A submenu is one row, named without its entries: the
# bracketed part after " > [" is left out, with the submenus nested in it,
# whose entries are joined by " | " too (mitcad#4010: each of them was
# counted as a row, and every entry below the submenu got too many Down
# presses).
ui_ribbon_menu_rows() {
  local rest=$1 row="" depth=0
  while [ -n "$rest" ]; do
    if [[ $rest == " > ["* ]]; then
      depth=$((depth + 1))
      rest=${rest:4}
    elif [ "$depth" -gt 0 ]; then
      [[ $rest == "]"* ]] && depth=$((depth - 1))
      rest=${rest:1}
    elif [[ $rest == " | "* ]]; then
      printf '%s\n' "$row"
      row=""
      rest=${rest:3}
    else
      row+=${rest:0:1}
      rest=${rest:1}
    fi
  done
  printf '%s\n' "$row"
}

# ui_ribbon_menu_choose ENTRY TAB/GROUP: the entry ENTRY of the toolbar
# group TAB/GROUP's menu ("Add Revision…" DRAWING/SHEET): a click on the
# group's caption ("Ribbon DRAWING/SHEET at", the caption under its
# buttons or the collapsed group's button), then the entry chosen with the
# keys, by its place in the menu as logged ("Ribbon menu DRAWING/SHEET:
# Sheet… | Add Revision…"). A name another command shares has its place
# after it in the menu: "Bill of Materials (Drawing)" is ENTRY "Bill of
# Materials" too. A submenu is one row of its menu, as the keys see it
# (ui_ribbon_menu_rows, mitcad#4010).
ui_ribbon_menu_choose() {
  local before menu entry downs=0 found=0 disabled
  before=$(grep -c "^Ribbon menu $2: " "$UI_LOG")
  ui_click_logged "Ribbon $2"
  for _ in $(seq 1 50); do
    [ "$(grep -c "^Ribbon menu $2: " "$UI_LOG")" -gt "$before" ] && break
    sleep 0.2
  done
  menu=$(grep "^Ribbon menu $2: " "$UI_LOG" | tail -1)
  [ "$(grep -c "^Ribbon menu $2: " "$UI_LOG")" -gt "$before" ] || ui_fail "the $2 menu did not open for $1"
  menu=${menu#"Ribbon menu $2: "}
  # The entries that cannot be chosen now, logged just before the menu's
  # line ("Ribbon menu disabled DRAWING/CREATE: Flat Pattern View",
  # mitcad#2446): the Down key passes over them, so they are not counted.
  # Both lists are split into rows the same way, so a disabled row matches
  # its menu row by its whole name.
  disabled=$(grep -E "^Ribbon menu (disabled )?$2: " "$UI_LOG" | tail -2 | head -1)
  case "$disabled" in
  "Ribbon menu disabled $2: "*) disabled=$'\n'$(ui_ribbon_menu_rows "${disabled#"Ribbon menu disabled $2: "}")$'\n' ;;
  *) disabled="" ;;
  esac
  while IFS= read -r entry; do
    [ "$entry" = "-" ] && continue
    [ -n "$disabled" ] && [[ $disabled == *$'\n'"$entry"$'\n'* ]] && continue
    downs=$((downs + 1))
    # (A single ellipsis and three dots match each other, mitcad#645.)
    entry=${entry//…/...}
    if [ "$entry" = "${1//…/...}" ] || [[ $entry == "${1//…/...} ("*")" ]]; then
      found=1
      break
    fi
  done < <(ui_ribbon_menu_rows "$menu")
  [ "$found" = 1 ] || ui_fail "$1 is not in the $2 menu: $menu"
  xdotool key --delay 80 --repeat "$downs" Down
  ui_key Return
}

# ui_drawing_tool NAME [TAB/GROUP]: starts the drawing tool NAME of the
# toolbar panel's group TAB/GROUP ("Datum Label" DRAWING/SYMBOLS; by
# default the tool's own group, ui_drawing_tool_group): a click on its
# button where its group is not collapsed and the drawing's places, as
# logged last (from "Drawing area" on, a line for each control in sight),
# have it ("Drawing tool Datum Label at"), else its entry in the group's
# menu (ui_ribbon_menu_choose): the tool is a row of the menu only
# (mitcad#2066: each group shows buttons for its main tools), or its group
# is collapsed to its name where the tab's groups do not fit ("Ribbon
# collapsed DRAWING: SYMBOLS, TABLES").
ui_drawing_tool() {
  set -- "$1" "${2:-$(ui_drawing_tool_group "$1")}"
  local start
  if ! ui_drawing_group_collapsed "$2"; then
    start=$(grep -n "^Drawing area " "$UI_LOG" | tail -1 | cut -d: -f1)
    if [ -n "$start" ] && tail -n +"$start" "$UI_LOG" | grep -qF "Drawing tool $1 at "; then
      ui_click_logged "Drawing tool $1"
      return
    fi
  fi
  ui_ribbon_menu_choose "$1" "$2"
}

# ui_start_page_shown: whether the Start page is shown, as logged last.
ui_start_page_shown() { grep -E "^Start page (shown|hidden)$" "$UI_LOG" | tail -1 | grep -q "shown"; }

# ui_click_tab TAB: a click on a workspace tab ("Ribbon tab MAKE_CNC at"). In
# the toolbar panel (mitcad#1990) a tab of another workspace is out of
# sight ("Ribbon tab MAKE_CNC out of sight"): that workspace is chosen first
# (MAKE_PRINT's, MAKE_LASER's and MAKE_CNC's is Make, the other model tabs'
# Design); over the Start page the
# panel is hidden, and a click on the design's tab ("Document tab shown
# at") leaves the page first.
ui_click_tab() {
  local last
  last=$(grep -E "^Ribbon tab $1 (at |out of sight|folded$)" "$UI_LOG" | tail -1)
  # A Docked row too narrow for every tab (mitcad#2079): the tab is
  # chosen in the menu of the » after the tabs in sight.
  if [ "$last" = "Ribbon tab $1 folded" ]; then
    ui_tabs_more_choose "$1"
    return
  fi
  if [[ $last == *" out of sight" ]] && [ "$1" != START ] && ui_start_page_shown; then
    ui_click_logged "Document tab shown"
    for _ in $(seq 1 25); do
      ui_start_page_shown || break
      sleep 0.2
    done
    ui_start_page_shown && ui_fail "the design's tab did not leave the Start page"
    ui_sync
    last=$(grep -E "^Ribbon tab $1 (at |out of sight)" "$UI_LOG" | tail -1)
  fi
  if [[ $last == *" out of sight" ]]; then
    case $1 in
      MAKE_*) ui_workspace MAKE ;;
      SIMULATE_*) ui_workspace SIMULATE ;;
      *) ui_workspace DESIGN ;;
    esac
  fi
  ui_click_logged "Ribbon tab $1"
}

# ui_tabs_more_choose TAB: a folded tab ("Ribbon tab MANAGE folded",
# mitcad#2079) chosen in the menu of the Docked row's » ("Ribbon tabs more
# at x,y"; "Ribbon tabs more menu: MAKE_CNC, MANAGE" when it opens), with
# the keys; waited for until the tab is in sight ("Ribbon tab MANAGE at").
ui_tabs_more_choose() {
  local before menu entry downs=0 found=0
  before=$(grep -c "^Ribbon tabs more menu: " "$UI_LOG")
  ui_click_logged "Ribbon tabs more"
  for _ in $(seq 1 25); do
    [ "$(grep -c "^Ribbon tabs more menu: " "$UI_LOG")" -gt "$before" ] && break
    sleep 0.2
  done
  [ "$(grep -c "^Ribbon tabs more menu: " "$UI_LOG")" -gt "$before" ] || ui_fail "the tabs' » did not open its menu"
  menu=$(grep "^Ribbon tabs more menu: " "$UI_LOG" | tail -1)
  menu=${menu#"Ribbon tabs more menu: "}
  while IFS= read -r entry; do
    downs=$((downs + 1))
    if [ "$entry" = "$1" ]; then
      found=1
      break
    fi
  done < <(printf '%s\n' "${menu//, /$'\n'}")
  [ "$found" = 1 ] || ui_fail "$1 is not in the tabs' » menu: $menu"
  ui_sync
  xdotool key --delay 80 --repeat "$downs" Down
  ui_key Return
  for _ in $(seq 1 25); do
    grep -E "^Ribbon tab $1 (at |folded$)" "$UI_LOG" | tail -1 | grep -q " at " && break
    sleep 0.2
  done
  grep -E "^Ribbon tab $1 (at |folded$)" "$UI_LOG" | tail -1 | grep -q " at " || ui_fail "$1 chosen in the tabs' » is not in sight"
  ui_sync
}

# ui_command "name": runs a command through the command search (S).
# The text is typed only while the search is open: a popup that closes
# between its opening and the first key (seen on Xvfb right after a fit,
# with nothing else logged in between) would hand the letters to the view's
# shortcuts. Such a search is opened again once, as no key has gone yet; one
# that closes while the text is typed fails here, by its name.
ui_command() {
  local before opened closed attempt i
  before=$(grep -c "Command search chose" "$UI_LOG")
  for attempt in 1 2; do
    opened=$(grep -cF "Command search opened" "$UI_LOG")
    closed=$(grep -cF "Command search closed" "$UI_LOG")
    ui_key s
    ui_sync
    for i in $(seq 1 25); do
      [ "$(grep -cF "Command search opened" "$UI_LOG")" -gt "$opened" ] && break
      ui_poll_pause "$i"
    done
    [ "$(grep -cF "Command search opened" "$UI_LOG")" -gt "$opened" ] ||
      ui_fail "the command search did not open for '$1' (windows shown: $(ui_shown_windows))"
    ui_sync
    [ "$(grep -cF "Command search closed" "$UI_LOG")" -eq "$closed" ] && break
    [ "$attempt" = 2 ] && ui_fail "the command search closed again before '$1' was typed"
    echo "note: the command search closed before '$1' was typed; opened again"
  done
  xdotool type --delay 40 "$1"
  ui_sync
  [ "$(grep -cF "Command search closed" "$UI_LOG")" -eq "$closed" ] ||
    ui_fail "the command search closed while '$1' was typed (the letters went to the view)"
  ui_key Return
  # Up to 5 s, looking as ui_poll_pause says (mitcad#5989).
  for i in $(seq 1 40); do
    [ "$(grep -c "Command search chose" "$UI_LOG")" -gt "$before" ] && return 0
    ui_poll_pause "$i"
  done
  ui_fail "the command search did not run '$1'"
}

# ui_create_sketch [plane]: Create Sketch through the search, then a click
# on the origin plane (default xy) it asks for.
ui_create_sketch() {
  local plane=${1:-xy} before
  # The sketches started on this plane before (counting every plane's would
  # wait for one too many after a sketch on another plane).
  before=$(grep -c "Sketch started on $plane" "$UI_LOG")
  ui_command "Create Sketch"
  ui_expect_log "Create Sketch: select a plane" "Create Sketch asks for a plane" > /dev/null
  ui_sync
  ui_click_logged "Datum $plane"
  for _ in $(seq 1 25); do
    [ "$(grep -c "Sketch started on $plane" "$UI_LOG")" -gt "$before" ] && return 0
    sleep 0.2
  done
  ui_fail "no sketch started on $plane"
}

# ui_origin_in_millimeters: the apps started after it draw the design's
# origin as 100 mm squares centered on it (Preferences › Display › Origin
# planes: Size Model, Style Centered), as before mitcad#1748, for a test
# that clicks an origin plane beside a part built over the origin: the
# default 80 px Corner squares lie in the positive octant, where such a
# part hides them.
ui_origin_in_millimeters() {
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '\n[view]\noriginSize=model\noriginSizeMm=100\noriginStyle=centred\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
}

# ui_show_origin: the Origin folder's light bulb on, unless it is already
# (mitcad#1030). A command's input shows the origin's point, axes and
# planes in the view only as the light bulb does (Create Sketch's plane
# pick shows the planes whatever it says), so a test that clicks them
# there ("Datum xy", "Datum z") switches it on first. Works during a
# command too (mitcad#295); the caller's mark is kept.
ui_show_origin() {
  local mark=${UI_MARK:-0}
  if ! grep -o "Design origin .*" "$UI_LOG" | tail -1 | grep -q "light bulb on$"; then
    ui_mark
    ui_step "show the origin (light bulb)" ui_click_logged "Browser eye Root/Origin"
    ui_expect_new "Visibility Root/Origin: shown" "the origin shown by its light bulb"
    ui_expect_new "Datum xy at" "the origin in the view"
  fi
  UI_MARK=$mark
}

# ui_pick_origin_row XY: a click on the origin's row (O, X, Y, Z, XY, XZ or
# YZ) in the browser's Origin folder, which a command's active input takes
# as it takes a click in the view, also while the origin is hidden
# (mitcad#1030); the folder is opened first when its rows are folded. The
# view stays as it is (no light bulb switched). The caller's mark is kept.
ui_pick_origin_row() {
  local row="Browser Root/Origin/$1" last mark=${UI_MARK:-0}
  last=$(grep -F -e "$row at " -e "$row out of sight" "$UI_LOG" | tail -1)
  if [[ $last != *" at "* ]]; then
    ui_mark
    ui_step "open the Origin folder"       ui_click_logged "Browser arrow Root/Origin"
    ui_expect_new "$row at " "the origin's rows in the browser"
  fi
  UI_MARK=$mark
  ui_step "pick $1 in the browser"         ui_click_logged "$row"
}

# The sketch view's placement, logged as "Sketch view x0,y0 x1,y1 x2,y2":
# where the sketch points (0, 0), (100, 0) and (0, 100) are in the window.
# ui_sketch_at x y: the screen position of a sketch point (mm).
ui_sketch_at() {
  local view
  view=$(grep -o "Sketch view [-0-9.,]* [-0-9.,]* [-0-9.,]*" "$UI_LOG" | tail -1)
  [ -n "$view" ] || ui_fail "the app did not log the sketch view"
  awk -v view="$view" -v x="$1" -v y="$2" -v wx="$X" -v wy="$Y" -v s="$UI_SCALE" 'BEGIN {
    split(view, part, " "); split(part[3], o, ","); split(part[4], a, ","); split(part[5], b, ",")
    px = o[1] + (a[1] - o[1]) * x / 100 + (b[1] - o[1]) * y / 100
    py = o[2] + (a[2] - o[2]) * x / 100 + (b[2] - o[2]) * y / 100
    printf "%d %d\n", wx + px * s + 0.5, wy + py * s + 0.5 }'
}

# ui_sketch_click x y [button]: a click at a sketch point (mm).
ui_sketch_click() {
  local at
  at=$(ui_sketch_at "$1" "$2") || ui_failed_within "$at"
  xdotool mousemove $at click "${3:-1}"
}

# ui_sketch_drag x1 y1 x2 y2: a left drag between sketch points (mm).
ui_sketch_drag() {
  local i fx fy tx ty at
  at=$(ui_sketch_at "$1" "$2") || ui_failed_within "$at"
  read -r fx fy <<< "$at"
  at=$(ui_sketch_at "$3" "$4") || ui_failed_within "$at"
  read -r tx ty <<< "$at"
  ui_apart "$fx" "$fy"
  xdotool mousemove "$fx" "$fy" mousedown 1
  for i in 1 2 3 4 5 6 7 8; do
    xdotool mousemove $((fx + (tx - fx) * i / 8)) $((fy + (ty - fy) * i / 8))
    sleep 0.08
  done
  ui_sync
  xdotool mouseup 1
}

# ui_menu_skipped count: how many of the first `count` entries of the
# context menu logged last ("Context menu: a | b | c") cannot be chosen, as
# the Browser's menus log them just before it ("Context menu disabled: b"):
# Qt's menus pass over them with the arrow keys, so ui_menu_choose presses
# Down that many times fewer (as Ui-MenuSkipped in ui-windows-lib.ps1).
ui_menu_skipped() {
  awk -v count="$1" '
    { sub(/\r$/, ""); lines[NR] = $0 }
    END {
      for (i = NR; i >= 1; i--) { if (index(lines[i], "Context menu: ")) break }
      if (i < 1) { print 0; exit }
      n = split(substr(lines[i], index(lines[i], "Context menu: ") + 14), entries, / [|] /)
      disabled = ""
      for (j = i - 1; j >= 1; j--) {
        if (!index(lines[j], "Context menu ")) break
        at = index(lines[j], "Context menu disabled: ")
        if (at) { disabled = substr(lines[j], at + 23); break }
      }
      m = split(disabled, off, / [|] /)
      skipped = 0
      for (k = 1; k <= count && k <= n; k++) {
        for (o = 1; o <= m; o++) {
          if (entries[k] == off[o]) { skipped++; break }
        }
      }
      print skipped
    }' "$UI_LOG"
}

# ui_menu_choose "entry" ["entry of its submenu" ...]: picks an entry of
# the context menu just opened, with the arrow keys, from the logged
# "Context menu: a | b | c"; with more entries, the first opens a submenu
# (Return opens it, its first entry active) whose entries are logged as
# "Context menu <entry>: ...", and so on ("Solid" "More" "Draft": the log's
# "Context menu Solid More: ..."; mitcad#494).
ui_menu_choose() {
  local entries index found path="" level=0 item
  ui_sync
  for wanted in "$@"; do
    entries=$(grep -F "Context menu${path}: " "$UI_LOG" | tail -1 | sed "s/.*Context menu${path}: //")
    IFS='|' read -ra items <<< "$entries"
    index=0
    found=""
    for item in "${items[@]}"; do
      index=$((index + 1))
      item=${item# }
      item=${item% }
      # The labels' single ellipsis (mitcad#645) matches three dots too.
      if [ "${item//…/...}" = "${wanted//…/...}" ]; then
        found=$index
        break
      fi
    done
    [ -n "$found" ] || ui_fail "'$wanted' is not in the context menu${path}: $entries"
    # The menu opens with nothing active; a submenu with its first entry.
    # The arrow keys pass over the entries that cannot be chosen.
    [ $level != 0 ] || found=$((found - $(ui_menu_skipped $((found - 1)))))
    [ $level = 0 ] || found=$((found - 1))
    [ "$found" -le 0 ] || xdotool key --delay 80 --repeat "$found" Down
    ui_key Return
    path="$path $wanted"
    level=$((level + 1))
    [ $level = $# ] || ui_sync
  done
}

# ui_logged_menu_choose "logged prefix" "entry": picks an entry of the menu
# just opened that logs its entries on one line after the prefix, an entry
# that cannot be chosen marked " (disabled)" (a drawing sheet tab's
# "Drawing sheet menu: sheet 2: Rename… | Renumber Sheets | …"), with the
# arrow keys by its name, so that a new entry of the menu does not move the
# test to another one. The menu opens with nothing active; the arrow keys
# pass over the disabled entries.
ui_logged_menu_choose() {
  local prefix=$1 wanted=$2 line entries index=0 found="" item
  ui_sync
  line=$(grep -F "$prefix" "$UI_LOG" | tail -1)
  [ -n "$line" ] || ui_fail "no '$prefix' menu logged"
  entries=${line#*"$prefix"}
  IFS='|' read -ra items <<< "$entries"
  for item in "${items[@]}"; do
    item=${item# }
    item=${item% }
    case "$item" in
      *" (disabled)")
        [ "${item% (disabled)}" != "$wanted" ] || ui_fail "'$wanted' is disabled in the menu: $entries"
        continue
        ;;
    esac
    index=$((index + 1))
    # The labels' single ellipsis (mitcad#645) matches three dots too.
    if [ "${item//…/...}" = "${wanted//…/...}" ]; then
      found=$index
      break
    fi
  done
  [ -n "$found" ] || ui_fail "'$wanted' is not in the menu: $entries"
  xdotool key --delay 80 --repeat "$found" Down
  ui_key Return
}

# ui_double_click_logged "text": a double-click at the last "<text> at x,y";
# no place given ends the test as in ui_click_logged.
ui_double_click_logged() {
  local at
  at=$(ui_logged_at "$1") || ui_failed_within "$at"
  xdotool mousemove $at click --repeat 2 --delay 80 1
}

# ui_double_click_expect "text" "logged line" description: a double-click at
# the last "<text> at x,y" that the app answers with the line; when it does
# not, once more, a moment later. Under load xdotool can send the second
# click too late for a double-click (the app sees two clicks), or the first
# click's pick has not reached the selection when the double-click arrives
# (the view picks with its next frame): then the double-click opens nothing,
# and the selection is there for the second one (mitcad#488).
ui_double_click_expect() {
  local attempt
  for attempt in 1 2; do
    ui_mark
    ui_wait_idle
    ui_double_click_logged "$1"
    ui_sync
    ui_crashed && ui_fail "crashed during the double-click on '$1'"
    for _ in $(seq 1 15); do
      grep -qF -- "$2" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && { echo "ok   $3"; return; }
      sleep 0.2
    done
    echo "note: no '$2' after the double-click on '$1' (attempt $attempt)"
    sleep 0.45 # not a double-click with the clicks before
  done
  ui_fail "$3: '$2' not in the log after two double-clicks"
}

# ui_drag_logged "from text" "to text" [dx]: a left drag between two logged
# places; dx moves the end that many pixels right (negative: left).
ui_drag_logged() {
  local fx fy tx ty i at
  at=$(ui_logged_at "$1") || ui_failed_within "$at"
  read -r fx fy <<< "$at"
  at=$(ui_logged_at "$2") || ui_failed_within "$at"
  read -r tx ty <<< "$at"
  tx=$((tx + ${3:-0}))
  ui_apart "$fx" "$fy"
  xdotool mousemove "$fx" "$fy" mousedown 1
  for i in 1 2 3 4 5 6 7 8; do
    xdotool mousemove $((fx + (tx - fx) * i / 8)) $((fy + (ty - fy) * i / 8))
    sleep 0.08
  done
  ui_sync
  xdotool mouseup 1
}

# ui_focus_dialog "title regex": waits for a dialog and gives it the keyboard
# (Xvfb has no window manager to do it); ui_focus_main gives it back. Up to
# 10 s, looking as ui_poll_pause says (mitcad#7589).
UI_DIALOG_TITLE=""
ui_focus_dialog() {
  local dialog="" i
  for i in $(seq 1 65); do
    if [ -n "$UI_INSTANCES" ] && [ -n "$UI_RUNNER" ]; then
      # Several instances (ui_instance): the current one's dialog.
      dialog=$(xdotool search --all --pid "$(ui_app_pid)" --onlyvisible --name "$1" 2> /dev/null | head -1)
    else
      dialog=$(xdotool search --onlyvisible --name "$1" 2> /dev/null | head -1)
    fi
    [ -n "$dialog" ] && break
    ui_poll_pause "$i"
  done
  [ -n "$dialog" ] || ui_fail "no dialog matching '$1'"
  # Its title, for ui_type_text.
  UI_DIALOG_TITLE=$(xdotool getwindowname "$dialog" 2> /dev/null)
  ui_sync "$dialog"
  xdotool windowfocus --sync "$dialog" 2> /dev/null
  ui_sync "$dialog"
}
# ui_focus_replace "file dialog title": Qt's own file dialog (Linux; a
# native one asks in its own words) asks before saving over an existing
# file in a message box with the file dialog's own title ("<name> already
# exists. Do you want to replace it?"). Waits for that box, the second
# visible window of that title (the newer, so the higher window id), and
# gives it the keyboard: Alt+Y replaces the file, Escape returns to the
# file dialog.
ui_focus_replace() {
  local title windows box=""
  title=$(ui_title_regex "$1")
  for _ in $(seq 1 50); do
    if [ -n "$UI_INSTANCES" ] && [ -n "$UI_RUNNER" ]; then
      windows=$(xdotool search --all --pid "$(ui_app_pid)" --onlyvisible --name "$title" 2> /dev/null)
    else
      windows=$(xdotool search --onlyvisible --name "$title" 2> /dev/null)
    fi
    [ "$(printf '%s\n' "$windows" | grep -c .)" -ge 2 ] &&
      box=$(printf '%s\n' "$windows" | sort -n | tail -1) && break
    sleep 0.2
  done
  [ -n "$box" ] || ui_fail "no question in '$1' before replacing an existing file"
  UI_DIALOG_TITLE=$1
  ui_sync "$box"
  xdotool windowfocus --sync "$box" 2> /dev/null
  ui_sync "$box"
}
ui_focus_main() {
  ui_sync
  ui_wait_idle
  xdotool windowfocus --sync "$UI_WINDOW" 2> /dev/null
  ui_sync
}

# ui_main_active: the app's log says its main window is the active window:
# the last of the main window's ("<design> - MitCad") activation lines
# ("Window activated: ...", "Window deactivated: ...", MITCAD_LOG_SHORTCUTS)
# is "activated". (A dialog's lines may come before or after the main
# window's when the activation moves between them; they do not count.)
ui_main_active() {
  local last
  last=$(grep -aE '^Window (activated|deactivated): .* - MitCad' "$UI_LOG" | tail -1)
  [[ $last == "Window activated: "* ]]
}

# ui_key_ready: before a window shortcut's key (Ctrl+N, S, Ctrl+Alt+Y) that
# follows a dialog the app closed itself, a job's progress dialog too: the
# main window has the keyboard and is the app's active window, which Qt
# needs to match a window shortcut. The X focus alone is not enough: Xvfb
# has no window manager, and when a window that had the focus closes the
# server gives it to no window, and a key then reaches the window under the
# pointer, which Qt does not make active: the app answers the sync key and
# the shortcut starts nothing (mitcad#2206: Ctrl+Alt+Y after Save As;
# mitcad#6062: Ctrl+N after a gear whose OK showed the progress dialog for
# 0.2 s). So the main window gets the keyboard (ui_focus_main), and then,
# until the app's log says it is active, once more: the focus is taken from
# it first, as focusing the window that has it already sends no event. The
# log counts only once the app has answered a sync key sent after the focus:
# an app that is busy (20 s after a throated worm's OK) has not handled the
# focus yet, and its last line is an old one. The test exports
# MITCAD_LOG_SHORTCUTS=1 before it starts the app.
ui_key_ready() {
  local attempt answered
  [ "${MITCAD_LOG_SHORTCUTS:-0}" = 1 ] || ui_fail "ui_key_ready needs MITCAD_LOG_SHORTCUTS=1 at the app's start"
  ui_focus_main
  for attempt in 1 2 3; do
    answered=$(grep -c '^Sync [0-9]*$' "$UI_LOG")
    ui_sync
    [ "$(grep -c '^Sync [0-9]*$' "$UI_LOG")" -gt "$answered" ] && break
  done
  for attempt in 1 2 3; do
    for _ in $(seq 1 25); do
      ui_main_active && return 0
      sleep 0.2
    done
    echo "note: the main window is not the active window (attempt $attempt):" \
      "$(grep -aE '^(Window (activated|deactivated)|Focus window|Native Focus(In|Out)): ' "$UI_LOG" | tail -3 | tr '\n' ' ')"
    xdotool windowfocus 1 2> /dev/null # PointerRoot: no window has it
    sleep 0.3
    xdotool windowfocus --sync "$UI_WINDOW" 2> /dev/null
    ui_sync
  done
  ui_fail "the main window did not become the active window for the key"
}

# ui_library_fetched "dialog title regex" [seconds]: after Fetch All (Library
# Sources; Update has ui_library_updated), before the dialog's next key:
# the fetch is over (up to the seconds given, default 30, since the mark) and
# the dialog that asked has the keyboard again. A fetch that takes long
# enough shows the Fetch Libraries progress window, which is modal to that
# dialog and takes the keyboard (mitcad#6204); closed, it leaves the keyboard
# to no window here, as Xvfb has no window manager to hand it back. The
# dialog still gets the keys while the pointer is over it, but it is not
# the active window, so its Alt keys start nothing: Alt+C left Library
# Sources open, and the next command search "did not open" (ui-mount), and
# Alt+S typed an s (ui-browse-components). "Library fetched: ..." comes while
# that window may still show; "Library fetch of <n> source(s): ..." comes
# after it has gone.
ui_library_fetched() {
  ui_expect_new "Library fetch of " "the fetch is over" "${2:-30}"
  ui_focus_dialog "$1"
}

# ui_library_updated "words" [seconds]: after Update in Insert from Library
# (mitcad#6917): its one report at the end, which says these words, closed;
# Insert from Library has the keyboard again.
ui_library_updated() {
  ui_expect_new "Library browser update report: " "Update's report" "${2:-30}"
  ui_expect_new "$1" "the report says: $1"
  ui_focus_dialog '^Update$'
  ui_step "close the report (Return)"      ui_key Return
  ui_focus_dialog '^Insert from Library$'
}

# ui_library_sources url...: these libraries as the only enabled sources
# (Library Sources, the setting libraries/sources), Auto-update off, in place
# of the default source: set-up without clicks. Call it before ui_start_app;
# `mitcad-cli library fetch <url> --libraries "$MITCAD_LIBRARIES_DIR"` then
# fetches one as Update does. The setting is a JSON text in an INI file: a
# value with commas stands in double quotes, and the quotes and backslashes
# in it each take a backslash. The addresses are written as they are: none
# with a quote or a backslash.
ui_library_sources() {
  local url list=""
  for url in "$@"; do
    list+="${list:+,}{\"url\":\"$url\",\"enabled\":true,\"autoUpdate\":false}"
  done
  list=$(printf '%s' "[$list]" | sed 's/["\\]/\\&/g')
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '\n[libraries]\nsources="%s"\n' "$list" >> "$UI_CONFIG/Mitcad/Mitcad.conf"
}

# ui_shown_windows: the titles of the windows on the display, for a failure's
# line: a dialog a test believes closed is named there.
ui_shown_windows() {
  local window name names=""
  for window in $(xdotool search --onlyvisible --name '.' 2> /dev/null); do
    name=$(xdotool getwindowname "$window" 2> /dev/null) || continue
    names+="${names:+, }'$name'"
  done
  echo "${names:-none}"
}

# ui_title_regex "title": a regex that matches exactly that window title.
ui_title_regex() { printf '^%s$' "$(printf '%s' "$1" | sed 's/[][\.*^$+?(){}|]/\\&/g')"; }

# ui_window_title [window]: the main window's title (UI_WINDOW's) without
# the version after "MitCad" (mitcad#1209): "block.mitcad* - MitCad".
ui_window_title() {
  xdotool getwindowname "${1:-$UI_WINDOW}" 2> /dev/null | sed -E "s/$UI_TITLE_PATTERN/ - MitCad/"
}

# ui_typed_since line "prefix"...: the text logged last after that line of
# the log for a typed-in field, in lines "<prefix><text>"
# (MITCAD_LOG_TYPED_TEXT, app/framework/TypedTextLog.hpp), "(nothing
# logged)" if none.
ui_typed_since() {
  local from=$1
  shift
  tail -n +$((from + 1)) "$UI_LOG" | awk -v prefixes="$(printf '%s\n' "$@")" '
    BEGIN { n = split(prefixes, prefix, "\n") }
    { for (i = 1; i <= n; i++) if (prefix[i] != "" && index($0, prefix[i]) == 1) { last = substr($0, length(prefix[i]) + 1); seen = 1 } }
    END { print seen ? last : "(nothing logged)" }'
}

# ui_type_field "dialog title" text: replaces the text of the dialog's field
# that has the keyboard (select all, type) and waits until the app has
# logged exactly that text for it ("File dialog <title>: <text>", "Dialog
# field <title>: <text>"); otherwise (the dialog had not taken the
# keyboard, or a character was lost under load) gives the dialog the
# keyboard again and types once more. No fixed wait (mitcad#102).
ui_type_field() {
  local attempt from typed=""
  for attempt in 1 2; do
    from=$(wc -l < "$UI_LOG")
    ui_key ctrl+a
    xdotool type --delay 20 -- "$2"
    ui_sync
    typed=$(ui_typed_since "$from" "File dialog $1: " "Dialog field $1: ")
    [ "$typed" = "$2" ] && return 0
    echo "note: '$1' has '$typed' after typing '$2' (attempt $attempt)"
    [ "$attempt" = 1 ] && ui_focus_dialog "$(ui_title_regex "$1")"
  done
  ui_fail "typing into '$1': its field has '$typed', not '$2'"
}

# ui_type_text text: ui_type_field in the dialog ui_focus_dialog gave the
# keyboard last.
ui_type_text() { ui_type_field "$UI_DIALOG_TITLE" "$1"; }

# ui_type_path "dialog title" path: a path typed into a file dialog (Qt's
# own, --no-native-dialogs) or another dialog's focused path field, checked
# as ui_type_field does, then Enter. The caller gives the keyboard back
# (ui_focus_main) or goes on in the next dialog.
ui_type_path() {
  ui_focus_dialog "$(ui_title_regex "$1")"
  ui_type_field "$1" "$2"
  ui_key Return
}

# ui_mark; ...; ui_expect_new "text" "description" [seconds]: like
# ui_expect_log, but only lines logged after the mark count; waits up to
# 6 s, or as long as given (slow geometry such as modelled threads). A single
# ellipsis and three dots match each other (mitcad#645).
ui_mark() { UI_MARK=$(wc -l < "$UI_LOG"); }
ui_expect_new() {
  local i=0 busy=0 looks=$((${3:-6} * 5 + 15))
  while [ "$i" -lt "$looks" ]; do
    # Not a pipeline into grep -q: grep stops at the first match, the
    # writer before it then dies of SIGPIPE when more of the log follows,
    # and pipefail (the tests' set -o) made a line found one not found.
    grep -qF -- "${1//…/...}" < <(tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG" | sed "s/…/.../g") &&
      { echo "ok   $2"; return; }
    if ui_wait_busy "$busy"; then
      busy=$((busy + 1))
      continue
    fi
    i=$((i + 1))
    ui_poll_pause "$i"
  done
  ui_fail "$2: '$1' not in the log since the mark"
}

# ui_expect_new_start "text" "description" [seconds]: like ui_expect_new,
# but only a line that starts with the text counts, not one that quotes it
# (the message band's "Message band freed: hint Saved <file> (faded)" of an
# earlier save is no new "Saved <file>").
ui_expect_new_start() {
  local i=0 busy=0 looks=$((${3:-6} * 5 + 15))
  while [ "$i" -lt "$looks" ]; do
    # awk reads the whole input (no SIGPIPE, see ui_expect_new).
    WANT="${1//…/...}" awk 'index($0, ENVIRON["WANT"]) == 1 { found = 1 } END { exit !found }' \
      < <(tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG" | sed "s/…/.../g") &&
      { echo "ok   $2"; return; }
    if ui_wait_busy "$busy"; then
      busy=$((busy + 1))
      continue
    fi
    i=$((i + 1))
    ui_poll_pause "$i"
  done
  ui_fail "$2: no line starting '$1' in the log since the mark"
}

# ui_mark; ...; ui_expect_none [-E] "text" "description": no line logged
# since the mark has the text (-E: matches the pattern); looks once, at once,
# so what would log it has to have ended (ui_sync, a line that comes after).
# Not `tail … | grep -q … && ui_fail`: under the tests' pipefail the SIGPIPE
# described in ui_expect_new makes a line found one not found there, and the
# test passes (mitcad#6474; the light check ui-log-pipes finds that form).
ui_expect_none() {
  local how=-F line
  if [ "$1" = -E ]; then
    how=-E
    shift
  fi
  if line=$(grep "$how" -m 1 -- "${1//…/...}" < <(tail -n +$((${UI_MARK:-0} + 1)) "$UI_LOG" | sed "s/…/.../g")); then
    ui_fail "$2: logged since the mark: $line"
  fi
  echo "ok   $2"
}

# ui_pick_at "text": the screen position of a pick place ("Pick face
# F2.b0/F2:end(r{...}) at x,y") whose line contains the text, among those
# logged last (after the last "Pick places:"; older ones may be stale).
# In the Floating layout a command's card that came after the fit may cover
# the item (the app logs only places clear of the cards, mitcad#1086): then
# the view is fitted once (F6) into the room the cards leave now, as a user
# would, and the places it logs again are read (mitcad#5991).
ui_pick_logged() {
  local start
  start=$(grep -n "Pick places:" "$UI_LOG" | tail -1 | cut -d: -f1)
  tail -n +"${start:-1}" "$UI_LOG" | grep -F "Pick " | grep -F -- "$1" | tail -1 |
    sed -n 's/.* at \([0-9]*\),\([0-9]*\)$/\1 \2/p'
}
ui_pick_at() {
  local at px py lines area i
  at=$(ui_pick_logged "$1")
  area=$(grep -o "View area [0-9]* [0-9]* [0-9]* [0-9]*" "$UI_LOG" | tail -1)
  if [ -z "$at" ] && [ -n "$area" ] && [ "View area $(ui_free_area)" != "$area" ]; then
    echo "note: no place of '$1' clear of the cards; the view fitted (F6) into the room they leave" >&2
    lines=$(wc -l < "$UI_LOG")
    xdotool key --delay 50 F6
    for i in $(seq 1 50); do
      tail -n +$((lines + 1)) "$UI_LOG" | grep -q "^Pick places:" && break
      sleep 0.2
    done
    sleep 0.3
    at=$(ui_pick_logged "$1")
  fi
  [ -n "$at" ] || ui_fail "no pick place logged for '$1'"
  read -r px py <<< "$at"
  echo $((X + px * UI_SCALE)) $((Y + py * UI_SCALE))
}

# ui_click_pick "text": clicks a face, edge or vertex where it was logged.
# No pick place for the text ends the test at this step, with ui_pick_at's
# FAIL line naming the pick (mitcad#3688), not with a click elsewhere.
ui_click_pick() {
  local at
  at=$(ui_pick_at "$1") || ui_failed_within "$at"
  xdotool mousemove $at click 1
}

# ui_drag_from "text" dx dy: a left drag from the last "<text> at x,y" by
# dx, dy pixels (a manipulator's handle: "Manipulator Extrude distance").
ui_drag_from() {
  local fx fy i at
  at=$(ui_logged_at "$1") || ui_failed_within "$at"
  read -r fx fy <<< "$at"
  ui_apart "$fx" "$fy"
  xdotool mousemove "$fx" "$fy" mousedown 1
  for i in 1 2 3 4 5 6 7 8; do
    xdotool mousemove $((fx + $2 * i / 8)) $((fy + $3 * i / 8))
    sleep 0.08
  done
  ui_sync
  xdotool mouseup 1
}

# ui_type_in "Panel <command> input <id>" text: replaces a panel field's
# text (a click in it, select all, type) and waits until the app has logged
# exactly that text for it ("Panel field <id>: <text>"; for a dialog's
# field logged as "<name> at x,y", "Dialog field <title>: <text>");
# otherwise clicks and types once more (mitcad#102).
ui_type_in() {
  local attempt from typed=""
  for attempt in 1 2; do
    from=$(wc -l < "$UI_LOG")
    ui_click_logged "$1"
    ui_sync
    ui_key ctrl+a
    xdotool type --delay 40 -- "$2"
    ui_sync
    if [[ $1 == "Panel "*" input "* ]]; then
      typed=$(ui_typed_since "$from" "Panel field ${1##* input }: ")
    else
      # A field of a dialog: "Dialog field <title>: <text>".
      typed=$(ui_typed_since "$from" "Dialog field ")
      typed=${typed#*: }
    fi
    [ "$typed" = "$2" ] && return 0
    echo "note: '$1' has '$typed' after typing '$2' (attempt $attempt)"
  done
  ui_fail "typing into '$1': it has '$typed', not '$2'"
}

# ui_choose "Panel <command> input <id>" downs: picks the entry that many
# below the current one in a panel's drop-down (negative: above it).
ui_choose() {
  ui_click_logged "$1"
  ui_sync
  if [ "$2" -gt 0 ]; then
    xdotool key --delay 80 --repeat "$2" Down
  elif [ "$2" -lt 0 ]; then
    xdotool key --delay 80 --repeat $((-$2)) Up
  fi
  ui_key Return
}

# ui_choose_text "Panel <command> input <id>" "text": opens a panel's
# drop-down and chooses the entry whose label starts with the text by the
# list's type-ahead, then Enter.
ui_choose_text() {
  ui_click_logged "$1"
  ui_sync
  ui_type_ahead "$2"
  ui_sync
  ui_key Return
}

# ui_picker_choose "Panel <command> input <id>" "Material picker" "name": a
# click on the picker button of the Material or Appearance tool
# (mitcad#1059) opens its picker (a window titled "Material Picker"); the
# name typed in its search, Enter chooses the first entry that contains
# it, which must be that name; the main window has the keyboard again.
ui_picker_choose() {
  local from line title
  from=$(wc -l < "$UI_LOG")
  ui_click_logged "$1"
  for _ in $(seq 1 40); do
    grep -qF "$2 opened: " < <(tail -n +$((from + 1)) "$UI_LOG") && break
    sleep 0.2
  done
  grep -qF "$2 opened: " < <(tail -n +$((from + 1)) "$UI_LOG") || ui_fail "the $2 did not open"
  title="${2% picker} Picker"
  ui_focus_dialog "^$title\$"
  xdotool type --delay 40 -- "$3"
  for _ in $(seq 1 40); do
    line=$(tail -n +$((from + 1)) "$UI_LOG" | grep -F "$2 search: $3, first " | tail -1)
    [ -n "$line" ] && break
    sleep 0.2
  done
  [ "$line" = "$2 search: $3, first $3" ] || ui_fail "the $2 finds '${line##*first }' first for '$3'"
  ui_key Return
  for _ in $(seq 1 40); do
    if grep -qxF "$2 chose: $3" < <(tail -n +$((from + 1)) "$UI_LOG"); then
      ui_focus_main
      echo "ok   $3 chosen in the $2"
      return
    fi
    sleep 0.2
  done
  ui_fail "the $2 did not choose $3"
}

# ui_expect_volume "sed pattern with one \( \) group" expected description
# [tolerance]: the last logged number the pattern captures equals the
# expected volume (relative tolerance, default 1e-6).
ui_expect_volume() {
  local volume="" i
  # Measuring bodies after a feature can take a while: up to 30 s, looking
  # as ui_poll_pause says (mitcad#5989).
  for i in $(seq 1 165); do
    volume=$(sed -n "s/.*$1.*/\\1/p" "$UI_LOG" | tail -1)
    [ -n "$volume" ] && break
    ui_poll_pause "$i"
  done
  [ -n "$volume" ] || ui_fail "$3: no volume logged"
  awk -v v="$volume" -v e="$2" -v t="${4:-1e-6}" 'BEGIN { exit !((v - e) ^ 2 < (t * e) ^ 2 + 1e-4) }' ||
    ui_fail "$3: volume $volume mm3, expected $2"
  echo "ok   $3: $volume mm3"
}

# ui_capture file.png: saves the screen of the test display.
ui_capture() {
  local dump
  dump=$(mktemp /tmp/mitcad-ui.XXXXXX.xwd)
  xwd -root -silent > "$dump" && python3 "$(dirname "${BASH_SOURCE[0]}")/xwd2png.py" "$dump" "$1"
  rm -f "$dump"
}

# ui_update_test_hooks file: ON when the build that made the file (an
# executable in a build folder) reads the update tests' environment
# variables (the CMake option MITCAD_UPDATE_TEST_HOOKS, mitcad#921), OFF
# when it does not; empty when unknown. UI_UPDATE_TEST_HOOKS (a ctest's
# setting) decides first, then the first CMakeCache.txt above the file.
ui_update_test_hooks() {
  local dir
  if [ -n "${UI_UPDATE_TEST_HOOKS:-}" ]; then
    case $UI_UPDATE_TEST_HOOKS in
      ON | on | 1 | TRUE | true | YES | yes) echo ON ;;
      *) echo OFF ;;
    esac
    return 0
  fi
  dir=$(cd "$(dirname "$1")" 2> /dev/null && pwd) || return 0
  while [ -n "$dir" ] && [ "$dir" != / ]; do
    if [ -f "$dir/CMakeCache.txt" ]; then
      if grep -qiE '^MITCAD_UPDATE_TEST_HOOKS:BOOL=(ON|1|TRUE|YES|Y)$' "$dir/CMakeCache.txt"; then echo ON; else echo OFF; fi
      return 0
    fi
    dir=$(dirname "$dir")
  done
  return 0
}

ui_finish() {
  ui_guard_check "during the test"
  # The warning itself, at the start of its line: a test driver's logged
  # step (expect-never 'OCCT view event failed|…') only names it.
  if grep -q "^OCCT view event failed:" "$UI_LOG"; then
    ui_fail "OCCT reported a failed view operation"
  fi
  echo "PASS: $1"
}

# ui_place_on_xy Command: places a part that waits for a pick (mitcad#656:
# Pulley, Gear, Bearing) on the XY plane at the origin: a click on the
# plane while Place On takes picks, then both distances 0 in the panel.
ui_place_on_xy() {
  local at px py
  ui_show_origin
  # The XY plane's last logged place clear of the cards over the view (up to
  # 6 s): one logged while the command's hint in the message band covered
  # the view's foot (none clear then) lies under the band, then under the
  # navigation bar, until the band fades and the places are logged again
  # (mitcad#5991).
  for _ in $(seq 1 30); do
    at=$(grep -o "^Datum xy at [0-9]*,[0-9]*$" "$UI_LOG" | tail -1 | sed 's/.* at \([0-9]*\),\([0-9]*\)$/\1 \2/')
    if [ -n "$at" ]; then
      read -r px py <<< "$at"
      ui_view_covered "$px" "$py" || break
    fi
    sleep 0.2
  done
  ui_mark
  ui_step "Place On: the XY plane"         ui_click_logged "Datum xy"
  ui_expect_new "Place $1: face plane xy, " "placed on the XY plane" 30
  ui_step "Distance 1: 0"                  ui_type_in "Panel $1 input at_offset1" "0"
  ui_step "Distance 2: 0"                  ui_type_in "Panel $1 input at_offset2" "0"
  ui_expect_new "$1 Distance 1: 0 = 0 mm" "Distance 1 typed" 30
  ui_expect_new "$1 Distance 2: 0 = 0 mm" "Distance 2 typed" 30
  ui_expect_new "Preview $1: ok" "previewed at the origin" 30
}

# ui_save_state enabled|disabled description: Save's state as the
# quick-access group logged it last ("Quick access file.save enabled",
# "Quick access file.save disabled: no unsaved changes"; mitcad#1090: Save
# is disabled while an unchanged design has nothing to save), waited for.
ui_save_state() {
  local last=""
  for _ in $(seq 1 30); do
    last=$(grep -F "Quick access file.save " "$UI_LOG" | grep -v -e " at " -e " out of sight" | tail -1)
    case "$1:$last" in
      enabled:*" enabled")
        echo "ok   $2"
        return
        ;;
      disabled:*" disabled: "*)
        echo "ok   $2 (${last#*disabled: })"
        return
        ;;
    esac
    sleep 0.2
  done
  ui_fail "$2: Save is not $1 (last: '$last')"
}

# ui_quick_access_place description line: in a "Floating cards: " or
# "Docked top bar: " line, the title row has no title box (mitcad#1989: the
# window's title and the document tabs show the design's name), and its one
# left group (titleQuickAccess, mitcad#2129) is there at the row's left
# end, before every other part of the row, with the ☰ (titleMenu) inside it
# at its start; the document tabs (titleTabs), when they are there, follow
# it, the row's spacing (6) apart, folded or not.
ui_quick_access_place() {
  local description=$1 line=$2 name xy size x w row_x="" tabs_x="" qa_x="" qa_end="" menu_x="" menu_end=""
  local entries first="" gap
  grep -qE "(^|; )titleBox " <<< "$line" && ui_fail "$description: a title box in the title row: '$line'"
  entries=$(tr ';' '\n' <<< "${line#*; }" | sed 's/^ *//')
  while read -r name xy size; do
    x=${xy%,*}
    w=${size%x*}
    case $name in
      titleRow) row_x=$x ;;
      titleTabs) tabs_x=$x ;;
      titleQuickAccess) qa_x=$x qa_end=$((x + w)) ;;
      titleMenu) menu_x=$x menu_end=$((x + w)) ;;
    esac
  done <<< "$entries"
  [ -n "$qa_x" ] || ui_fail "$description: no left group (titleQuickAccess) in the title row: '$line'"
  [ -n "$row_x" ] && [ $((qa_x - row_x)) -le 12 ] ||
    ui_fail "$description: the left group ($qa_x) is not at the title row's left end ($row_x): '$line'"
  while read -r name xy size; do
    x=${xy%,*}
    case $name in
      titleRow | titleQuickAccess | titleMenu | title) ;;
      title*) [ "$x" -ge "$qa_end" ] || first=$name ;;
    esac
  done <<< "$entries"
  [ -z "$first" ] || ui_fail "$description: $first is not right of the left group (end $qa_end): '$line'"
  [ -n "$menu_x" ] && [ "$menu_x" -ge "$qa_x" ] && [ "$menu_end" -le "$qa_end" ] && [ $((menu_x - qa_x)) -le 8 ] ||
    ui_fail "$description: the ☰ (titleMenu $menu_x..$menu_end) is not first inside the left group ($qa_x..$qa_end): '$line'"
  if [ -n "$tabs_x" ]; then
    gap=$((tabs_x - qa_end))
    [ "$gap" -ge 0 ] && [ "$gap" -le 24 ] ||
      ui_fail "$description: the document tabs ($tabs_x) do not follow the left group (end $qa_end): '$line'"
    echo "ok   $description: no title box; the left group at the row's left end, the ☰ first in it, the document tabs $gap px after it"
  else
    echo "ok   $description: no title box; the left group at the row's left end, the ☰ first in it"
  fi
}

# ui_save_if_changed file: Ctrl+S and "Saved <file>" while Save is enabled;
# while the design has nothing to save (Save disabled, mitcad#1090: an
# undo back to the saved state, a step that changed nothing) the file
# already holds it, and nothing is pressed. For tests that save to read the
# file; ui_save_state checks Save's state itself.
ui_save_if_changed() {
  local last
  ui_sync
  last=$(grep -F "Quick access file.save " "$UI_LOG" | grep -v -e " at " -e " out of sight" | tail -1)
  if [[ $last == *" disabled: "* ]]; then
    echo "ok   nothing to save: $1 holds the design"
    return
  fi
  ui_mark
  ui_key ctrl+s
  # The save's own line: the band's faded notice of an earlier save, logged
  # after the mark, quotes the same words.
  ui_expect_new_start "Saved $1" "saved"
}

# ui_expect_toolbar_panel_painted: after a run that left the Start page
# (mitcad#2031, app/framework/PaintWatch.hpp), the session log says the
# toolbar panel was painted and the window presented a frame with it: a
# "Paint check after the Start page was left:" line with the toolbar panel
# among "painted and presented" and nothing "not painted" or "not
# presented"; and the start-up's "Graphics environment:" line.
ui_expect_toolbar_panel_painted() {
  local line presented found=""
  grep -q '^Graphics environment: session ' "$UI_LOG" || ui_fail "no Graphics environment: line at the start"
  while IFS= read -r line; do
    [[ $line == *"painted and presented: "* ]] || continue
    presented=${line#*painted and presented: }
    presented=${presented%%;*}
    if [[ $presented == *"toolbar panel"* && $line != *"not painted"* && $line != *"not presented"* ]]; then
      found=$line
    fi
  done < <(grep '^Paint check after the Start page was left: ' "$UI_LOG")
  [ -n "$found" ] ||
    ui_fail "the toolbar panel not painted and presented after the Start page: $(grep '^Paint check after the Start page was left: ' "$UI_LOG" | tail -1)"
  echo "ok   the toolbar panel painted and presented after the Start page"
}

# ui_png_size file: "width height" of a PNG image (its IHDR chunk); nothing
# and a non-zero status for a missing file or anything but a PNG. Read here
# rather than with file(1), which a test host need not have: the cluster's
# nodes have none (mitcad#2887).
ui_png_size() {
  python3 -I -c '
import struct, sys
with open(sys.argv[1], "rb") as image:
    head = image.read(24)
if len(head) < 24 or head[:8] != b"\x89PNG\r\n\x1a\n" or head[12:16] != b"IHDR":
    sys.exit(1)
print("%d %d" % struct.unpack(">II", head[16:24]))' "$1" 2> /dev/null
}

# ui_parameters_tab TITLE: the Parameters window's tab of that title shown
# by a click on it (mitcad#4492: User Parameters, Model Parameters, Form,
# Tables; the two parameter tabs share the table, each with its own kind of
# rows, whose places are logged again once the tab shows). The window is
# kept with its tab: when the last tab it showed or opened on is TITLE,
# there is nothing to click and the caller's mark stays; otherwise the mark
# is set before the click.
ui_parameters_tab() {
  local last
  last=$(grep -a -E "^Parameters (tab shown: |opened on the )" "$UI_LOG" | tail -1)
  last=${last#Parameters tab shown: }
  last=${last#Parameters opened on the }
  last=${last% tab}
  if [ "$last" = "$1" ]; then
    echo "ok   the $1 tab is shown already"
    return 0
  fi
  ui_mark
  ui_step "the $1 tab" ui_click_logged "Parameters tab $1"
  ui_expect_new "Parameters tab shown: $1" "the $1 tab"
}

# ui_keyboard_layout LAYOUT: the test display's keyboard layout set to an
# XKB layout (setxkbmap; "ru", "ua", "us"), for a test of a real non-Latin
# layout (mitcad#5001): the keys typed after it (xdotool by the layout's
# keysyms, "Cyrillic_pe" at G's place) reach the app through XTest and Qt's
# xcb key mapping as a person's keyboard's do, with the layout's letter in
# QKeyEvent::key() and the key's XKB keycode in nativeScanCode(). Only on
# the test's own Xvfb display (never the desktop's keymap); status 1, with
# a note, when that or setxkbmap is not there, so the caller skips its
# steps. The app takes the new keymap from the server's notice, before the
# sync key that follows it.
ui_keyboard_layout() {
  if [ "${MITCAD_UI_VISIBLE:-0}" = 1 ] || [ -z "${UI_XVFB_PID:-}" ]; then
    echo "skip the $1 keyboard layout: not on the test's own display"
    return 1
  fi
  if ! command -v setxkbmap > /dev/null; then
    echo "skip the $1 keyboard layout: no setxkbmap (apt-get install x11-xkb-utils)"
    return 1
  fi
  setxkbmap -display "$DISPLAY" -layout "$1" || ui_fail "setxkbmap could not set the $1 keyboard layout"
  ui_sync
  echo "ok   the $1 keyboard layout is set"
}

# ui_drawing_panel_reveal "Drawing panel <name>[ text]": a field of the
# drawing panel's page that the panel logs as "… out of sight" (the page is
# higher than its room: with the 2D drafting's command line under the
# sheet, mitcad#4735, its Drawing settings reach below it at 1280 x 800)
# is wheeled into sight over the page's scroll bar: down, then up once the
# page is at its end (DrawingWorkspace logs its places again after each
# scroll). Nothing for a field in sight, one never logged, a page without a
# scroll bar or a field hidden on the page: the caller then fails on its
# "out of sight" (ui_logged_at) or on its own wait. Also used by tests
# before they wait for a field's place to settle (mitcad#5618).
ui_drawing_panel_reveal() {
  local name=${1% text} last page bar button=5 count i j height inSight scrolled
  ui_sync >&2
  for i in $(seq 1 40); do
    last=$(grep -F -e "$name at " -e "$name out of sight" "$UI_LOG" | tail -1)
    [[ $last == *" out of sight" ]] || return 0
    page=$(grep -E "^Drawing panel page height " "$UI_LOG" | tail -1)
    [[ $page =~ height\ ([0-9]+),\ in\ sight\ ([0-9]+),\ scrolled\ ([0-9]+)$ ]] || return 0
    height=${BASH_REMATCH[1]} inSight=${BASH_REMATCH[2]} scrolled=${BASH_REMATCH[3]}
    if [ "$scrolled" -ge $((height - inSight)) ]; then
      button=4
    elif [ "$button" = 4 ] && [ "$scrolled" -eq 0 ]; then
      return 0
    fi
    bar=$(grep -E "^Drawing panel page bar at [0-9]+,[0-9]+$" "$UI_LOG" | tail -1)
    [[ $bar =~ \ at\ ([0-9]+),([0-9]+)$ ]] || return 0
    count=$(wc -l < "$UI_LOG")
    xdotool mousemove $((X + BASH_REMATCH[1] * UI_SCALE)) $((Y + BASH_REMATCH[2] * UI_SCALE)) sleep 0.08 \
      click "$button"
    for j in $(seq 1 30); do
      grep -qF -- "Drawing panel page height " < <(tail -n +$((count + 1)) "$UI_LOG") && break
      sleep 0.1
    done
    ui_sync >&2
  done
  return 0
}

# ui_clear_design_locks folder: removes the design lock files
# (.<design file>.mitcad-lock, app/files/DesignOwner.cpp) anywhere under a
# folder of the test's own, for a test that opens a design at a fixed path
# (a folder under the build rather than a mktemp one): a run stopped while
# its design was open leaves the lock, and a later run that cannot tell its
# writer is gone (another process id namespace, a reused process id) finds
# the design open elsewhere (mitcad#6030). Call it before the design is
# opened, never while a MitCad of the test holds one there.
ui_clear_design_locks() {
  local lock
  [ -d "$1" ] || return 0
  while IFS= read -r -d '' lock; do
    rm -f -- "$lock" && echo "An earlier run's design lock removed: $lock"
  done < <(find "$1" -name '*.mitcad-lock' \( -type f -o -type l \) -print0 2> /dev/null)
  return 0
}

# A drawing's sheet (mitcad#6207). Its place comes from the app's "Drawing
# sheet origin x,y zoom z", which is not rounded, as the test driver's
# drawing-sheet-click takes it: "Drawing sheet view", logged just before it,
# gives the sheet's points in whole pixels, and a place worked out from
# those is off by a millimetre or more far from the sheet's corner.
# ui_sheet_place: "x y zoom", where the sheet's (0, 0) is in the window and
# the window pixels per sheet mm.
ui_sheet_place() {
  local place
  place=$(grep -oE "Drawing sheet origin -?[0-9.]+,-?[0-9.]+ zoom [0-9.]+" "$UI_LOG" | tail -1)
  [ -n "$place" ] || ui_fail "the app did not log the drawing's sheet"
  awk '{ split($4, o, ","); print o[1], o[2], $6 }' <<< "$place"
}

# ui_sheet_at x y: the screen position of a sheet point (mm).
ui_sheet_at() {
  local place
  place=$(ui_sheet_place) || ui_failed_within "$place"
  awk -v place="$place" -v x="$1" -v y="$2" -v wx="$X" -v wy="$Y" -v s="$UI_SCALE" 'BEGIN {
    split(place, p, " ")
    printf "%d %d\n", wx + (p[1] + x * p[3]) * s + 0.5, wy + (p[2] - y * p[3]) * s + 0.5 }'
}

# ui_sheet_from x y dx dy: the screen position dx, dy sheet mm (y up) from a
# screen position (a logged place's, ui_logged_at).
ui_sheet_from() {
  local place
  place=$(ui_sheet_place) || ui_failed_within "$place"
  awk -v place="$place" -v x="$1" -v y="$2" -v dx="$3" -v dy="$4" -v s="$UI_SCALE" 'BEGIN {
    split(place, p, " ")
    printf "%d %d\n", x + dx * p[3] * s + 0.5, y - dy * p[3] * s + 0.5 }'
}
