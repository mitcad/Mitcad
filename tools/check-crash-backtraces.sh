#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# A crash's backtrace beside the test's log, the whole way (mitcad#5782; the
# ctest repo.crash-backtraces). mitcad#5742 has the check save the backtrace
# of every thread of a crashed test program as
# <log without .log>.crash-<n>.txt, read by gdb from its core dump on the
# host where the test ran (tools/testrun/README.md "A crash's backtrace").
# Here a child that crashes on purpose (mitcad-testrun --crash-on-purpose
# segv|abort: a second thread waiting, then SIGSEGV or SIGABRT in a frame of
# its own name, crash_on_purpose_segv or crash_on_purpose_abort) runs the
# ways the check runs a test:
#
# - a ctest on this machine: the test runner over a build tree of its own,
#   whose ctests crash.segv and crash.abort are in a subfolder, so that each
#   runs in its own folder of the tree as a project's ctest does; the
#   runner's failures.tsv names the file;
# - a UI test on this machine: a test script that sources
#   tools/ui-test-lib.sh, run from the source tree with MITCAD_UI_LOG_DIR and
#   no tag of the runner's (as check-all runs a UI test here), whose
#   application is the child; tools/ui-failure-line.py, which check-all runs
#   for a failed UI test, names the file;
# - a ctest on each cluster node that takes work now (mitcad-testrun
#   --cluster-nodes): the runner's ctest command line for the test, through
#   mitcad-testrun --on-node, which starts it there as the runner's ssh does
#   (the node's side reads the dump there and writes the file beside the log
#   on the shared folder, where the runner names it from);
# - a UI test on each node: the same test script through --on-node, as
#   check-all runs a UI test on a node; ui-failure-line.py names the file.
#   The nodes' core_pattern `core` (core_uses_pid 0) cannot write the dump
#   into the source tree, which holds a folder core/, so the test library
#   starts the application in the runner's folder for the test's dumps
#   there (ui_exec_app, MITCAD_TEST_CORE_DIR); the script starts its child
#   the same way and prints the folder.
#
# Each run must leave a backtrace file of its own beside its log that names
# the program and the signal and holds both threads: the crashing frame and
# crash_on_purpose_waiting. Its path and its crashing frame are printed. A
# run without one runs once more (apport takes one crash at a time and drops
# one that comes while it writes another's); then its failure line says
# which host and what is missing there, read from the host itself: no gdb, a
# hard core limit of 0, a core dump handler the runner does not read, or a
# plain pattern that cannot write the dump into the crashed program's
# working folder (`core` with core_uses_pid 0 where that folder holds a
# folder named core).
#
# A node's missing part fails the self-test. This machine's settings do
# not: a machine that keeps no core dump the runner reads (another handler,
# a hard core limit of 0, no gdb: a developer's machine, not the check's)
# leaves its run out with a line that says why. Without a node that takes
# work the node runs are left out with a line that says so. A run that left
# no backtrace where apport, by its own rule, keeps no dump of a crash in
# the test's namespaces (the release's build root: bwrap's mount namespace;
# tools/testrun/README.md "No core dump in the build root") gives a skip
# line with that reason, here or on a node, and the self-test then ends with
# ctest's skip (77) when nothing failed, never a pass.
#
# With --library-program FILE only one other run, here (mitcad#6809; the
# ctest repo.crash-backtraces-library): FILE is a small program that loads
# the shared core, the kernel's large library, and crashes in a call that
# goes through it (geometry/tests/crash_in_library.cpp). Its dump is read as
# in a check, within a memory limit: with the check's folder of copies
# (MITCAD_CRASH_GDB_DIR, here one of the test's own), by the test library's
# call (--crash-backtraces). The file must name the crashing function, the
# library's function that called it and the waiting thread's.
#
# Usage: tools/check-crash-backtraces.sh --testrun FILE [--ctest FILE]
#          [--library-program FILE] [DIR]
#   FILE: the build's mitcad-testrun, also the crashing child; --ctest: the
#   ctest the runner runs (default: ctest on the PATH); DIR: the scratch
#   files, overwritten by each run (default build/crash-backtraces-self-test).
#   An earlier run's backtrace files there are renamed <file>.earlier first.
set -u

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
TESTRUN=""
CTEST=ctest
LIBRARY_PROGRAM=""
# The crashing program's name, as the backtrace file's header has it.
CHILD=mitcad-testrun
while [ $# -gt 0 ]; do
  case $1 in
    --testrun | --ctest | --library-program)
      if [ $# -lt 2 ]; then
        echo "usage: $0 --testrun FILE [--ctest FILE] [--library-program FILE] [DIR]" >&2
        exit 2
      fi
      case $1 in
        --testrun) TESTRUN=$2 ;;
        --ctest) CTEST=$2 ;;
        *) LIBRARY_PROGRAM=$2 ;;
      esac
      shift 2
      ;;
    *) break ;;
  esac
