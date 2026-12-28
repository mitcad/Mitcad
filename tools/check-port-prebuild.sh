#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# tools/port-prebuild.sh without vcpkg (mitcad#4806; the ctest
# repo.port-prebuild): a stand-in cmake on PATH records its arguments and
# environment and prints the lines vcpkg's manifest install prints when it
# builds OCCT's port, restores it from the binary cache or finds it
# installed already, or fails. Checked:
#
# - the configure: the checkout's preset (dev unless --preset), the CMake
#   folder build/port-prebuild, MITCAD_VCPKG_PORTS_ONLY, the prebuild's own
#   installed folder and vcpkg work folders, ccache's base folder;
# - --draw: MITCAD_OCCT_DRAW and a CMake folder of its own, and neither
#   without it;
# - the line it prints for each outcome, and its exit status: 0, 1 when the
#   configure fails, 2 for a checkout without MITCAD_VCPKG_PORTS_ONLY,
#   3 with --no-wait while another prebuild holds the lock;
# - the lock: flock(1) where there is one, and the mkdir folder lock (the
#   only one where there is no flock, as on macOS) everywhere.
#
# Usage: tools/check-port-prebuild.sh [DIR]
#   its scratch files in DIR, overwritten by each run (default
#   build/port-prebuild-self-test).
set -u

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
WORK=${1:-$ROOT/build/port-prebuild-self-test}
mkdir -p "$WORK/bin" "$WORK/tree" "$WORK/old-tree" "$WORK/cache" || exit 2
WORK=$(cd "$WORK" && pwd)
failures=0

# A checkout: what the tool looks for.
printf 'option(MITCAD_OCCT_DRAW "" OFF)\noption(MITCAD_VCPKG_PORTS_ONLY "" OFF)\n' > "$WORK/tree/CMakeLists.txt"
printf '{}\n' > "$WORK/tree/vcpkg.json"
# One from before mitcad#4806.
printf 'project(Old)\n' > "$WORK/old-tree/CMakeLists.txt"
printf '{}\n' > "$WORK/old-tree/vcpkg.json"
# One from before mitcad#7077.
mkdir -p "$WORK/no-draw-tree"
printf 'option(MITCAD_VCPKG_PORTS_ONLY "" OFF)\n' > "$WORK/no-draw-tree/CMakeLists.txt"
printf '{}\n' > "$WORK/no-draw-tree/vcpkg.json"

# The stand-in cmake: its folder, arguments and CCACHE_BASEDIR into
# $WORK/args, then vcpkg's lines for CASE.
cat > "$WORK/bin/cmake" << 'EOF'
#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
{ pwd; printf '%s\n' "$@"; echo "CCACHE_BASEDIR=${CCACHE_BASEDIR:-}"; } > "$WORK/args"
echo "-- Running vcpkg install"
case $CASE in
  built)
    echo "The following packages will be rebuilt:"
    echo "    opencascade[core,freetype]:x64-linux-dynamic@8.0.1#6 -- /src/third_party/vcpkg-ports/opencascade"
    echo "Restored 0 package(s) from /home/u/.cache/vcpkg/archives in 1.99 ms. Use --debug to see more details."
    echo "Removing 1/2 opencascade:x64-linux-dynamic"
    echo "Elapsed time to handle opencascade:x64-linux-dynamic: 914 ms"
    echo "Installing 2/2 opencascade[core,freetype]:x64-linux-dynamic@8.0.1#6..."
    echo "Building opencascade[core,freetype]:x64-linux-dynamic@8.0.1#6..."
    echo "Elapsed time to handle opencascade:x64-linux-dynamic: 3.9 min"
    ;;
  restored)
    echo "Restored 1 package(s) from /home/u/.cache/vcpkg/archives in 9.1 s. Use --debug to see more details."
    echo "Elapsed time to handle opencascade:x64-linux-dynamic: 1.4 s"
    echo "Installing 2/2 opencascade[core,freetype]:x64-linux-dynamic@8.0.1#6..."
    echo "Elapsed time to handle opencascade:x64-linux-dynamic: 392 ms"
    ;;
  installed)
    echo "The following packages are already installed:"
    echo "    opencascade[core,freetype]:x64-linux-dynamic@8.0.1#6"
    ;;
  fail)
    echo "error: building opencascade:x64-linux-dynamic failed with: BUILD_FAILED"
    exit 1
    ;;
esac
echo "-- MITCAD_VCPKG_PORTS_ONLY: vcpkg's ports are installed; MitCad's build is not configured"
EOF
chmod +x "$WORK/bin/cmake"

# run CASE [ARGS...]: the tool on the checkout; its output in $WORK/out,
# its exit status in $status.
run() {
  local case=$1
  shift
  : > "$WORK/args"
  CASE=$case WORK=$WORK PATH="$WORK/bin:$PATH" MITCAD_PORT_PREBUILD_DIR="$WORK/cache" \
    bash "$ROOT/tools/port-prebuild.sh" "$@" > "$WORK/out" 2>&1
  status=$?
}
fail() {
  echo "FAIL: $1"
  sed 's/^/  | /' "$WORK/out"
  failures=$((failures + 1))
}
expect() { # expect CASE STATUS PATTERN: the status and a line of the output
  if [ "$status" != "$2" ]; then
    fail "$1: exit $status, expected $2"
  elif ! grep -qE "$3" "$WORK/out"; then
    fail "$1: no line matching '$3'"
  fi
}
has_arg() { # has_arg CASE LINE: the stand-in cmake got this argument line
  grep -qxF -- "$2" "$WORK/args" || { fail "$1: cmake had no argument '$2'"; sed 's/^/  args: /' "$WORK/args"; }
}

