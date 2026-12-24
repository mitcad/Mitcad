#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewGlState.hpp
# check-all sources: app/DocumentFrame.cpp app/WindowManager.cpp app/framework/TestDriverDocuments.cpp
# check-all sources: app/framework/TestDriverViewPixels.cpp app/framework/TestDriverNativeWindows.cpp app/MainWindowStart.cpp
# check-all sources: app/framework/DisplayPlatform.cpp app/framework/GraphicsStart.cpp
# check-all sources: tools/ui-scripts/document-tab-close-view.mitcad-ui
# check-all here only: NVIDIA's driver, Weston and XWayland are on the check's own machine, not on the nodes
# Closing a design's tab under XWayland, as the report of mitcad#5171 ran
# (Linux, NVIDIA's driver, a Wayland session with QT_QPA_PLATFORM=xcb): the
# remaining design's 3D view was left black or garbled. The shared input
# script tools/ui-scripts/document-tab-close-view.mitcad-ui closes tabs (a
# tab's ×, a middle click, the tab menu's Close, File › Close, the current
# tab and others, a design moved to a new window and dropped back, the last
# design closed to the Start page) and checks after each the view's own
# picture (expect-view-image), its OpenGL state at its first frame after
# the close (the "first frame after 3D view N let go of its OpenGL
# context" line) and the screen as the X server shows it
# (expect-screen-shows-view, a picture of the window each time).
#
# Never on the desktop: a headless Weston of the test's own (its socket in
# the test's folder under build/, no DISPLAY) and a rootful XWayland in it
# on a display number of the test's own; MitCad runs on that X display
# with Qt's xcb platform. Where the machine has NVIDIA's driver with its
# kernel module and its libraries of one version, Weston draws with its GL
# renderer on NVIDIA's EGL, XWayland's glamor on NVIDIA's GBM, and MitCad
# with NVIDIA's EGL (__EGL_VENDOR_LIBRARY_FILENAMES names NVIDIA's vendor
# file): the reporter's path. Elsewhere, or when the compositor does not
# start on NVIDIA's EGL, Weston draws with its software renderer and
# MitCad with Mesa's: the XWayland path without NVIDIA, said in a note.
#
# The designs: the reporter's design (the private test files'
# MITCAD_MITCAD_REPORTED/cloud-1996, the archive 00c7c6d7 with the design
# 9af063f9) in its project's folder and copies of it, first … sixth.mitcad
# for the script. Without the test files the test notes so and exits 77
# (skipped).
#
# The script runs once for each way the 3D view draws here:
#   egl  MitCad's default on X11, Qt's EGL integration, as the reporter
#        started it. Where that cannot draw a window (NVIDIA's driver under
#        XWayland, mitcad#2292) the graphics check starts MitCad again on
#        GLX, and its Display platform line says so;
#   glx  QT_XCB_GL_INTEGRATION=xcb_glx, each view in an EGL context of its
#        own, read back into the window. Left out, with a note, when the
#        egl run was started again on GLX and drew that way: the same
#        drawing a second time was half of the test's time (mitcad#6430).
#        tools/ui-document-tab-close-view-test.sh has the start with the
#        variable already set, and its Display platform line.
# Each run prints the X display's EGL and GLX renderers, MitCad's Display
# platform and OpenGL renderer lines, the first-frame state lines and the
# screen checks. When a run drew with NVIDIA's driver, or failed, the
# pictures of the screen after each close (screen-0 before the closes,
# screen-1 … screen-11 after them), the application's log and the
# compositor's and XWayland's logs are kept in MITCAD_UI_LOG_DIR as
# ui-document-tab-close-view-xwayland.<run>.*; a failed run keeps each
# picture's view frame (-frame.png) too.
#
# Usage: tools/ui-document-tab-close-view-xwayland-test.sh [egl|glx]
#   Without an argument the egl run, then the glx run unless egl drew that
#   way already; a run named here always runs.
# Without Weston or XWayland (apt-get install weston xwayland) the test
# notes so and exits 77: check-all counts it as skipped, not passed, and
# its header line "check-all here only" keeps it off the cluster nodes,
# which have neither XWayland nor an NVIDIA card. A check-all from before
# that line (a check pinned to an older one) still sends it to a node in its
# first round and counts 77 as a failure there; it then runs it again on its
# own machine after the others, the run that counts. The skip line names the
# machine, so the log shows where it landed.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
RUNS="egl glx"
case "${1:-}" in
'') ;;
egl | glx) RUNS=$1 ;;
*)
  echo "usage: $0 [egl|glx]" >&2
  exit 2
  ;;