done
WORK=${1:-$ROOT/build/crash-backtraces-self-test}
if [ -z "$TESTRUN" ] || [ ! -x "$TESTRUN" ]; then
  echo "FAIL: no test runner at '$TESTRUN' (--testrun)"
  exit 1
fi
TESTRUN=$(cd "$(dirname "$TESTRUN")" && pwd)/$(basename "$TESTRUN")
CTEST=$(command -v "$CTEST") || {
  echo "FAIL: no ctest '$CTEST' (--ctest)"
  exit 1
}
mkdir -p "$WORK/bin" || exit 2
WORK=$(cd "$WORK" && pwd)
HERE=$(cat /proc/sys/kernel/hostname 2> /dev/null || echo "this machine")

# Stand-ins for the UI test library's tools, which it only looks for.
printf '#!/bin/sh\nexit 0\n' > "$WORK/bin/Xvfb"
printf '#!/bin/sh\nexit 0\n' > "$WORK/bin/xdotool"
chmod +x "$WORK/bin/Xvfb" "$WORK/bin/xdotool"

# The UI test, one script per signal (its name says which): its application
# is the child, which crashes; the test fails at that as a UI test does.
for kind in segv abort; do
  cat > "$WORK/ui-crash-$kind-test.sh" << 'EOF'
