#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# What runs beside what in tools/check-all.sh (mitcad#2886).
#
# The check's steps in their order, with --overlap auto and the test runner
# (docs/development.md, "The check script"):
#
#   configure
#   build            beside it the crates' test build (core.cargo_build and
#                    core.cargo_build_release, the ctests themselves, when
#                    the ctest plan runs them; its own cargo jobs and memory
#                    limit), which needs nothing the build makes; with the
#                    cluster's test queue answering also the ctest step
#                    (mitcad#2964; the test runner's own target built
#                    first, check-logs/build-runner.log): through the queue
#                    on the nodes, each crate's tests as soon as that build
#                    has linked the crate's test binaries, when the crate
#                    does not link the C++ bridge; every other test (C++
#                    test programs, the bridge, mitcad-cli, the application,
#                    generated files) waits for the build step to pass
#                    (mitcad-testrun --build-gate check-logs/build.phase); a
#                    failed build stops the early tests and ends the run
#   ctest            beside it the lint steps; the crates' test build's
#                    ctest starts only once the build beside has ended
#                    (mitcad#3025: the runner holds it while
#                    check-logs/cargo-tests.phase says planning or running,
#                    --built-beside-phase; ctest -j waits for it) and then
#                    finds it done (--built-beside), and each crate's tests
#                    start as soon as that build has linked the crate's test
#                    binaries (--cargo-messages, mitcad#2906)
#   corpus           in the background beside the UI tests
#   (queue)          with the cluster's test queue answering (mitcad#2906):
#                    the ctest step (unless it started beside the build
#                    step), the corpus step and the UI tests start at once
#                    after the build, and the queue places their
#                    entries over every check that runs (the older check's
#                    first); no split of the nodes below
#   ui               with cluster nodes that take work and UI tests to run:
#                    beside the ctest step (that step and then the corpus
#                    in the background), from the end of the build on half
#                    of the nodes, which the test runner then leaves out,
#                    on this machine once the ctest step has ended and on
#                    the other nodes once the corpus has too; the UI tests
#                    sensitive to load only on this machine; without nodes
#                    after the ctest step, as before
#   ui-compute, the UI tests that run again
#                    after the corpus (and the ctest step), alone as before
#
# Sourced by tools/check-all.sh:
#   step_order_cargo_builds PLAN
#       the crates' test builds (core.cargo_build, core.cargo_build_release)
#       that the ctest plan (check-logs/ctest-plan.tsv's form) runs, a name
#       a line
#   step_order_cargo_jobs MIB CORES PER_JOB_MIB
#       cargo's jobs for that memory (MiB; 0 or less: unknown) and cores:
#       half the cores, at most 8, at most one per PER_JOB_MIB, at least 1
#       (mitcad#2844)
#   step_order_ui_beside OVERLAPPING CTEST_RUNS HOSTS UI_TESTS
#       0 when the UI step runs beside the ctest step: the steps overlap
#       (1), the ctest step runs (1), the UI tests have hosts besides this
#       machine (HOSTS above 1) and there are UI tests to run (above 0)
#   step_order_local_open PHASE_FILE GROUP_RUNS
#       0 when this machine takes UI tests: no PHASE_FILE (the UI step after
#       the ctest step), the file says "ended", or the group that writes it
#       no longer runs (GROUP_RUNS 0)
#   step_order_ui_nodes NODES [WANTED]
#       how many of the NODES take UI tests while the ctest step runs beside
#       them: WANTED (MITCAD_UI_BESIDE_NODES, 1 to NODES), else half of them
#       rounded up. The test runner leaves those out of its runs then
#       (mitcad-testrun --no-node) and the UI tests take no other node, so
#       that a test with a time limit never shares a node's processors with
#       a dozen UI tests (bundle-dev-205: geometry.port.0007 got 8.5 s of
#       CPU in 12.3 s beside them)
#   step_order_queued OVERLAPPING MODE ANSWERS
#       0 when the tests go through the cluster's test queue (mitcad#2906):
#       the steps overlap (1), --queue is auto and the queue answers (1)
#   step_order_ctest_beside_build HERE RELEASE RUNNER QUEUED
#       0 when the ctest step starts beside the build step (mitcad#2964):
#       the steps overlap with the build and ctest steps and the test
#       runner (HERE 1), no release gate (RELEASE 0: its fingerprints read
#       the built tests), the runner's own target built (RUNNER 1) and the
#       queue answering (QUEUED 1)
#   step_order_local_only ROOM CAP RETRYING
#       0 when a UI test runs only on this machine: it is sensitive to load,
#       its learnt room (ROOM, empty for none) below the cap CAP, or it runs
#       again after failing among the others (RETRYING 1). The rooms are
#       learnt here, and on a node they do not count the node's other work
#       (bundle-dev-205: ui-orbit-screens, room 6, failed on nodes twice).
#       The script's own order (ui_round) asks with the room; the UI step
#       through the cluster's test queue only with RETRYING (ROOM empty),
#       since the queue places a test with a room on a node within it
#       (mitcad#2953)
#   step_order_beside_builds PHASE_FILE
#       0 while the crates' test build beside the build step still builds
#       (mitcad#3025): the file's first word is planning or running. The
#       ctest step does not start its own core.cargo_build* then (the test
#       runner reads the file the same way, --built-beside-phase), so that
#       one such build runs at a time
#   step_order_early_job_mib [MIB]
#       the memory per cargo job of the crates' test build beside the build
#       step, in MiB: MIB (MITCAD_CARGO_JOB_MIB) when it is a positive
#       number, else 7168 (mitcad#3025: one rustc of mitcad-model takes
#       about 7 GB; at 3 GiB a job the group took 13.2 GB beside the
#       build's 19.5 and the check was killed for memory)
#   step_order_build_failed PHASE_FILE
#       0 when the build step's state (check-logs/build.phase) says failed:
#       the ctest step beside it runs no test then, since its tests would
#       run an earlier build's binaries (mitcad#3451: a runner that started
#       after the build had failed ran every test without the gate)
#   step_order_build_gate PHASE_FILE
#       0 when the test runner is given the build step's state as its
#       --build-gate: the state says running or failed (a runner gated on
#       "failed" starts nothing)
#   step_order_kill_tree PID
#       stops the process and every process below it, the highest first:
#       each process's children are listed, then it is stopped, then they
#       are (mitcad#3451). The test runner is stopped before its ssh's, so
#       it never reads its own ssh's end (exit 255 with nothing said) as
#       lost nodes; the lowest first left four sound nodes out of a stopped
#       check's run
#   step_order_reap_ended CALLBACK PID...
#       for each of this shell's background jobs given whose process has
#       ended (kill -0 fails), waits for it and runs CALLBACK PID; a job
#       that still runs is left alone. The UI round sweeps its UI tests so
#       after each `wait -n` (mitcad#4569): `wait -n` collects one ended job
#       a pass, and when that was the round's one-second sleep the tests
#       that had ended stayed counted as running and held the nodes' room
#   step_order_patch_body FILE
#       the part of a patch that patch applies: from its first line that
#       starts with "diff ", "--- " or "Index: " on; the description above
#       it builds nothing (mitcad#4804)
#   step_order_files_digest PATH...
#       an md5sum line for each file under the paths, by path, which the
#       scoped check's corpus and UI fingerprints are made of (check-all's
#       files_digest): Python's caches and Markdown documents left out
#       (mitcad#794: the READMEs, docs/, the OCCT port's README and its patch
#       tests' documents, which no corpus or UI test reads) and a .patch
#       file by its step_order_patch_body (mitcad#4804), so that a change of
#       documents or of a patch's description only selects no UI test
#   step_order_node_queue QUEUE NODE_QUEUE NODE_WAIT DEFAULT_WAIT
#       the test runner's arguments that make a heavy step on a node book
#       its node through the cluster's test queue (mitcad_private#396):
#       with the check's tests through the queue (QUEUE 1) every node step
#       does ("--node-wait N --queue", N its own NODE_WAIT, else
#       DEFAULT_WAIT) unless NODE_QUEUE is 0; without the queue only a
#       NODE_WAIT given ("--node-wait N"). The crates' test build and the
#       build step start after the queue was asked, the ctest step beside
#       the build reuses its answer
# Run:
#   tools/check-step-order.sh --self-test
#       checks each with its cases and that tools/check-all.sh starts its
#       steps in this order (the ctest repo.check-step-order)