esac
. "$here/ui-test-lib.sh"

TITLE='UI closing a design tab keeps the other 3D views under XWayland'
if ! command -v weston > /dev/null || ! command -v Xwayland > /dev/null; then
  echo "skipped: Weston or XWayland is not installed on $(hostname 2> /dev/null || echo this machine)" \
    "(apt-get install weston xwayland): XWayland not tested"
  exit 77
fi

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-document-tab-close-view-xwayland.XXXXXX")
WESTON_PID=""
XWAYLAND_PID=""
stop_compositor() {
  if [ -n "$XWAYLAND_PID" ]; then
    kill "$XWAYLAND_PID" 2> /dev/null
    wait "$XWAYLAND_PID" 2> /dev/null
  fi
  XWAYLAND_PID=""
  UI_XVFB_PID=""
  if [ -n "$WESTON_PID" ]; then
    kill "$WESTON_PID" 2> /dev/null
    wait "$WESTON_PID" 2> /dev/null
  fi
  WESTON_PID=""
}
trap 'ui_cleanup; stop_compositor; rm -rf -- "${work:?}"' EXIT

# The reporter's design, in its project's folder (the archive holds the
# project's .mitcad/project.json and the design's folder).
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-1996"
project=$work/project
mkdir -p "$project"
for candidate in "$reported"/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 00c7c6d7 ]; then
    (cd "$project" && cmake -E tar xf "$candidate") || ui_fail 'the reported archive was not unpacked'
    break
  fi
done
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 9af063f9 ] && { design=$candidate; break; }
done < <(find "$project" "$reported" -name '*.mitcad' -type f 2> /dev/null | sort)
# The test files have the report's folder: a design not found there is a
# failure, not a skip, so that the test cannot pass unseen when the filed
# archive is renamed or replaced.
if [ -z "$design" ] && [ -n "$(find "$reported" -maxdepth 1 -type f \( -name '*.zip' -o -name '*.mitcad' \) 2> /dev/null)" ]; then
  ui_fail "the test files' folder of the report holds neither the archive 00c7c6d7 nor the design 9af063f9"
fi
if [ -z "$design" ]; then
  echo "skipped: the reported design of the private test files is not here (MITCAD_MITCAD_REPORTED/cloud-1996)"
  exit 77
fi
# The script's designs beside the reported one, in the project's folder.
designs=$(dirname "$design")
case $designs in
"$project"/*) ;;
*)
  designs=$project/designs
  mkdir -p "$designs"
  ;;
esac
for name in first second third fourth fifth sixth; do
  cp "$design" "$designs/$name.mitcad" || ui_fail "the design could not be copied"
done
echo "ok   the reported design 9af063f9 and five copies in its project's folder"

# NVIDIA's driver: its EGL vendor file, and its kernel module of the same
# version as its user libraries (after a driver update without a restart
# NVIDIA's EGL refuses to start).
nvidia_vendor=""
for candidate in /usr/share/glvnd/egl_vendor.d/10_nvidia.json /etc/glvnd/egl_vendor.d/10_nvidia.json; do
  if [ -f "$candidate" ]; then
    nvidia_vendor=$candidate
    break
  fi
done
mesa_vendor=""
for candidate in /usr/share/glvnd/egl_vendor.d/50_mesa.json /etc/glvnd/egl_vendor.d/50_mesa.json; do
  if [ -f "$candidate" ]; then
    mesa_vendor=$candidate
    break
  fi
done
nvidia_module=$(head -1 /proc/driver/nvidia/version 2> /dev/null | grep -oE '[0-9]+\.[0-9]+(\.[0-9]+)?' | head -1)
nvidia_library=""
for candidate in /usr/lib/x86_64-linux-gnu/libEGL_nvidia.so.*.* /usr/lib64/libEGL_nvidia.so.*.* /usr/lib/libEGL_nvidia.so.*.*; do
  if [ -f "$candidate" ]; then
    nvidia_library=${candidate##*/libEGL_nvidia.so.}
    break
  fi
done
nvidia=0
if [ -z "$nvidia_module" ]; then
  nvidia_note="no NVIDIA kernel module is loaded"