#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The crash self-test's UI test (tools/check-crash-backtraces.sh,
# mitcad#5782): its application crashes on purpose.
PATH="${BASH_SOURCE[0]%/*}/bin:$PATH"
source "$UI_TEST_LIB"
kind=${0##*/}
kind=${kind#ui-crash-}
kind=${kind%-test.sh}
echo "the application starts in ${UI_CORE_DIR:-$PWD}"
ui_exec_app "$CRASH_CHILD" --crash-on-purpose "$kind" >> "$UI_LOG" 2>&1 &
UI_RUNNER=$!
wait "$UI_RUNNER"
ui_fail "the application ended with status $?"
EOF
done

# What a host does with a core dump, for a failure line: its name, its
# core_pattern and core_uses_pid, its hard core limit, gdb, and each given
# folder where a plain relative pattern cannot write the dump (a folder of
# the dump's name in it).
cat > "$WORK/probe.sh" << 'EOF'
#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The crash self-test's probe of a host (tools/check-crash-backtraces.sh).
pattern=$(cat /proc/sys/kernel/core_pattern 2> /dev/null)
uses_pid=$(cat /proc/sys/kernel/core_uses_pid 2> /dev/null)
echo "host $(cat /proc/sys/kernel/hostname 2> /dev/null)"
echo "pattern $pattern"
echo "uses_pid $uses_pid"
echo "hard $(ulimit -H -c)"
echo "gdb $(command -v gdb || echo none)"
# apport's own rule (crash::apport_ignores in tools/testrun/src/crash.rs):
# it runs in the system's first namespaces; a crash in a PID namespace of
# its own goes to that namespace's apport (/run/apport.socket), and one in
# the first PID namespace but another mount namespace (the build root's
# bwrap) is ignored. Not told (no line) when process 1's mounts cannot be
# read.
case $pattern in
  "|"*apport*)
    pidns=$(readlink /proc/self/ns/pid 2> /dev/null)
    own=$(awk '$5 == "/" { print $1; exit }' /proc/self/mountinfo 2> /dev/null)
    init=$(awk '$5 == "/" { print $1; exit }' /proc/1/mountinfo 2> /dev/null)
    if [ -n "$pidns" ] && [ "$pidns" != "pid:[4026531836]" ]; then
      [ -S /run/apport.socket ] || echo "apport_ignores pid $pidns"
    elif [ -n "$own" ] && [ -n "$init" ] && [ "$own" != "$init" ]; then
      echo "apport_ignores mnt $own $init"
    fi
    ;;
esac
case $pattern in
  "" | "|"* | /* | *%*) ;;
  *)
    if [ "$uses_pid" = 0 ]; then
      for dir in "$@"; do
        [ -d "$dir/$pattern" ] && echo "blocked $dir"
      done
    fi
    ;;
esac
exit 0
EOF

# write_tree DIR: a build tree of its own; its tests are in DIR/sub, their
# working folder.
write_tree() {
  local kind
  mkdir -p "$1/sub" || return 1
  printf 'subdirs("sub")\n' > "$1/CTestTestfile.cmake"
  for kind in segv abort; do
    printf 'add_test([==[crash.%s]==] [==[%s]==] [==[--crash-on-purpose]==] [==[%s]==])\n' \
      "$kind" "$TESTRUN" "$kind"
    printf 'set_tests_properties([==[crash.%s]==] PROPERTIES TIMEOUT 120)\n' "$kind"
  done > "$1/sub/CTestTestfile.cmake"
}

# aside PREFIX: an earlier run's backtrace files of PREFIX renamed
# <file>.earlier, so that only this run's count.
aside() {
  local f
  for f in "$1".crash-*.txt; do
    [ -f "$f" ] && mv -f "$f" "$f.earlier"
  done
}

# backtraces PREFIX MARK: this run's backtrace files of PREFIX (newer than
# the file MARK), a line each.
backtraces() {
  local f
  for f in "$1".crash-*.txt; do
    [ -f "$f" ] && [ "$f" -nt "$2" ] && printf '%s\n' "$f"
  done
}

# why PROBE DIR: why the host of the probe's output kept no core dump that
# the runner reads, for a program that crashed in DIR. "setting: " starts a
# reason of the host's settings.
why() {
  local pattern uses hard
  if [ ! -s "$1" ]; then
    echo "its settings could not be read"
    return
  fi
  pattern=$(sed -n 's/^pattern //p' "$1")
  uses=$(sed -n 's/^uses_pid //p' "$1")
  hard=$(sed -n 's/^hard //p' "$1")
  if [ "$hard" = 0 ]; then
    echo "setting: its hard core limit is 0, so no program dumps core"
  elif grep -q '^apport_ignores pid ' "$1"; then
    echo "namespace: the test runs in a PID namespace of its own ($(sed -n 's/^apport_ignores pid //p' "$1")): apport hands its crash to that namespace's apport, and there is none (no /run/apport.socket)"
  elif grep -q '^apport_ignores mnt ' "$1"; then
    echo "namespace: the test runs in a mount namespace other than apport's (a build root's bwrap, tools/dev-env/build-root.sh): apport ignores a crash there (\"crashed in a separate mount namespace, ignoring\")"
  elif grep -qxF "blocked $2" "$1"; then
    echo "setting: its core_pattern '$pattern' with core_uses_pid 0 writes the dump as '$pattern' into the crashed program's working folder, and $2 holds a folder of that name"
  else
    case $pattern in
      "|"*apport*) echo "apport kept no core dump with the test's tag (its folder /var/lib/apport/coredump)" ;;
      "|"*) echo "setting: its core dumps go to a handler the test runner does not read ($pattern)" ;;
      "") echo "setting: its core_pattern is empty" ;;
      *) echo "no core dump with the test's tag appeared (core_pattern '$pattern', core_uses_pid $uses)" ;;
    esac
  fi
}

# missing WHERE PROBE DIR LOG: the line of a run that left no backtrace
# file. On a node a FAIL line; on this machine a reason of its settings is a
# skip line (a developer's machine).
missing() {
  local reason
  reason=$(why "$2" "$3")
  case $reason in
    namespace:*)
      echo "skip: $1 can keep no core dump of the test here: ${reason#namespace: } (the test's log: $4)"
      return
      ;;
    setting:*)
      reason=${reason#setting: }
      if [ "$1" = "this machine ($HERE)" ]; then
        echo "skip: $1 keeps no core dump the test runner reads: $reason"
        return
      fi
      ;;
  esac
  echo "FAIL: $1: no backtrace beside the log: $reason (the test's log: $4)"
}

# check_file WHERE FILE KIND: the backtrace file holds what it should; an ok
# line with its path and crashing frame, else FAIL lines.
check_file() {
  local where=$1 file=$2 kind=$3 signal frame threads bad=0
  signal=SIGSEGV
  [ "$kind" = abort ] && signal=SIGABRT
  if grep -q '^No backtrace:' "$file"; then
    echo "FAIL: $where: $(grep -m1 '^No backtrace:' "$file") ($file)"
    return
  fi
  grep -q "^program: .*$CHILD" "$file" || {
    echo "FAIL: $where: $file does not name the program ($CHILD)"
    bad=1
  }
  grep -q "signal $signal" "$file" || {
    echo "FAIL: $where: $file does not name the signal $signal"
    bad=1
  }
  frame=$(grep -m1 "crash_on_purpose_$kind" "$file")
  [ -n "$frame" ] || {
    echo "FAIL: $where: $file has no frame crash_on_purpose_$kind, the crashing one"
    bad=1
  }
  grep -q 'crash_on_purpose_waiting' "$file" || {
    echo "FAIL: $where: $file has no frame crash_on_purpose_waiting: not every thread's backtrace"
    bad=1
  }
  threads=$(grep -c '^Thread [0-9]' "$file")
  [ "$threads" -ge 2 ] || {
    echo "FAIL: $where: $file lists $threads threads, not 2"
    bad=1
  }
  if [ "$bad" = 0 ]; then
    echo "ok   $where: $file"
    echo "       the crashing frame: $(printf '%s' "$frame" | sed 's/^[[:space:]]*//')"
  fi
}