run built "$WORK/tree"
expect built 0 "^port-prebuild: OCCT's port chain built \(3\.9 min\) and stored in vcpkg's binary cache"
[ "$(head -n 1 "$WORK/args")" = "$WORK/tree" ] || fail "built: cmake did not run in the checkout"
has_arg built --preset
has_arg built dev
has_arg built -B
has_arg built "$WORK/tree/build/port-prebuild"
has_arg built -DMITCAD_VCPKG_PORTS_ONLY=ON
has_arg built "-DVCPKG_INSTALLED_DIR=$WORK/cache/installed"
has_arg built "-DVCPKG_INSTALL_OPTIONS=--x-buildtrees-root=$WORK/cache/buildtrees;--x-packages-root=$WORK/cache/packages"
has_arg built "CCACHE_BASEDIR=$WORK/cache"
grep -q MITCAD_OCCT_DRAW "$WORK/args" && fail "built: MITCAD_OCCT_DRAW given without --draw"
[ -s "$WORK/tree/build/port-prebuild/port-prebuild.log" ] || fail "built: no port-prebuild.log in the CMake folder"

run built --draw "$WORK/tree"
expect draw 0 "^port-prebuild: OCCT's port chain built"
has_arg draw -DMITCAD_OCCT_DRAW=ON
has_arg draw -DMITCAD_VCPKG_PORTS_ONLY=ON
has_arg draw "$WORK/tree/build/port-prebuild-draw"
[ -s "$WORK/tree/build/port-prebuild-draw/port-prebuild.log" ] || fail "draw: no port-prebuild.log in its CMake folder"

run built --draw "$WORK/no-draw-tree"
expect no-draw-tree 2 "has no MITCAD_OCCT_DRAW"
[ ! -s "$WORK/args" ] || fail "no-draw-tree: cmake ran"

run restored --preset linux-debug "$WORK/tree"
expect restored 0 "^port-prebuild: OCCT's port chain was in vcpkg's binary cache already \(restored\)"
has_arg restored linux-debug

run installed "$WORK/tree"
expect installed 0 "^port-prebuild: OCCT's port chain was installed here already"

run fail "$WORK/tree"
expect fail 1 "^port-prebuild: the configure failed"
grep -q "BUILD_FAILED" "$WORK/out" || fail "fail: the end of the log is not printed"

run built "$WORK/old-tree"
expect old-tree 2 "has no MITCAD_VCPKG_PORTS_ONLY"
[ ! -s "$WORK/args" ] || fail "old-tree: cmake ran"

run built --no-such-option "$WORK/tree"
expect usage 2 "port-prebuild.sh"

# Another prebuild holds the lock: --no-wait leaves at once. flock's lock
# where there is flock (macOS has none: the folder lock below, which the tool
# takes there).
if command -v flock > /dev/null 2>&1; then
  exec 8> "$WORK/cache/lock"
  flock 8
  run built --no-wait "$WORK/tree"
  exec 8>&-
  expect busy 3 "^port-prebuild: another prebuild runs"
  [ ! -s "$WORK/args" ] || fail "busy: cmake ran"
fi

# The folder lock (MITCAD_PORT_PREBUILD_LOCK=mkdir; the only one where there
# is no flock): released at the end, busy while a running process holds it,
# taken over from a process that is gone.
export MITCAD_PORT_PREBUILD_LOCK=mkdir
lockdir=$WORK/cache/lock.d
rm -rf "$lockdir"
run built "$WORK/tree"
expect folder-lock 0 "^port-prebuild: OCCT's port chain built"
[ ! -e "$lockdir" ] || fail "folder-lock: $lockdir left behind"

mkdir "$lockdir" && echo $$ > "$lockdir/pid"
run built --no-wait "$WORK/tree"
expect folder-busy 3 "^port-prebuild: another prebuild runs \($lockdir\)"
[ ! -s "$WORK/args" ] || fail "folder-busy: cmake ran"
[ "$(cat "$lockdir/pid" 2> /dev/null)" = "$$" ] || fail "folder-busy: the holder's lock was changed"

(exit 0) &
gone=$!
wait "$gone"
echo "$gone" > "$lockdir/pid"
run built --no-wait "$WORK/tree"
expect folder-stale 0 "^port-prebuild: taking over the lock of a prebuild that is gone \(process $gone\)"
grep -q "^port-prebuild: OCCT's port chain built" "$WORK/out" || fail "folder-stale: the configure did not run"
[ ! -e "$lockdir" ] || fail "folder-stale: $lockdir left behind"
rm -rf "$lockdir"
unset MITCAD_PORT_PREBUILD_LOCK

if [ "$failures" -gt 0 ]; then
  echo "port-prebuild: $failures check(s) failed"
  exit 1
fi
echo "port-prebuild: every case as expected"