elif [ -z "$nvidia_vendor" ] || [ -z "$nvidia_library" ]; then
  nvidia_note="NVIDIA's EGL library or its vendor file is not installed"
elif [ "$nvidia_module" != "$nvidia_library" ]; then
  nvidia_note="NVIDIA's kernel module $nvidia_module and its libraries $nvidia_library differ (a restart is due)"
else
  nvidia=1
  nvidia_note="NVIDIA's driver $nvidia_module"
fi
echo "note: $nvidia_note"

# The compositor's runtime folder (mode 0700, as Wayland wants it): its
# socket is $runtime/wl-0.
runtime=$work/runtime
mkdir -p -m 700 "$runtime"
# The kiosk shell where Weston has it: XWayland's window fills the output,
# so that the compositor shows it and asks it for frames.
shell=desktop
for candidate in /usr/lib/x86_64-linux-gnu/weston /usr/lib64/weston /usr/lib/weston; do
  [ -f "$candidate/kiosk-shell.so" ] && shell=kiosk
done

# start_weston renderer vendor-file: a headless Weston with that renderer
# (gl, pixman), EGL through that vendor only (none: glvnd's choice). False
# when it did not start.
start_weston() {
  local renderer=$1 vendor=$2
  : > "$work/weston.log"
  (
    export XDG_RUNTIME_DIR=$runtime
    unset DISPLAY WAYLAND_DISPLAY LIBGL_ALWAYS_SOFTWARE __EGL_VENDOR_LIBRARY_DIRS __EGL_VENDOR_LIBRARY_FILENAMES
    [ -n "$vendor" ] && export __EGL_VENDOR_LIBRARY_FILENAMES=$vendor
    exec weston --backend=headless --renderer="$renderer" --width=1600 --height=1000 --socket=wl-0 \
      --idle-time=0 --no-config --shell="$shell" --log="$work/weston.log"
  ) > /dev/null 2>&1 &
  WESTON_PID=$!
  for _ in $(seq 1 100); do
    [ -S "$runtime/wl-0" ] && kill -0 "$WESTON_PID" 2> /dev/null && return 0
    kill -0 "$WESTON_PID" 2> /dev/null || break
    sleep 0.1
  done
  kill "$WESTON_PID" 2> /dev/null
  wait "$WESTON_PID" 2> /dev/null
  WESTON_PID=""
  return 1
}

# start_xwayland vendor-file: a rootful XWayland in the compositor, on the
# first display number no live X server holds (as ui_start_display does
# for Xvfb); DISPLAY then names it. False when it did not start.
start_xwayland() {
  local vendor=$1 number owner
  for number in $(seq 90 189); do
    owner=$(ui_lock_owner "$number")
    [ -n "$owner" ] && kill -0 "$owner" 2> /dev/null && continue
    (
      export XDG_RUNTIME_DIR=$runtime WAYLAND_DISPLAY=wl-0
      unset DISPLAY LIBGL_ALWAYS_SOFTWARE __EGL_VENDOR_LIBRARY_DIRS __EGL_VENDOR_LIBRARY_FILENAMES
      [ -n "$vendor" ] && export __EGL_VENDOR_LIBRARY_FILENAMES=$vendor
      exec Xwayland ":$number" -geometry 1600x1000 -noreset -nolisten tcp
    ) > "$work/xwayland.log" 2>&1 &
    XWAYLAND_PID=$!
    for _ in $(seq 1 300); do
      kill -0 "$XWAYLAND_PID" 2> /dev/null || break # the number was taken
      if [ "$(ui_lock_owner "$number")" = "$XWAYLAND_PID" ] && DISPLAY=":$number" xdpyinfo > /dev/null 2>&1; then
        export DISPLAY=":$number"
        # ui_cleanup stops it with the application.
        UI_XVFB_PID=$XWAYLAND_PID
        return 0
      fi
      sleep 0.1
    done
    kill "$XWAYLAND_PID" 2> /dev/null
    wait "$XWAYLAND_PID" 2> /dev/null
    XWAYLAND_PID=""
  done
  return 1
}

# The compositor and XWayland on NVIDIA's EGL where the machine has it,
# else with the software renderer and Mesa.
vendor=""
compositor=""
if [ "$nvidia" = 1 ]; then
  if start_weston gl "$nvidia_vendor"; then
    if start_xwayland "$nvidia_vendor"; then
      vendor=$nvidia_vendor
      compositor="Weston's GL renderer on NVIDIA's EGL"
    else
      echo "note: XWayland did not start in Weston on NVIDIA's EGL:"
      tail -5 "$work/xwayland.log"
      stop_compositor
    fi
  else
    echo "note: Weston's GL renderer did not start on NVIDIA's EGL:"
    tail -5 "$work/weston.log"
  fi