# named_by_runner OUT KIND FILE: the runner's failures.tsv names the file.
named_by_runner() {
  awk -F '\t' -v name="crash.$2" -v line="the backtrace of every thread at a crash: $3" \
    '$1 == name && $3 == line { found = 1 } END { exit !found }' "$1/failures.tsv" 2> /dev/null
}

# named_by_ui_line LOGS KIND FILE SECONDS STATUS: ui-failure-line.py, as
# check-all runs it for a failed UI test, names the file.
named_by_ui_line() {
  python3 -I "$ROOT/tools/ui-failure-line.py" --logs "$1" --name "crash-$2" --result FAIL \
    --status "$5" --seconds "$4" > "$1/ui-crash-$2.line" 2>&1
  grep -qxF "   the backtrace of every thread at a crash: check-logs/${3##*/}" "$1/ui-crash-$2.line"
}

# run_ctest_here DIR KIND: the runner runs the ctest crash.KIND of DIR/tree
# here, its logs in DIR/ctest/logs.
run_ctest_here() {
  (cd "$1" && "$TESTRUN" --build "$1/tree" --out "$1/ctest" --profiles "$1/profiles.json" \
    --measure -j 1 --no-record --no-cgroup --no-cluster --no-queue --disk-floor 0 \
    --ctest "$CTEST" -R "^crash\\.$2\$") > "$1/ctest/crash.$2.runner.out" 2>&1
}