step_order_cargo_builds() {
  awk -F'\t' '$2 == "run" && ($1 == "core.cargo_build" || $1 == "core.cargo_build_release") { print $1 }' "$1"
}

step_order_cargo_jobs() {
  local mib=$1 jobs=$(($2 / 2)) per=$3
  [ "$jobs" -le 8 ] || jobs=8
  [ "$mib" -le 0 ] || [ "$jobs" -le $((mib / per)) ] || jobs=$((mib / per))
  [ "$jobs" -ge 1 ] || jobs=1
  echo "$jobs"
}

step_order_ui_beside() {
  [ "$1" = 1 ] && [ "$2" = 1 ] && [ "$3" -gt 1 ] && [ "$4" -gt 0 ]
}

step_order_local_open() {
  [ -n "$1" ] || return 0
  [ "$(cat "$1" 2> /dev/null)" = ended ] && return 0
  [ "$2" = 0 ]
}

step_order_ui_nodes() {
  local nodes=$1 wanted=${2:-}
  if [[ $wanted =~ ^[0-9]+$ ]] && [ "$wanted" -ge 1 ]; then
    [ "$wanted" -le "$nodes" ] || wanted=$nodes
  else
    wanted=$(((nodes + 1) / 2))
  fi
  echo "$wanted"
}

step_order_local_only() {
  [ "$3" = 1 ] && return 0
  [ -n "$1" ] && [ "$1" -lt "$2" ]
}

step_order_queued() {
  [ "$1" = 1 ] && [ "$2" = auto ] && [ "$3" = 1 ]
}

step_order_ctest_beside_build() {
  [ "$1" = 1 ] && [ "$2" = 0 ] && [ "$3" = 1 ] && [ "$4" = 1 ]
}

step_order_beside_builds() {
  local word=""
  read -r word _ 2> /dev/null < "$1"
  [ "$word" = planning ] || [ "$word" = running ]
}