fi
if [ -z "$compositor" ]; then
  start_weston pixman "" || { tail -20 "$work/weston.log"; ui_fail "Weston did not start"; }
  start_xwayland "" || { tail -20 "$work/xwayland.log"; ui_fail "XWayland did not start in Weston"; }
  compositor="Weston's software renderer"
  vendor=$mesa_vendor
  export LIBGL_ALWAYS_SOFTWARE=1
fi
echo "ok   Weston $(weston --version 2> /dev/null | awk '{print $2}'), headless, $compositor, $shell shell; rootful XWayland on $DISPLAY"
grep -m 3 -E 'EGL vendor|GL renderer|GL version' "$work/weston.log" | sed 's/^/     weston: /'
grep -m 3 -iE 'glamor|dri3|EGL' "$work/xwayland.log" | sed 's/^/     xwayland: /'

# The X display's EGL and GLX as a client sees them.
unset __EGL_VENDOR_LIBRARY_DIRS GALLIUM_DRIVER MESA_D3D12_DEFAULT_ADAPTER_NAME
if [ -n "$vendor" ]; then
  export __EGL_VENDOR_LIBRARY_FILENAMES=$vendor
else
  unset __EGL_VENDOR_LIBRARY_FILENAMES
fi
if command -v eglinfo > /dev/null; then
  eglinfo -B -p x11 > "$work/eglinfo.txt" 2>&1
  grep -m 3 -E 'EGL vendor string|OpenGL (core profile |compatibility profile )?renderer' "$work/eglinfo.txt" |
    sed 's/^ */     X11 EGL: /'
fi
if command -v glxinfo > /dev/null; then
  glxinfo -B > "$work/glxinfo.txt" 2>&1
  grep -m 2 -E 'OpenGL vendor string|OpenGL renderer string' "$work/glxinfo.txt" | sed 's/^ */     GLX: /'
fi

export MITCAD_TEST_WORK=$designs
export MITCAD_CRASH_DIR=$work/crashes
mkdir -p "$MITCAD_CRASH_DIR"
export MITCAD_TEST_INPUT=$here/ui-scripts/document-tab-close-view.mitcad-ui
export QT_QPA_PLATFORM=xcb
unset MITCAD_WAYLAND MITCAD_TEST_GL_OTHER_VIEW_GONE MITCAD_TEST_GL_RESET MITCAD_TEST_GL_FAILURE
unset QT_XCB_GL_INTEGRATION MITCAD_GRAPHICS_FALLBACK MITCAD_GRAPHICS_RESTARTS MITCAD_GRAPHICS_TRIED
# The script reads none of the datums' places, which cost trial picks after
# each open and each camera rest that a user's window never makes.
export MITCAD_LOG_DATUM_PLACES=0

# keep_run mode why: the run's pictures and logs in MITCAD_UI_LOG_DIR (the
# frames too when it failed).
keep_run() {
  local mode=$1 why=$2 kept picture base
  [ -n "${MITCAD_UI_LOG_DIR:-}" ] || return 0
  mkdir -p "$MITCAD_UI_LOG_DIR"
  base=$MITCAD_UI_LOG_DIR/$(basename "$0" .sh)
  base=${base%-test}.$mode
  kept=0
  for picture in "$designs"/screen-*.png; do
    [ -f "$picture" ] || continue
    case $picture in
    *-frame.png) [ "$why" = failed ] || continue ;;
    esac
    cp -f "$picture" "$base.$(basename "$picture")" && kept=$((kept + 1))
  done
  ui_keep_log "$UI_LOG" "$mode"
  cp -f "$work/weston.log" "$base.weston.log" 2> /dev/null
  cp -f "$work/xwayland.log" "$base.xwayland.log" 2> /dev/null
  echo "kept ($why): $kept pictures of the screen and the logs as $base.*"
}

# run_fail mode message: the run's pictures and logs kept, then the failure.
run_fail() {
  keep_run "$1" failed
  ui_fail "$1: $2"
  exit 1
}