# run_ui_here LOGS KIND: the UI test here, as check-all runs it: from the
# source tree, with MITCAD_UI_LOG_DIR and no tag of a runner's.
run_ui_here() {
  (cd "$ROOT" && env -u MITCAD_TEST_CORE_TAG DISPLAY= MITCAD_UI_LOG_DIR="$1" \
    MITCAD_TESTRUN_BIN="$TESTRUN" UI_TEST_LIB="$ROOT/tools/ui-test-lib.sh" CRASH_CHILD="$TESTRUN" \
    bash "$WORK/ui-crash-$2-test.sh") > "$1/ui-crash-$2.log" 2>&1
}

# run_ctest_node ADDRESS DIR KIND: the runner's command line of the ctest
# crash.KIND of DIR/tree, on the node.
run_ctest_node() {
  (cd "$2" && "$TESTRUN" --on-node "$1" --log "$2/ctest/logs/crash.$3.log" -- \
    "$CTEST" --test-dir "$2/tree" -R "^crash\\.$3\$" -FA '.*' -V --no-tests=error) \
    2> "$2/ctest/logs/crash.$3.node.log"
}

# run_ui_node ADDRESS LOGS KIND: the UI test on the node, as check-all runs
# it there.
run_ui_node() {
  (cd "$ROOT" && MITCAD_UI_LOG_DIR="$2" MITCAD_TESTRUN_BIN="$TESTRUN" \
    UI_TEST_LIB="$ROOT/tools/ui-test-lib.sh" CRASH_CHILD="$TESTRUN" \
    "$TESTRUN" --on-node "$1" --log "$2/ui-crash-$3.log" -- bash "$WORK/ui-crash-$3-test.sh") \
    2> "$2/ui-crash-$3.node.log"
}

# run_library_here DIR KIND: the program with the large library crashes in
# DIR/run, tagged as a test, and its dump is read with DIR/marks for the
# check's folder.
run_library_here() {
  local tag="library-$$-$SECONDS" since
  since=$(date +%s)
  # A crash is waited for when the log names one: the program prints it.
  (
    cd "$1/run" || exit 2
    ulimit -S -c "$(ulimit -H -c)"
    MITCAD_TEST_CORE_TAG=$tag "$LIBRARY_PROGRAM"
    echo "the program ended with status $?"
  ) > "$1/library-$2.log" 2>&1
  env -u MITCAD_CRASH_GDB_GATE MITCAD_CRASH_GDB_DIR="$1/marks" \
    "$TESTRUN" --crash-backtraces --tag "$tag" --since "$since" --out "$1/library-$2" \
    --dir "$1/run" --log "$1/library-$2.log" >> "$1/library-$2.log" 2>&1
}