step_order_early_job_mib() {
  if [[ ${1:-} =~ ^[1-9][0-9]*$ ]]; then
    echo "$1"
  else
    echo 7168
  fi
}

step_order_build_failed() {
  local word=""
  read -r word _ 2> /dev/null < "$1"
  [ "$word" = failed ]
}

step_order_build_gate() {
  local word=""
  read -r word _ 2> /dev/null < "$1"
  [ "$word" = running ] || [ "$word" = failed ]
}

step_order_kill_tree() {
  local child children
  children=$(pgrep -P "$1" 2> /dev/null)
  kill "$1" 2> /dev/null
  for child in $children; do step_order_kill_tree "$child"; done
}

step_order_reap_ended() {
  local callback=$1 pid
  shift
  for pid in "$@"; do
    kill -0 "$pid" 2> /dev/null && continue
    wait "$pid" 2> /dev/null
    "$callback" "$pid"
  done
  return 0
}

step_order_patch_body() {
  # An extended expression: \| in a basic one is GNU sed's alone, macOS's
  # sed reads it as a plain | and printed nothing (mitcad#4829).
  sed -n -E '/^(diff |--- |Index: )/,$p' "$1"
}

step_order_files_digest() {
  local file files=() patches=()
  while IFS= read -r -d '' file; do
    files+=("$file")
    case $file in
      *.patch) patches+=("$(step_order_patch_body "$file" | md5sum | cut -d' ' -f1)  $file") ;;
    esac
  done < <(find "$@" -type f -not -path '*/__pycache__/*' -print0 2> /dev/null | grep -zvE '\.md$' | sort -z)
  [ ${#files[@]} -gt 0 ] || return 0
  # md5sum's line: 32 digits, two spaces, the path from column 35.
  printf '%s\0' "${files[@]}" | xargs -0 md5sum |
    awk 'NR == FNR { if ($0 != "") body[substr($0, 35)] = $0; next }
      { path = substr($0, 35); print ((path in body) ? body[path] : $0) }' \
      <(printf '%s\n' ${patches[@]+"${patches[@]}"}) -
}

step_order_node_queue() {
  local queue=$1 node_queue=${2:-1} wait=${3:-} default_wait=$4
  if [ "$queue" = 1 ] && [ "$node_queue" != 0 ]; then
    echo "--node-wait ${wait:-$default_wait} --queue"
  elif [ -n "$wait" ]; then
    echo "--node-wait $wait"
  fi
}

# The self-test: its scratch files, overwritten by each run, in the folder
# given (default build/check-step-order-self-test in the checkout).
step_order_self_test() {
  local failed=0 out dir plan phase check want
  fail() {
    echo "FAIL: $*" >&2
    failed=1
  }
  dir=${1:-$(dirname "${BASH_SOURCE[0]}")/../build/check-step-order-self-test}
  mkdir -p "$dir" || return 1
  plan=$dir/ctest-plan.tsv
  phase=$dir/ctest.phase

  # The crates' test builds the plan runs, and only those.
  printf '%s\t%s\t%s\t%s\n' core.cargo_build run f1 changed core.cargo_build_release skip f2 \
    "passed with these sources" core.model run f3 changed core.cargo_build.extra run f4 changed > "$plan"
  out=$(step_order_cargo_builds "$plan")
  [ "$out" = core.cargo_build ] || fail "cargo builds: \"$out\", not core.cargo_build"
  printf '%s\t%s\t%s\t%s\n' core.cargo_build_release run f2 all core.cargo_build run f1 all > "$plan"
  out=$(step_order_cargo_builds "$plan" | tr '\n' ' ')
  [ "$out" = "core.cargo_build_release core.cargo_build " ] || fail "cargo builds, both: \"$out\""
  printf '%s\t%s\t%s\t%s\n' core.cargo_build skip f1 "passed with these sources" core.model run f3 changed > "$plan"
  out=$(step_order_cargo_builds "$plan")
  [ -z "$out" ] || fail "cargo builds, none run: \"$out\""

  # cargo's jobs: half the cores, at most 8, one per 3 GiB, at least 1.
  out=$(step_order_cargo_jobs 62000 64 3072)
  [ "$out" = 8 ] || fail "jobs, 62G and 64 cores: $out, not 8"
  out=$(step_order_cargo_jobs 23914 64 3072)
  [ "$out" = 7 ] || fail "jobs, 23.4G and 64 cores: $out, not 7"
  out=$(step_order_cargo_jobs 62000 6 3072)
  [ "$out" = 3 ] || fail "jobs, 62G and 6 cores: $out, not 3"
  out=$(step_order_cargo_jobs 1000 64 3072)
  [ "$out" = 1 ] || fail "jobs, 1G: $out, not 1"
  out=$(step_order_cargo_jobs 0 64 3072)
  [ "$out" = 8 ] || fail "jobs, memory unknown: $out, not 8"
  out=$(step_order_cargo_jobs 62000 1 3072)
  [ "$out" = 1 ] || fail "jobs, one core: $out, not 1"

  # The UI step beside the ctest step only with nodes, the overlap, the
  # ctest step and UI tests to run.
  step_order_ui_beside 1 1 3 5 || fail "ui beside: nodes, overlap, ctest and UI tests"
  ! step_order_ui_beside 1 1 1 5 || fail "ui beside: without nodes"
  ! step_order_ui_beside 0 1 3 5 || fail "ui beside: --overlap off"
  ! step_order_ui_beside 1 0 3 5 || fail "ui beside: no ctest step"
  ! step_order_ui_beside 1 1 3 0 || fail "ui beside: no UI test to run"

  # This machine takes UI tests after the ctest step, or when the group
  # that runs it has ended without saying so.
  step_order_local_open "" 1 || fail "local: the UI step after the ctest step"
  echo running > "$phase"
  ! step_order_local_open "$phase" 1 || fail "local: while the ctest step runs"
  step_order_local_open "$phase" 0 || fail "local: the group ended without the phase"
  echo ended > "$phase"
  step_order_local_open "$phase" 1 || fail "local: after the ctest step, the corpus running"
  ! step_order_local_open "$dir/no-such-phase" 1 || fail "local: no phase file yet, the group running"

  # The nodes that take UI tests beside the ctest step: half rounded up,
  # or as many as asked within the nodes.
  out=$(step_order_ui_nodes 5)
  [ "$out" = 3 ] || fail "ui nodes of 5: $out, not 3"
  out=$(step_order_ui_nodes 1)
  [ "$out" = 1 ] || fail "ui nodes of 1: $out, not 1"
  out=$(step_order_ui_nodes 4 '')
  [ "$out" = 2 ] || fail "ui nodes of 4: $out, not 2"
  out=$(step_order_ui_nodes 5 4)
  [ "$out" = 4 ] || fail "ui nodes of 5, 4 asked: $out, not 4"
  out=$(step_order_ui_nodes 5 9)
  [ "$out" = 5 ] || fail "ui nodes of 5, 9 asked: $out, not 5"
  out=$(step_order_ui_nodes 5 0)
  [ "$out" = 3 ] || fail "ui nodes of 5, 0 asked: $out, not 3"
  out=$(step_order_ui_nodes 5 two)
  [ "$out" = 3 ] || fail "ui nodes of 5, \"two\" asked: $out, not 3"

  # A UI test sensitive to load stays on this machine; the others go
  # anywhere.
  step_order_local_only 6 12 0 || fail "local only: a room of 6 below the cap 12"
  step_order_local_only 0 12 0 || fail "local only: a room of 0"
  step_order_local_only "" 12 1 || fail "local only: a test that runs again"
  ! step_order_local_only 12 12 0 || fail "local only: a room at the cap"
  ! step_order_local_only "" 12 0 || fail "local only: no room learnt"

  # Through the queue only with the overlap, --queue auto and an answer.
  step_order_queued 1 auto 1 || fail "queued: overlap, auto and an answer"
  ! step_order_queued 1 auto 0 || fail "queued: no answer"
  ! step_order_queued 1 off 1 || fail "queued: --queue off"
  ! step_order_queued 0 auto 1 || fail "queued: --overlap off"

  # The ctest step beside the build step only with all four (mitcad#2964).
  step_order_ctest_beside_build 1 0 1 1 || fail "beside the build: overlap, no release gate, runner, queue"
  ! step_order_ctest_beside_build 0 0 1 1 || fail "beside the build: no overlap, build or ctest step"
  ! step_order_ctest_beside_build 1 1 1 1 || fail "beside the build: a release gate"
  ! step_order_ctest_beside_build 1 0 0 1 || fail "beside the build: the runner did not build"
  ! step_order_ctest_beside_build 1 0 1 0 || fail "beside the build: the queue does not answer"

  # The ctest step's own crates' test build waits while the group beside the
  # build step still plans or builds it, and only then (mitcad#3025).
  phase=$dir/cargo-tests.phase
  for want in planning running "running 1234"; do
    echo "$want" > "$phase"
    step_order_beside_builds "$phase" || fail "build beside: \"$want\" does not hold the ctest step's build"
  done
  for want in ok failed none "" runningx; do
    echo "$want" > "$phase"
    ! step_order_beside_builds "$phase" || fail "build beside: \"$want\" holds the ctest step's build"
  done
  ! step_order_beside_builds "$dir/no-such-phase" || fail "build beside: no state file holds the build"

  # The group's memory per cargo job: 7 GiB, or the variable's.
  out=$(step_order_early_job_mib)
  [ "$out" = 7168 ] || fail "early job MiB, unset: $out, not 7168"
  out=$(step_order_early_job_mib "")
  [ "$out" = 7168 ] || fail "early job MiB, empty: $out, not 7168"
  out=$(step_order_early_job_mib 4096)
  [ "$out" = 4096 ] || fail "early job MiB, 4096: $out"
  for want in 0 -1 7G 07; do
    out=$(step_order_early_job_mib "$want")
    [ "$out" = 7168 ] || fail "early job MiB, \"$want\": $out, not 7168"
  done
  # With it 62 GB available and 64 cores give the group 8 jobs, 23.4 GB
  # give it 3 (7 at 3 GiB a job).
  out=$(step_order_cargo_jobs 62000 64 "$(step_order_early_job_mib)")
  [ "$out" = 8 ] || fail "early jobs, 62G: $out, not 8"
  out=$(step_order_cargo_jobs 23914 64 "$(step_order_early_job_mib)")
  [ "$out" = 3 ] || fail "early jobs, 23.4G: $out, not 3"

  # A build that has failed runs no ctest; the runner is gated while the
  # build runs and after it failed (mitcad#3451).
  phase=$dir/build.phase
  echo failed > "$phase"
  step_order_build_failed "$phase" || fail "build failed: \"failed\" lets the ctest step run"
  step_order_build_gate "$phase" || fail "build gate: \"failed\" runs the tests without the gate"
  echo running > "$phase"
  ! step_order_build_failed "$phase" || fail "build failed: \"running\" stops the ctest step"
  step_order_build_gate "$phase" || fail "build gate: \"running\" runs the tests without the gate"
  for want in ok none ""; do
    echo "$want" > "$phase"
    ! step_order_build_failed "$phase" || fail "build failed: \"$want\" stops the ctest step"
    ! step_order_build_gate "$phase" || fail "build gate: \"$want\" gates the tests"
  done
  ! step_order_build_failed "$dir/no-such-phase" || fail "build failed: no state file stops the ctest step"
  ! step_order_build_gate "$dir/no-such-phase" || fail "build gate: no state file gates the tests"

  # A stop reaches each process before its children (mitcad#3451): the
  # tree 1 > (2 > 4, 3), with pgrep and kill stood in for.
  out=$(
    pgrep() { case $2 in (1) printf '2\n3\n' ;; (2) echo 4 ;; esac; }
    kill() { printf '%s ' "$1"; }
    step_order_kill_tree 1
  )
  [ "$out" = "1 2 4 3 " ] || fail "kill tree: stopped in the order \"$out\", not \"1 2 4 3 \""

  # The UI round's sweep (mitcad#4569): three jobs that have ended and one
  # that runs; `wait -n` collects one of the ended ones, the sweep the other
  # two, each once, and leaves the running one. `wait -n -p` needs bash 5.1
  # (the check script's own need); an older bash (macOS's) skips the case.
  local quick=() long swept=() first="" job
  step_order_self_test_swept() { swept+=("$1"); }
  if [ "${BASH_VERSINFO[0]}" -gt 5 ] || { [ "${BASH_VERSINFO[0]}" = 5 ] && [ "${BASH_VERSINFO[1]}" -ge 1 ]; }; then
    sleep 30 9>&- &
    long=$!
    for job in 1 2 3; do
      : 9>&- &
      quick+=("$!")
    done
    for _ in $(seq 100); do
      kill -0 "${quick[0]}" 2> /dev/null || kill -0 "${quick[1]}" 2> /dev/null ||
        kill -0 "${quick[2]}" 2> /dev/null || break
      sleep 0.05
    done
    wait -n -p first
  fi
  if [ -z "${long:-}" ]; then
    :
  elif [ -z "$first" ] || [ "$first" = "$long" ]; then
    fail "reap ended: wait -n returned \"$first\", not one of the ended jobs"
  else
    local others=()
    for job in "${quick[@]}"; do
      [ "$job" = "$first" ] || others+=("$job")
    done
    step_order_reap_ended step_order_self_test_swept "${others[@]}" "$long"
    [ "${swept[*]}" = "${others[*]}" ] ||
      fail "reap ended: swept \"${swept[*]}\", not the two other ended jobs \"${others[*]}\""
    swept=()
    step_order_reap_ended step_order_self_test_swept "$long"
    [ ${#swept[@]} = 0 ] || fail "reap ended: swept the job that still runs"
  fi
  if [ -n "${long:-}" ]; then
    kill "$long" 2> /dev/null
    wait "$long" 2> /dev/null
  fi
  unset -f step_order_self_test_swept

  # The scoped check's fingerprints (mitcad#794, mitcad#4804): a change of
  # Markdown only (a README, the OCCT port's README, its patch tests'
  # document, a new document) or of an OCCT port patch's description only
  # leaves both the base every UI test depends on (UI_BASE: third_party,
  # cmake, ...) and a UI test's declared areas as they were, so the test's
  # fingerprint is one it passed with and it is skipped; a patch's diff or
  # a build file changes the base (every UI test runs), a source in a
  # test's declared area that test's areas. GNU md5sum and grep -z, which
  # the check script uses, are needed; a macOS without them skips the case.
  local tree patch before after
  if command -v md5sum > /dev/null 2>&1 && printf 'a\0' | grep -zq a 2> /dev/null; then
    tree=$dir/digest
    patch=third_party/vcpkg-ports/opencascade/0001-round-an-edge.patch
    mkdir -p "$tree/third_party/vcpkg-ports/opencascade" "$tree/third_party/vcpkg-ports/docs" "$tree/cmake" \
      "$tree/app/sketch/__pycache__" "$tree/tools" || fail "digest: the scratch tree in $tree"
    # digest path...: the digest of the files' lines under the scratch tree.
    step_order_self_test_digest() { (cd "$tree" && step_order_files_digest "$@") | md5sum | cut -d' ' -f1; }
    # patch description added-line: the port patch, its description and
    # the line its diff adds.
    step_order_self_test_patch() {
      printf '%s\n' "$1" '' 'diff --git a/src/Fillet.cxx b/src/Fillet.cxx' '--- a/src/Fillet.cxx' \
        '+++ b/src/Fillet.cxx' '@@ -1 +1 @@' '-  return 0;' "$2" > "$tree/$patch"
    }
    printf '%s\n' '# The port' > "$tree/third_party/vcpkg-ports/README.md"
    printf '%s\n' '## 0001' 'The patch test.' > "$tree/third_party/vcpkg-ports/docs/opencascade-patch-tests.md"
    printf '%s\n' '# A case' > "$tree/third_party/vcpkg-ports/docs/a-case.md"
    step_order_self_test_patch 'Rounds an edge.' '+  return 1;'
    printf '%s\n' 'set(RENDER ON)' > "$tree/cmake/Ui.cmake"
    printf '%s\n' 'int sketch() { return 0; }' > "$tree/app/sketch/sketch.cpp"
    printf '%s\n' '# Sketching' > "$tree/app/sketch/README.md"
    printf '%s\n' 'cache' > "$tree/app/sketch/__pycache__/helper.pyc"
    printf '%s\n' '# check-all sources: app/sketch' > "$tree/tools/ui-sketch-test.sh"

    # The lines: the four files that are not documents or caches, the patch
    # by its diff.
    out=$(cd "$tree" && step_order_files_digest third_party cmake app tools | cut -c35- | sort | tr '\n' ' ')
    want=$(printf '%s\n' app/sketch/sketch.cpp cmake/Ui.cmake "$patch" tools/ui-sketch-test.sh | sort | tr '\n' ' ')
    [ "$out" = "$want" ] || fail "digest: lists \"$out\", not \"$want\""
    out=$(cd "$tree" && step_order_files_digest third_party | cut -d' ' -f1)
    want=$(step_order_patch_body "$tree/$patch" | md5sum | cut -d' ' -f1)
    [ "$out" = "$want" ] || fail "digest: the patch's line is not its diff's digest ($out, $want)"
    [ "$(step_order_patch_body "$tree/$patch" | head -n 1)" = 'diff --git a/src/Fillet.cxx b/src/Fillet.cxx' ] ||
      fail "patch body: does not start at the diff's first line"

    # Markdown only: neither the base nor the test's areas change.
    before="$(step_order_self_test_digest third_party cmake) $(step_order_self_test_digest tools/ui-sketch-test.sh app/sketch)"
    printf '%s\n' '# The port' 'Its patches.' > "$tree/third_party/vcpkg-ports/README.md"
    printf '%s\n' '## 0001' 'The patch test, run so.' > "$tree/third_party/vcpkg-ports/docs/opencascade-patch-tests.md"
    printf '%s\n' '# A case' 'Its steps.' > "$tree/third_party/vcpkg-ports/docs/a-case.md"
    printf '%s\n' '# Another case' > "$tree/third_party/vcpkg-ports/docs/another-case.md"
    printf '%s\n' '# Sketching' 'Its tools.' > "$tree/app/sketch/README.md"
    printf '%s\n' 'cache 2' > "$tree/app/sketch/__pycache__/helper.pyc"
    after="$(step_order_self_test_digest third_party cmake) $(step_order_self_test_digest tools/ui-sketch-test.sh app/sketch)"
    [ "$after" = "$before" ] || fail "digest: a change of Markdown only selects UI tests"

    # A patch's description only: the base stays.
    before=$(step_order_self_test_digest third_party cmake)
    step_order_self_test_patch 'Rounds an edge, and its corner (the case of the report).' '+  return 1;'
    after=$(step_order_self_test_digest third_party cmake)
    [ "$after" = "$before" ] || fail "digest: a change of a patch's description only selects every UI test"

    # A patch's diff: the base changes.
    step_order_self_test_patch 'Rounds an edge, and its corner (the case of the report).' '+  return 2;'
    after=$(step_order_self_test_digest third_party cmake)
    [ "$after" != "$before" ] || fail "digest: a change of a patch's diff selects no UI test"

    # A build file: the base changes, the test's areas stay.
    before="$(step_order_self_test_digest third_party cmake) $(step_order_self_test_digest tools/ui-sketch-test.sh app/sketch)"
    printf '%s\n' 'set(RENDER OFF)' > "$tree/cmake/Ui.cmake"
    after="$(step_order_self_test_digest third_party cmake) $(step_order_self_test_digest tools/ui-sketch-test.sh app/sketch)"
    [ "${after% *}" != "${before% *}" ] || fail "digest: a change of a build file selects no UI test"
    [ "${after#* }" = "${before#* }" ] || fail "digest: a build file changes a test's declared areas"

    # A source in the test's declared area: its areas change, the base stays.
    before=$after
    printf '%s\n' 'int sketch() { return 1; }' > "$tree/app/sketch/sketch.cpp"
    after="$(step_order_self_test_digest third_party cmake) $(step_order_self_test_digest tools/ui-sketch-test.sh app/sketch)"
    [ "${after#* }" != "${before#* }" ] || fail "digest: a change of a declared source selects not its UI test"
    [ "${after% *}" = "${before% *}" ] || fail "digest: a declared source changes the base of every UI test"
    unset -f step_order_self_test_digest step_order_self_test_patch
  fi

  # Every node step books its node through the queue when the check's tests
  # go through it (mitcad_private#396): the default wait, or its own.
  out=$(step_order_node_queue 1 1 "" 60)
  [ "$out" = "--node-wait 60 --queue" ] || fail "node queue: a node step through the queue: \"$out\""
  out=$(step_order_node_queue 1 "" "" 60)
  [ "$out" = "--node-wait 60 --queue" ] || fail "node queue: NODE_QUEUE unset: \"$out\""
  out=$(step_order_node_queue 1 1 300 60)
  [ "$out" = "--node-wait 300 --queue" ] || fail "node queue: the corpus step's own wait: \"$out\""
  out=$(step_order_node_queue 1 0 "" 60)
  [ -z "$out" ] || fail "node queue: NODE_QUEUE=0 keeps a step out of the queue: \"$out\""
  out=$(step_order_node_queue 0 1 "" 60)
  [ -z "$out" ] || fail "node queue: without the queue no wait: \"$out\""
  out=$(step_order_node_queue 0 1 300 60)
  [ "$out" = "--node-wait 300" ] || fail "node queue: without the queue the step's own wait: \"$out\""

  # The check script decides by these and starts its steps in this order.
  check="$(dirname "${BASH_SOURCE[0]}")/check-all.sh"
  # line text: the number of the first line holding the text.
  line() { grep -n -m1 -F -e "$1" "$check" | cut -d: -f1; }
  for want in 'source "$PIPE/tools/check-step-order.sh"' 'step_order_cargo_builds ' 'step_order_cargo_jobs "$mib"' \
    'step_order_ui_beside 1 1 ' 'step_order_local_open ' '--built-beside' 'ui_host_open "$host" || continue' \
    'step_order_ui_nodes ' 'step_order_local_only ' '--no-node' 'ui_host_suits "${pending[$i]}" "$host"' \
    'step_order_queued "$overlap"' '--cargo-messages "$CARGO_MESSAGES"' 'MITCAD_CARGO_MESSAGES=$CARGO_MESSAGES' \
    'beside+=(--queue)' '--queue-ui "$LOGS/ui-queue.tsv"' 'ui_round_queue ${PENDING[@]+"${PENDING[@]}"}' \
    'step_order_ctest_beside_build "$here" "$release" "$runner" "$queued"' \
    'step_order_node_queue "$QUEUE" "${NODE_QUEUE:-1}" "${NODE_WAIT:-}" "$STEP_NODE_WAIT"' \
    'if [ "$runner" = 1 ] && { [ "$QUEUE" = 1 ] || { [ "$QUEUE_ASKED" = 0 ] && queue_up; }; }; then' \
    'beside+=(--build-gate "$TESTRUN_BUILD_GATE")' 'TESTRUN_BUILD_GATE=$gate test_step ctest' \
    'echo ok > "$BUILD_PHASE"' 'echo failed > "$BUILD_PHASE"' \
    'pipeline_mark build-failed' '    build_failed' 'pipeline_mark links-done' 'pipeline_mark rust-done' \
    'beside+=(--built-beside-phase "$CARGO_PHASE")' \
    'while step_order_beside_builds "$CARGO_PHASE" && bg_runs cargo-tests; do' \
    'per=$(step_order_early_job_mib "${MITCAD_CARGO_JOB_MIB:-}")' \
    'jobs=$(cargo_jobs_default "${RESERVE_MIB:-0}" "$per")' \
    'step_order_build_failed "$BUILD_PHASE"' 'step_order_build_gate "$BUILD_PHASE"' \
    'step_order_kill_tree "$pid"' 'step_order_reap_ended ui_ended "${!UI_PIDS[@]}"' \
    'files_digest() { step_order_files_digest "$@"; }' 'files_digest "${UI_BASE[@]}" | ui_base_files' \
    'source "$PIPE/tools/corpus-part-headers.sh"' \
    '[ "$name" != corpus ] || corpus_part_headers "$out/results.tsv" "$out/logs" "$out/changed.txt"' \
    '"$(step_order_patch_body "$patch" | md5sum | cut -d'; do
    grep -qF -e "$want" "$check" || fail "check-all.sh does not use $want"
  done
  local early build beside normal ui_plan_after ui_call queued with_build running defined
  early=$(line 'bg_start cargo-tests cargo_early')
  build=$(line 'step build cmake --build')
  running=$(line '  echo running > "$BUILD_PHASE"')
  with_build=$(grep -n -m1 -x -e '  ctest_beside_build' "$check" | cut -d: -f1)
  defined=$(line 'ctest_step() {')
  queued=$(line '[ "$CTEST_BESIDE_BUILD" = 1 ] || ctest_queued_start')
  beside=$(line 'bg_start ctest-corpus ctest_corpus')
  normal=$(line 'if [ -z "$UI_LOCAL_AFTER" ] && [ "$STEPS_QUEUED" = 0 ]; then')
  ui_call=$(grep -n -m1 -x -e 'ui_step' "$check" | cut -d: -f1)
  # Through the queue the ctest step goes into the background first (unless
  # it runs beside the build step already), the corpus step right after
  # it, before the other orders.
  if [ -z "$queued" ] || [ -z "$beside" ] || [ "$queued" -ge "$beside" ]; then
    fail "check-all.sh does not start the steps through the queue before the other orders" \
      "(${queued:-none}, ${beside:-none})"
  elif [ "$(sed -n "$((queued + 1))p" "$check")" != "  corpus_step" ]; then
    fail "check-all.sh does not start the corpus step right after the ctest step through the queue"
  fi
  # The crates' test build starts before the build step.
  if [ -z "$early" ] || [ -z "$build" ] || [ "$early" -ge "$build" ]; then
    fail "check-all.sh does not start the crates' test build before the build step (${early:-none}, ${build:-none})"
  fi
  # The queue is asked once the test runner is built for the node steps and
  # before the crates' test build and the build step start, so that both
  # book their nodes through it (mitcad_private#396).
  local steps_runner node_ask
  steps_runner=$(line 'echo "== the test runner first, for the heavy steps on the cluster'"'"'s nodes')
  node_ask=$(line '        queue_up || :')
  if [ -z "$steps_runner" ] || [ -z "$node_ask" ] || [ -z "$early" ] || [ "$steps_runner" -ge "$node_ask" ] ||
    [ "$node_ask" -ge "$early" ]; then
    fail "check-all.sh does not ask the queue after the runner for the node steps and before the crates' test build" \
      "(${steps_runner:-none}, ${node_ask:-none}, ${early:-none})"
  fi
  # The ctest step beside the build step (mitcad#2964): defined above it,
  # started after the crates' test build and after the build step's state
  # says "running", before the build step.
  if [ -z "$defined" ] || [ -z "$with_build" ] || [ "$defined" -ge "$with_build" ]; then
    fail "check-all.sh does not define the ctest step before it may start beside the build step" \
      "(${defined:-none}, ${with_build:-none})"
  elif [ -z "$early" ] || [ -z "$running" ] || [ -z "$build" ] || [ "$early" -ge "$with_build" ] ||
    [ "$running" -ge "$with_build" ] || [ "$with_build" -ge "$build" ]; then
    fail "check-all.sh does not start the ctest step beside the build step after the crates' test build" \
      "and the build's state, before the build step (${early:-none}, ${running:-none}, ${with_build:-none}, ${build:-none})"
  fi
  # The ctest step's own crates' test build after the group beside
  # (mitcad#3025): the runner is told the group's state before it starts,
  # and ctest -j waits for the group's end before it runs. The runner's run
  # is test_step's command line (`runner=(...)`), not the corpus step's
  # question of its memory need before it (`--memory-need`, a dry run,
  # mitcad#4759), which starts no test.
  local told runner_run waits fallback_run
  told=$(line 'beside+=(--built-beside-phase "$CARGO_PHASE")')
  runner_run=$(line 'runner=("$TESTRUN_BIN" --build "$BUILD" --schedule')
  waits=$(line 'while step_order_beside_builds "$CARGO_PHASE" && bg_runs cargo-tests; do')
  fallback_run=$(line 'step "$name" ctest --preset dev -j')
  if [ -z "$told" ] || [ -z "$runner_run" ] || [ "$told" -ge "$runner_run" ]; then
    fail "check-all.sh does not tell the test runner the state of the crates' test build beside" \
      "before it starts (${told:-none}, ${runner_run:-none})"
  fi
  if [ -z "$waits" ] || [ -z "$fallback_run" ] || [ "$waits" -ge "$fallback_run" ]; then
    fail "check-all.sh's ctest -j does not wait for the crates' test build beside" \
      "(${waits:-none}, ${fallback_run:-none})"
  fi
  # With nodes the ctest step goes into the background before the UI step;
  # without them the ctest step, then the UI tests' plan, then the UI step.
  if [ -z "$beside" ] || [ -z "$normal" ] || [ -z "$ui_call" ] || [ "$beside" -ge "$normal" ] ||
    [ "$normal" -ge "$ui_call" ]; then
    fail "check-all.sh does not start the ctest step beside the UI tests before its usual order" \
      "(${beside:-none}, ${normal:-none}, ${ui_call:-none})"
  else
    [ "$(sed -n "$((normal + 1))p" "$check")" = "  ctest_step" ] ||
      fail "check-all.sh's usual order does not start with the ctest step"
    ui_plan_after=$(awk -v from="$normal" -v to="$ui_call" 'NR > from && NR < to && $0 == "  ui_plan" { print NR; exit }' "$check")
    [ -n "$ui_plan_after" ] || fail "check-all.sh does not plan the UI tests after the ctest step without nodes"
  fi

  [ "$failed" = 0 ] && echo "check-step-order: self-test passed"
  return "$failed"
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  case ${1:-} in
    --self-test) step_order_self_test "${2:-}"; exit ;;
    *) sed -n '3,/^$/{s/^# \{0,1\}//;p}' "$0"; exit 2 ;;
  esac
fi