# run egl|glx: the script once, with its checks.
run() {
  local mode=$1 status renderer platform started=$SECONDS
  echo "--- $mode"
  if [ "$mode" = glx ]; then
    export QT_XCB_GL_INTEGRATION=xcb_glx
  else
    unset QT_XCB_GL_INTEGRATION
  fi
  rm -f "$designs"/screen-*.png
  ui_now_ms
  MITCAD_TEST_LAUNCHED_MS=$UI_NOW_MS ui_exec_app "$UI_APP" --no-recovery --ui=qt --no-mcp --chrome=floating \
    --open "$designs/first.mitcad" > "$UI_LOG" 2>&1 &
  UI_RUNNER=$!
  for _ in $(seq 1 1800); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && run_fail "$mode" "the driver timed out"
  wait "$UI_RUNNER"
  status=$?
  UI_RUNNER=""
  platform=$(grep -m 1 '^Display platform: ' "$UI_LOG")
  renderer=$(grep -m 1 '^OpenGL renderer: ' "$UI_LOG")
  echo "     ${platform:-no Display platform line}"
  echo "     ${renderer:-no OpenGL renderer line}"
  grep -m 1 '3D view: drawn in its own EGL context and read back into the window' "$UI_LOG" | sed 's/^/     /'
  grep -E '^3D view [0-9]+: (closed after|first frame after)|^3D view: graphics reset detected|^Screen shows the view: ' \
    "$UI_LOG" | sed 's/^/     /'
  if grep -Eq '^TestDriver: FAIL([[:space:]]|$)' "$UI_LOG"; then
    grep -E '^TestDriver: FAIL' "$UI_LOG"
    run_fail "$mode" "a step failed"
  fi
  grep -Eq '^TestDriver: quit' "$UI_LOG" || run_fail "$mode" "the script did not reach its quit"
  [ "$status" = 0 ] || run_fail "$mode" "the app did not quit cleanly (status $status)"
  if compgen -G "$MITCAD_CRASH_DIR/*.crash" > /dev/null; then
    ls -l "$MITCAD_CRASH_DIR"
    run_fail "$mode" "a crash report was written"
  fi
  if [ "$mode" = glx ]; then
    grep -Eq '^Display platform: xcb [(].*; OpenGL through xcb_glx [(]QT_XCB_GL_INTEGRATION[)]' "$UI_LOG" ||
      run_fail "$mode" "the Display platform line does not name the integration set before the start"
  fi
  [ "$(grep -c 'its OpenGL resources let go in its own context$' "$UI_LOG")" -ge 6 ] ||
    run_fail "$mode" "fewer than six closed views let go in their own context"
  [ "$(grep -c '^Screen shows the view: ' "$UI_LOG")" -ge 12 ] ||
    run_fail "$mode" "fewer than twelve screen checks were logged"
  # Started again on GLX and drawn in the view's own EGL context: the glx
  # run's drawing.
  if [ "$mode" = egl ] &&
    grep -Eq '^Display platform: xcb [(].*; OpenGL through xcb_glx [(]QT_XCB_GL_INTEGRATION[)]; started again after the graphics check failed on ' "$UI_LOG" &&
    grep -q '3D view: drawn in its own EGL context and read back into the window' "$UI_LOG"; then
    EGL_DREW_ON_GLX=1
  fi
  if [[ $renderer == *NVIDIA* ]]; then
    REACHED="$REACHED $mode"
    keep_run "$mode" "drawn with NVIDIA's driver"
  fi
  echo "ok   $mode: six tabs closed (×, middle click, tab menu, File › Close), a design moved to a new window and back, the last one closed to the Start page, under XWayland: the remaining views drew the same pictures, on the screen too ($((SECONDS - started)) s)"
}

REACHED=""
EGL_DREW_ON_GLX=0
for mode in $RUNS; do
  if [ "$mode" = glx ] && [ "$EGL_DREW_ON_GLX" = 1 ]; then
    echo "note: glx left out: the egl run was started again on GLX and drew each view in its own EGL context, as glx does"
    continue
  fi
  run "$mode"
done
unset QT_XCB_GL_INTEGRATION
if [ -n "$REACHED" ]; then
  ui_finish "$TITLE (NVIDIA's driver:$REACHED)"
else
  echo "note: no run drew with NVIDIA's driver ($nvidia_note; $compositor): the XWayland path only"
  ui_finish "$TITLE (without NVIDIA's driver)"
fi