# clear_marks DIR: the copies and marks of a run in DIR/marks go (a copy is
# over half a gigabyte where the file system shares no blocks).
clear_marks() {
  rm -f -- "$1"/marks/*.nodebug "$1"/marks/*.making "$1"/marks/*.part
}

# one_case WHERE HOW KIND PREFIX FOLDER PROBE RUN...: runs RUN (twice when
# the first left no backtrace file that the host's settings do not explain)
# and checks its file and its naming
# (HOW: ctest-here, ui-here, ctest-node, ui-node). FOLDER is the crashed
# program's working folder.
one_case() {
  local where=$1 how=$2 kind=$3 prefix=$4 folder=$5 probe=$6 attempt status files file start started
  shift 6
  aside "$prefix"
  for attempt in 1 2; do
    : > "$prefix.mark"
    sleep 1
    start=$SECONDS
    "$@"
    status=$?
    if [ "$status" = 75 ] && [[ $how == *-node ]]; then
      echo "FAIL: $where: the node was lost during the $how $kind run ($(tail -n 1 "$prefix.node.log" 2> /dev/null))"
      return
    fi
    files=$(backtraces "$prefix" "$prefix.mark")
    [ -z "$files" ] || break
    # A UI test's application starts where the test library chose
    # (ui_exec_app), which its log names.
    if [[ $how == ui-* ]]; then
      started=$(sed -n 's/^the application starts in //p' "$prefix.log" 2> /dev/null | tail -n 1)
      [ -z "$started" ] || folder=$started
    fi
    # Once more only when the host's settings do not explain it.
    case $(why "$probe" "$folder") in setting:* | namespace:*) break ;; esac
  done
  if [ -z "$files" ]; then
    missing "$where" "$probe" "$folder" "$prefix.log"
    return
  fi
  file=$(printf '%s\n' "$files" | head -n 1)
  check_file "$where, $how $kind" "$file" "$kind"
  case $how in
    ctest-here)
      named_by_runner "${prefix%/logs/*}" "$kind" "$file" ||
        echo "FAIL: $where, $how $kind: the runner's failures.tsv does not name $file (${prefix%/logs/*}/failures.tsv)"
      ;;
    ui-*)
      named_by_ui_line "${prefix%/*}" "$kind" "$file" $((SECONDS - start + 5)) "$status" ||
        echo "FAIL: $where, $how $kind: ui-failure-line.py does not name $file (${prefix%/*}/ui-crash-$kind.line)"
      ;;
  esac
}

# node_runs ADDRESS NAME: the node's ctest and UI runs, its lines into
# WORK/nodes/NAME/result.txt.
node_runs() {
  local address=$1 name=$2 dir=$WORK/nodes/$2 where kind
  where="node $name ($address)"
  mkdir -p "$dir/ctest/logs" "$dir/ui"
  write_tree "$dir/tree"
  {
    if ! (cd "$dir" && "$TESTRUN" --on-node "$address" --log "$dir/probe.txt" -- \
      bash "$WORK/probe.sh" "$dir/tree/sub" "$ROOT") 2> "$dir/probe.node.log"; then
      echo "FAIL: $where: could not be reached through mitcad-testrun --on-node ($(tail -n 1 "$dir/probe.node.log"))"
      exit 0
    fi
    grep -q '^gdb none' "$dir/probe.txt" && echo "FAIL: $where: gdb is not installed, so no backtrace can be read"
    for kind in segv abort; do
      one_case "$where" ctest-node "$kind" "$dir/ctest/logs/crash.$kind" "$dir/tree/sub" "$dir/probe.txt" \
        run_ctest_node "$address" "$dir" "$kind"
      one_case "$where" ui-node "$kind" "$dir/ui/ui-crash-$kind" "$ROOT" "$dir/probe.txt" \
        run_ui_node "$address" "$dir/ui" "$kind"
    done
  } > "$dir/result.txt" 2>&1
}

# The program with a large library alone, on this machine.
if [ -n "$LIBRARY_PROGRAM" ]; then
  if [ ! -x "$LIBRARY_PROGRAM" ]; then
    echo "FAIL: no program at '$LIBRARY_PROGRAM' (--library-program)"
    exit 1
  fi
  CHILD=$(basename "$LIBRARY_PROGRAM")
  dir=$WORK/library
  prefix=$dir/library-segv
  mkdir -p "$dir/run" "$dir/marks" || exit 2
  clear_marks "$dir"
  trap 'clear_marks "$dir"' EXIT
  where="this machine ($HERE)"
  bash "$WORK/probe.sh" "$dir/run" > "$dir/probe.txt" 2>&1
  if grep -q '^gdb none' "$dir/probe.txt"; then
    echo "skipped: $where has no gdb, so the test runner reads no backtrace here"
    exit 77
  fi
  one_case "$where" library-here segv "$prefix" "$dir/run" "$dir/probe.txt" \
    run_library_here "$dir" segv > "$dir/result.txt" 2>&1
  cat "$dir/result.txt"
  if grep -q '^FAIL' "$dir/result.txt"; then
    file=$(backtraces "$prefix" "$prefix.mark" | head -n 1)
    [ -z "$file" ] || head -c 4000 "$file"
    exit 1
  fi
  if grep -q '^skip: ' "$dir/result.txt"; then
    echo "skipped: this machine keeps no core dump of the test (the line above)"
    exit 77
  fi
  file=$(backtraces "$prefix" "$prefix.mark" | head -n 1)
  for want in 'copies without debug information: .*libmitcad-core\.so' \
    'mitcad::geometry::run_operation(.* from /.*/libmitcad-core\.so$'; do
    grep -q "$want" "$file" || {
      echo "FAIL: $where: $file has no line '$want'"
      head -c 4000 "$file"
      exit 1
    }
  done
  grep 'mitcad::geometry::run_operation(' "$file" | head -n 1
  echo "ok  a small program's crash in a call through a large library is told by names"
  exit 0
fi

# The nodes first, in the background, each on its own.
: > "$WORK/node-results.txt"
mkdir -p "$WORK/nodes"
nodes=$("$TESTRUN" --cluster-nodes --ctest "$CTEST" --out "$WORK/nodes" 2> "$WORK/cluster-nodes.log")
pids=()
names=()
while IFS=$'\t' read -r address name; do
  [ -n "$address" ] || continue
  name=${name:-$address}
  node_runs "$address" "$name" &
  pids+=($!)
  names+=("$name")
done <<< "$nodes"

# This machine.
dir=$WORK/here
mkdir -p "$dir/ctest/logs" "$dir/ui"
write_tree "$dir/tree"
bash "$WORK/probe.sh" "$dir/tree/sub" "$ROOT" > "$dir/probe.txt" 2>&1
{
  where="this machine ($HERE)"
  kinds="segv abort"
  if grep -q '^gdb none' "$dir/probe.txt"; then
    echo "skip: $where has no gdb, so the test runner reads no backtrace here"
    kinds=""
  fi
  for kind in $kinds; do
    one_case "$where" ctest-here "$kind" "$dir/ctest/logs/crash.$kind" "$dir/tree/sub" "$dir/probe.txt" \
      run_ctest_here "$dir" "$kind"
    one_case "$where" ui-here "$kind" "$dir/ui/ui-crash-$kind" "$ROOT" "$dir/probe.txt" \
      run_ui_here "$dir/ui" "$kind"
  done
} > "$dir/result.txt" 2>&1

for pid in ${pids[@]+"${pids[@]}"}; do
  wait "$pid"
done
cat "$dir/result.txt"
if [ ${#names[@]} = 0 ]; then
  echo "note: no cluster node takes work now (mitcad-testrun --cluster-nodes, $WORK/cluster-nodes.log): the runs on a node are left out"
fi
for name in ${names[@]+"${names[@]}"}; do
  cat "$WORK/nodes/$name/result.txt" 2> /dev/null || echo "FAIL: node $name: its runs left no result"
done > "$WORK/node-results.txt"
cat "$WORK/node-results.txt"

failures=$(cat "$dir/result.txt" "$WORK/node-results.txt" | grep -c '^FAIL')
if [ "$failures" != 0 ]; then
  echo "$failures check(s) of a crash's backtrace failed"
  exit 1
fi
# A run whose namespaces apport keeps no dump of (the build root): ctest's
# skip (SKIP_RETURN_CODE 77), with the reason above, never a pass.
if cat "$dir/result.txt" "$WORK/node-results.txt" | grep -q '^skip: .* can keep no core dump of the test here: '; then
  echo "skipped: apport keeps no core dump of a crash in the test's namespaces, so no backtrace could be checked there (the skip lines above)"
  exit 77
fi
echo "ok  a crash on purpose left the backtrace of every thread beside the test's log, named by its failure line"
