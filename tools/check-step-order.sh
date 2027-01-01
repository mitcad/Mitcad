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
#                    limit), which needs nothing the build makes; in a check
#                    whose caller frees its build lock on the phase file it
#                    compiles on a node, asked for while the build step runs,
#                    or here only after the build step, when that lock is
#                    free (phase rust-later); with the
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
#   step_order_build_over PHASE_FILE
#       0 when the build step has ended (its state says ok or failed): the
#       crates' test build then stops asking for a node
#   step_order_on_node LOG
#       the node the test runner placed a step on, from the step's lines
#       (check-logs/<step>.node-step.log, "on <host> ("); 1 while there is none
#   step_order_test_gate_prio GIVEN FREED
#       the compile gate's priority (MITCAD_GATE_PRIO) of what the ctest step
#       compiles: the one GIVEN, else "check" when the caller frees its build
#       lock at compile-done (FREED 1), so that a crates' test build of the
#       ctest step's own yields to the next check's build; else nothing
#   step_order_phases_to_done PHASE_FILE ID
#       the phases of the check ID in the pipeline's phase file that led to
#       compile-done, with ", " between (check-all's line on the crates' tests)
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

step_order_build_over() {
  local word=""
  read -r word _ 2> /dev/null < "$1"
  [ "$word" = ok ] || [ "$word" = failed ]
}

step_order_on_node() {
  local host
  host=$(sed -n 's/^mitcad-testrun --step-on-node: on \([^ ]*\) (.*/\1/p' "$1" 2> /dev/null | tail -n 1)
  [ -n "$host" ] && echo "$host"
}

step_order_test_gate_prio() {
  if [ -n "$1" ]; then
    echo "$1"
  elif [ "$2" = 1 ]; then
    echo check
  fi
}

step_order_phases_to_done() {
  awk -v id="$2" '$1 != id { next }
    $2 == "compile-done" { print said; exit }
    { said = said (said == "" ? "" : ", ") $2 }' "$1" 2> /dev/null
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
  local file body files=() patches=()
  while IFS= read -r -d '' file; do
    files+=("$file")
    case $file in
      *.patch)
        body=$(step_order_patch_body "$file" | md5sum)
        patches+=("${body%% *}  $file")
        ;;
    esac
  done < <(find "$@" -type f -not -path '*/__pycache__/*' -not -name '*.md' -print0 2> /dev/null | sort -z)
  [ ${#files[@]} -gt 0 ] || return 0
  if [ ${#patches[@]} -eq 0 ]; then
    printf '%s\0' "${files[@]}" | xargs -0 md5sum
    return
  fi
  # md5sum's line: 32 digits, two spaces, the path from column 35.
  printf '%s\0' "${files[@]}" | xargs -0 md5sum |
    awk 'NR == FNR { if ($0 != "") body[substr($0, 35)] = $0; next }
      { path = substr($0, 35); print ((path in body) ? body[path] : $0) }' \
      <(printf '%s\n' "${patches[@]}") -
}

step_order_node_queue() {
  local queue=$1 node_queue=${2:-1} wait=${3:-} default_wait=$4
  if [ "$queue" = 1 ] && [ "$node_queue" != 0 ]; then
    echo "--node-wait ${wait:-$default_wait} --queue"
  elif [ -n "$wait" ]; then
    echo "--node-wait $wait"
  fi
}

# The crates' test build and its caller's lock, run as the check script has
# it: the functions themselves, cut out of the script CHECK, with stand-ins
# for the node (node_try), the build here (scope-memory.sh) and the ctest
# plan; nothing compiles. Each case in a folder of its own under DIR
# (overwritten). Part of the self-test: reports by its fail.
# No case waits for a time (mitcad#6847): each side goes on when the other
# has written into the case's folder that it got there (a phase, "asked",
# "looks", "node"); the pauses between two looks at a file order nothing.
step_order_self_test_crates() {
  local dir=$1 check=$2 name text main functions=""
  # mapfile and BASHPID are the check script's own need; an older bash
  # (macOS's) skips the cases.
  [ "${BASH_VERSINFO[0]}" -ge 4 ] || return 0
  # Cut out once; each case defines them in its own subshell.
  for name in pipeline_mark cargo_node_taken cargo_ask_node cargo_later build_passed cargo_where cargo_early; do
    text=$(awk -v head="$name() {" '$0 == head { on = 1 } on { print } on && $0 == "}" { exit }' "$check")
    [ -n "$text" ] || fail "crates: check-all.sh has no function $name"
    functions+=$text$'\n'
  done
  # crates_use name: the case's files; crates_new name: emptied too.
  crates_use() {
    LOGS=$dir/crates-$1
    PIPE=$LOGS
    PIPELINE_ID=$1
    PIPELINE_PHASE=$LOGS/pipeline.phase
    COMPILE_DONE_AT=$LOGS/compile-done.time
    BUILD_PHASE=$LOGS/build.phase
    CARGO_PHASE=$LOGS/cargo-tests.phase
    CARGO_BUILDS=$LOGS/cargo-tests.builds
    CARGO_MESSAGES=$LOGS/cargo-messages
    CARGO_WHERE=$LOGS/cargo-tests.where
  }
  crates_new() {
    local file
    crates_use "$1"
    mkdir -p "$LOGS/tools" || return 1
    for file in "$PIPELINE_PHASE" "$COMPILE_DONE_AT" "$CARGO_PHASE" "$CARGO_BUILDS" "$CARGO_WHERE" \
      "$LOGS/asked" "$LOGS/asker" "$LOGS/looks" "$LOGS/node" "$LOGS/built" "$LOGS/out" \
      "$LOGS/cargo-tests.node-step.log"; do
      : > "$file"
    done
    echo running > "$BUILD_PHASE"
    printf '%s\t%s\t%s\t%s\n' core.cargo_build run f1 changed > "$LOGS/plan"
    # The build here: the compile gate's variables it gets, a line a build.
    printf '%s\n' 'echo "here prio=${MITCAD_GATE_PRIO:-} hold=${MITCAD_GATE_HOLD_WAIT:-}" >> "${1%/*}/built"' \
      > "$LOGS/tools/scope-memory.sh"
  }
  crates_pause() { command sleep 0.05; }
  # crates_wait command...: until the command succeeds; 1 when it has not
  # after 1200 looks (a minute at least), which only a hang reaches.
  crates_wait() {
    local i
    for ((i = 0; i < 1200; i++)); do
      "$@" && return 0
      crates_pause
    done
    return 1
  }
  # crates_until file text: until the file has the line.
  crates_until() {
    crates_wait grep -qxE -e "$2" "$1" ||
      fail "crates, $LOGS: no line \"$2\" in ${1##*/}: $(tr '\n' ';' < "$1")"
  }
  # crates_gone pid: 0 when the process has ended.
  crates_gone() { ! kill -0 "$1" 2> /dev/null; }
  # crates_ended pid: waits for the group's end.
  crates_ended() {
    if ! crates_wait crates_gone "$1"; then
      fail "crates, $LOGS: the crates' test build does not end"
      step_order_kill_tree "$1"
    fi
    wait "$1" 2> /dev/null
  }
  # crates_looks pid: until the group has looked at the build step's state
  # three times more and still asks for a node: whatever this shell wrote
  # before, the group has seen and has not gone on from.
  crates_looks() {
    local from
    from=$(grep -c . "$LOGS/looks")
    crates_wait crates_looked "$1" $((from + 3)) || fail "crates, $LOGS: the group does not look at the build step's state"
    ! crates_gone "$1" || fail "crates, $LOGS: the group ended while it was to ask for a node"
  }
  # crates_looked pid count: 0 at that many looks, or when the group ended.
  crates_looked() {
    crates_gone "$1" || [ "$(grep -c . "$LOGS/looks")" -ge "$2" ]
  }
  # crates_is what file text: the file is the text, its lines joined by ";".
  crates_is() {
    local got
    got=$(tr '\n' ';' < "$2")
    [ "${got%;}" = "$3" ] || fail "crates, $1: ${2##*/} is \"${got%;}\", not \"$3\""
  }
  # crates_phases what text: the check's phases up to compile-done, without
  # its name (a later rust-done may have come already).
  crates_phases() {
    local got
    got=$(sed "s/^$PIPELINE_ID //; /^compile-done\$/q" "$PIPELINE_PHASE" | tr '\n' ' ')
    [ "${got% }" = "$2" ] || fail "crates, $1: the phases are \"${got% }\", not \"$2\""
  }
  # crates_said what regex: the check's one line on the build.
  crates_said() {
    local got
    got=$(cargo_where)
    [[ $got =~ $2 ]] || fail "crates, $1: the check's line is \"$got\", not \"$2\""
  }
  # The build step passes: what the main shell does after it.
  crates_build_ok() { build_passed >> "$LOGS/out"; }
  crates_begin() {
    failed=0
    set -u
    unset MITCAD_CHECK_SLICE MITCAD_GATE_PRIO MITCAD_GATE_HOLD_WAIT MITCAD_CARGO_JOB_MIB NODE_WAIT
    eval "$functions"
    command -v flock > /dev/null 2>&1 || flock() { :; }
    # The group's wait between two looks at the build step's state
    # (cargo_ask_node): a line in "looks" for each, for crates_looks.
    sleep() {
      echo look >> "$LOGS/looks"
      crates_pause
    }
    now_us() { echo 0; }
    seconds_since() { echo 0; }
    record() { :; }
    cargo_jobs_default() { echo 2; }
    scope_memory_summary() { :; }
    scope_memory_value() { :; }
    scope_memory_cargo_units() { :; }
    ctest_plan() { cp "$LOGS/plan" "$LOGS/$1.tsv"; }
    # The node: none while the file "node" is empty; it builds while the
    # file says "takes", and then has built ("built") or is lost ("lost").
    # "asker": the request's process.
    node_try() {
      echo "$BASHPID" > "$LOGS/asker"
      echo "${NODE_WAIT:-own}" >> "$LOGS/asked"
      while [ ! -s "$LOGS/node" ]; do
        [ "${NODE_WAIT:-0}" -gt 0 ] || return 75
        crates_pause
      done
      echo "mitcad-testrun --step-on-node: on node-7 (10.0.0.7): 20 threads" > "$LOGS/$1.node-step.log"
      while ! grep -qE '^(built|lost)$' "$LOGS/node"; do crates_pause; done
      grep -qx built "$LOGS/node" || return 75
      echo "on node-7" >> "$LOGS/built"
    }
    GATE_BUDGET_MIB=""
    CARGO_BUILD_JOBS=2
    RESERVE_MIB=0
    NODE_STEPS=1
    CARGO_LATER=1
    CARGO_NODE_WAIT=7200
    CARGO_NODE=""
    CARGO_WAITED=0
    CARGO_ASKED=0
  }

  # No node while the build step runs: one request all that time, nothing
  # compiled here, the lock free as soon as the build step has passed, and
  # only then the build here, yielding (check priority) and starting nothing
  # while a release holds the lock (the hold's wait).
  (
    crates_begin
    crates_new no-node
    cargo_early >> "$LOGS/out" 2>&1 &
    crates_until "$LOGS/asked" 7200
    crates_looks $!
    crates_is "no node, the build step running" "$LOGS/built" ""
    crates_phases "no node, the build step running" ""
    crates_build_ok
    crates_phases "no node, the build step passed" "links-done rust-later compile-done"
    crates_ended $!
    crates_is "no node" "$LOGS/asked" 7200
    crates_is "no node" "$LOGS/built" "here prio=check hold=1"
    crates_is "no node" "$CARGO_PHASE" ok
    crates_said "no node" "^== pipeline: crates' tests: compiled here at .* \(no node took it in [0-9]+ s, .*\); the lock's end: compile-done at [0-9:]+ \(links-done, rust-later\)$"
    exit "$failed"
  ) || failed=1

  # The same with a main shell that comes to each of its marks late: the
  # group has looked at the build step's state again before each one, and is
  # not told of the build step's end before rust-later is marked
  # (mitcad#6847: told first, it built and marked rust-done in its place).
  (
    crates_begin
    crates_new late-marks
    eval "crates_real_$(declare -f pipeline_mark)"
    main=$BASHPID
    pipeline_mark() {
      [ "$BASHPID" != "$main" ] || crates_looks "$name"
      crates_real_pipeline_mark "$1"
    }
    cargo_early >> "$LOGS/out" 2>&1 &
    name=$!
    crates_until "$LOGS/asked" 7200
    crates_build_ok
    crates_phases "late marks" "links-done rust-later compile-done"
    crates_ended "$name"
    crates_is "late marks" "$LOGS/asked" 7200
    crates_is "late marks" "$LOGS/built" "here prio=check hold=1"
    exit "$failed"
  ) || failed=1

  # A node that has the room only later in the build step takes it, and the
  # lock is free when the build step has passed, the node still building.
  (
    crates_begin
    crates_new node-later
    cargo_early >> "$LOGS/out" 2>&1 &
    crates_until "$LOGS/asked" 7200
    crates_looks $!
    echo takes > "$LOGS/node"
    crates_until "$PIPELINE_PHASE" "node-later rust-on-node"
    crates_build_ok
    crates_phases "a node later" "rust-on-node links-done compile-done"
    echo built > "$LOGS/node"
    crates_ended $!
    crates_is "a node later" "$LOGS/built" "on node-7"
    crates_is "a node later" "$CARGO_PHASE" ok
    crates_said "a node later" "tests: compiled on node-7, which took it after [0-9]+ s; .* \(rust-on-node, links-done\)$"
    exit "$failed"
  ) || failed=1

  # A node lost in the middle of the build step, and one lost after the lock
  # was freed: built here at once, both times at check priority and without
  # holding the lock.
  (
    crates_begin
    crates_new lost-early
    echo takes > "$LOGS/node"
    cargo_early >> "$LOGS/out" 2>&1 &
    crates_until "$PIPELINE_PHASE" "lost-early rust-on-node"
    echo lost > "$LOGS/node"
    crates_ended $!
    crates_is "a node lost early" "$BUILD_PHASE" running
    crates_is "a node lost early" "$LOGS/built" "here prio=check hold=1"
    crates_build_ok
    crates_phases "a node lost early" "rust-on-node rust-done links-done compile-done"
    crates_said "a node lost early" "\(node-7 took it after [0-9]+ s and was lost\)"
    crates_new lost-late
    echo takes > "$LOGS/node"
    cargo_early >> "$LOGS/out" 2>&1 &
    crates_until "$PIPELINE_PHASE" "lost-late rust-on-node"
    crates_build_ok
    crates_phases "a node lost late" "rust-on-node links-done compile-done"
    crates_is "a node lost late, before" "$LOGS/built" ""
    echo lost > "$LOGS/node"
    crates_ended $!
    crates_is "a node lost late" "$LOGS/built" "here prio=check hold=1"
    crates_said "a node lost late" "and was lost\); .* \(rust-on-node, links-done\)$"
    exit "$failed"
  ) || failed=1

  # The build step fails during the wait: the request ends and nothing is
  # built, here or on a node that is free a moment later; no phase says that
  # the check compiles no more.
  (
    crates_begin
    crates_new build-fails
    cargo_early >> "$LOGS/out" 2>&1 &
    crates_until "$LOGS/asked" 7200
    pipeline_mark build-failed >> "$LOGS/out"
    echo failed > "$BUILD_PHASE"
    crates_ended $!
    echo built > "$LOGS/node"
    # Nothing is left that could take that node.
    crates_gone "$(cat "$LOGS/asker")" || fail "crates, the build failed: the request for a node goes on"
    crates_is "the build failed" "$LOGS/built" ""
    crates_is "the build failed" "$CARGO_PHASE" failed
    crates_phases "the build failed" build-failed
    exit "$failed"
  ) || failed=1

  # A plan still being made when the build step ends holds no lock; a node
  # is then asked for once, without waiting. A plan that names no build of
  # them asks for none.
  (
    crates_begin
    crates_new plan-late
    crates_build_ok
    crates_phases "a late plan" "links-done rust-later compile-done"
    cargo_early >> "$LOGS/out" 2>&1 &
    crates_ended $!
    crates_is "a late plan" "$LOGS/asked" 0
    crates_is "a late plan" "$LOGS/built" "here prio=check hold=1"
    crates_new plan-none
    printf '%s\t%s\t%s\t%s\n' core.model run f3 changed > "$LOGS/plan"
    cargo_early >> "$LOGS/out" 2>&1 &
    crates_ended $!
    crates_build_ok
    crates_is "no build planned" "$LOGS/asked" ""
    crates_is "no build planned" "$LOGS/built" ""
    crates_phases "no build planned" "rust-done links-done compile-done"
    crates_said "no build planned" "tests: none beside the build step "
    exit "$failed"
  ) || failed=1

  # A caller that does not free its lock on the phase file (a release, a run
  # by hand): one request of the steps' own wait, then here beside the build
  # step at the check's own priority; without node steps no request.
  (
    crates_begin
    CARGO_LATER=0
    crates_new no-caller
    cargo_early >> "$LOGS/out" 2>&1 &
    crates_ended $!
    crates_is "no caller" "$BUILD_PHASE" running
    crates_is "no caller" "$LOGS/asked" own
    crates_is "no caller" "$LOGS/built" "here prio= hold="
    crates_build_ok
    crates_phases "no caller" "rust-done links-done compile-done"
    NODE_STEPS=0
    crates_new no-node-steps
    cargo_early >> "$LOGS/out" 2>&1 &
    crates_ended $!
    crates_is "no node steps" "$LOGS/asked" ""
    crates_is "no node steps" "$LOGS/built" "here prio= hold="
    exit "$failed"
  ) || failed=1

  # Two bundles side by side, one node: each frees its own lock at its own
  # build step's end, the one with the node and the one without. In one
  # phase file the marks of one check never end the other's lock.
  (
    crates_begin
    crates_new first
    cargo_early >> "$LOGS/out" 2>&1 &
    name=$!
    crates_until "$LOGS/asked" 7200
    crates_new second
    echo takes > "$LOGS/node"
    cargo_early >> "$LOGS/out" 2>&1 &
    crates_until "$PIPELINE_PHASE" "second rust-on-node"
    crates_use first
    crates_build_ok
    crates_phases "two bundles, the first" "links-done rust-later compile-done"
    crates_ended "$name"
    crates_is "two bundles, the first" "$LOGS/built" "here prio=check hold=1"
    crates_use second
    crates_phases "two bundles, the second" rust-on-node
    crates_build_ok
    crates_phases "two bundles, the second" "rust-on-node links-done compile-done"
    echo built > "$LOGS/node"
    crates_ended $!
    crates_is "two bundles, the second" "$LOGS/built" "on node-7"
    crates_new one-file
    PIPELINE_ID=a
    pipeline_mark links-done >> "$LOGS/out"
    PIPELINE_ID=b
    pipeline_mark rust-later >> "$LOGS/out"
    crates_is "one phase file" "$PIPELINE_PHASE" "a links-done;b rust-later"
    PIPELINE_ID=a
    cargo_later >> "$LOGS/out"
    crates_is "one phase file" "$PIPELINE_PHASE" "a links-done;b rust-later;a rust-later;a compile-done"
    exit "$failed"
  ) || failed=1
  unset -f crates_use crates_new crates_pause crates_wait crates_until crates_gone crates_ended crates_looks \
    crates_looked crates_is crates_phases crates_said crates_build_ok crates_begin
}

# The compile gates (W-312): compile_gate, cut out of the script CHECK, with
# two made-up gates under DIR that answer --budget; nothing compiles. Part of
# the self-test: reports by its fail.
step_order_self_test_gate() {
  local dir=$1/gate check=$2 row text cxx rust gone cache=/no/cache out line name given wrapper chain want
  text=$(awk '$0 == "compile_gate() {" { on = 1 } on { print } on && $0 == "}" { exit }' "$check")
  [ -n "$text" ] || fail "gate: check-all.sh has no function compile_gate"
  grep -qx -e compile_gate "$check" || fail "gate: check-all.sh does not call compile_gate"
  mkdir -p "$dir" || return 1
  cxx=$dir/cxx-gate rust=$dir/rust-gate gone=$dir/no-such-gate
  # Different budgets: only the first gate's counts.
  printf '%s\n' '#!/bin/sh' '[ "$1" = --budget ] && echo 4096' > "$cxx"
  printf '%s\n' '#!/bin/sh' '[ "$1" = --budget ] && echo 1' > "$rust"
  chmod +x "$cxx" "$rust"
  # Each line: the case, MITCAD_RUSTC_GATE, RUSTC_WRAPPER and
  # MITCAD_GATE_CHAIN before ("none": not set), the two after.
  for row in "not set|none|none|none|$cxx none" \
    "not set, a wrapper before|none|$cache|none|$cxx $cache" \
    "set|$rust|none|none|$rust none" \
    "set, a wrapper before|$rust|$cache|none|$rust $cache" \
    "set, the first gate before|$rust|$cxx|none|$rust none" \
    "set, the Rust gate before|$rust|$rust|none|$rust none" \
    "set, by another path|$rust|$dir/../gate/cxx-gate|none|$rust none" \
    "set, a gate in the chain|$rust|$rust|$cxx|$rust none" \
    "not there|$gone|none|none|$cxx none" \
    "not there, the Rust gate before|$gone|$gone|none|$cxx none"; do
    IFS='|' read -r name given wrapper chain want <<< "$row"
    out=$(
      unset MITCAD_RUSTC_GATE RUSTC_WRAPPER MITCAD_GATE_CHAIN
      DRY=0 CARGO_BUILD_JOBS=3 MITCAD_COMPILE_GATE=$cxx
      [ "$given" = none ] || MITCAD_RUSTC_GATE=$given
      [ "$wrapper" = none ] || RUSTC_WRAPPER=$wrapper
      [ "$chain" = none ] || MITCAD_GATE_CHAIN=$chain
      eval "$text"
      compile_gate
      echo "$RUSTC_WRAPPER ${MITCAD_GATE_CHAIN:-none} $GATE_BUDGET_MIB $CARGO_BUILD_JOBS"
    )
    line=$(tail -n 1 <<< "$out")
    [ "$line" = "$want 4096 3" ] || fail "gate, $name: \"$line\", not \"$want 4096 3\""
    case $name in
      "not set")
        [ "$(head -n 1 <<< "$out")" = "== pipeline: gate: every compile takes memory from $cxx (budget 4096M; rustc through RUSTC_WRAPPER, C++ compiles and links through the configure's launchers); cargo jobs 3" ] ||
          fail "gate, $name, the output: $out" ;;
      "set")
        [[ $out == *"RUSTC_WRAPPER, its own gate $rust, C++ "* ]] || fail "gate, $name, the output: $out" ;;
      "not there")
        [[ $out == *"MITCAD_RUSTC_GATE $gone is not an executable file; rustc goes through $cxx"* ]] ||
          fail "gate, $name, the output: $out" ;;
    esac
  done
}

# step_order_self_test_dir [DIR]: where the self-test's scratch files go: the
# folder the test runner made for this test alone (TMPDIR, mitcad-test-...: on
# the machine the test runs on, removed after it), else DIR (default
# build/check-step-order-self-test in the checkout). A check node reaches the
# build folder over the network, and each small file the cases write, look at
# and lock there waits for the file server (mitcad#7509).
step_order_self_test_dir() {
  local own=${TMPDIR:-}
  own=${own%/}
  if [[ ${own##*/} == mitcad-test-* ]] && [ -d "$own" ]; then
    echo "$own/check-step-order"
  else
    echo "${1:-$(dirname "${BASH_SOURCE[0]}")/../build/check-step-order-self-test}"
  fi
}

# The self-test: its scratch files, overwritten by each run, in the folder
# step_order_self_test_dir names for the one given.
step_order_self_test() {
  local failed=0 out dir plan phase check want
  fail() {
    echo "FAIL: $*" >&2
    failed=1
  }
  dir=$(step_order_self_test_dir "${1:-}")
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

  # The crates' test build asks for a node until the build step has ended;
  # the node it got, from the step's lines.
  for want in ok failed; do
    echo "$want" > "$phase"
    step_order_build_over "$phase" || fail "build over: \"$want\" goes on asking for a node"
  done
  for want in none running "" okay; do
    echo "$want" > "$phase"
    ! step_order_build_over "$phase" || fail "build over: \"$want\" ends the wait for a node"
  done
  ! step_order_build_over "$dir/no-such-phase" || fail "build over: no state file ends the wait for a node"
  printf '%s\n' 'mitcad-testrun --step-on-node: the queue holds a node for it until one has 11.0 GiB' \
    'mitcad-testrun --step-on-node: no free node now (the test queue: no node yet): it waits for one up to 7200 s' \
    > "$dir/node-step.log"
  ! out=$(step_order_on_node "$dir/node-step.log") || fail "on node: \"$out\" while it waits"
  echo 'mitcad-testrun --step-on-node: on node-7 (10.0.0.7): 20 threads, after 143 s waiting' >> "$dir/node-step.log"
  out=$(step_order_on_node "$dir/node-step.log")
  [ "$out" = node-7 ] || fail "on node: \"$out\", not node-7"
  ! step_order_on_node "$dir/no-such-log" > /dev/null || fail "on node: a missing log names one"

  # What the ctest step compiles yields to the next check's build when the
  # lock is free by then; a priority given stays.
  [ "$(step_order_test_gate_prio "" 1)" = check ] || fail "test gate prio: the lock freed at compile-done"
  [ -z "$(step_order_test_gate_prio "" 0)" ] || fail "test gate prio: a caller that keeps its lock"
  [ "$(step_order_test_gate_prio low 1)" = low ] || fail "test gate prio: the one given"

  # The phases up to compile-done, of this check only.
  printf '%s\n' 'a links-done' 'b rust-done' 'a rust-later' 'a compile-done' 'a rust-done' > "$dir/pipeline.phase"
  out=$(step_order_phases_to_done "$dir/pipeline.phase" a)
  [ "$out" = "links-done, rust-later" ] || fail "phases to done: \"$out\""
  out=$(step_order_phases_to_done "$dir/pipeline.phase" b)
  [ -z "$out" ] || fail "phases to done, no compile-done: \"$out\""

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
    # Ended by the kill below, long before its time.
    sleep 600 9>&- &
    long=$!
    for job in 1 2 3; do
      : 9>&- &
      quick+=("$!")
    done
    # Until the three have ended (a minute at least, which only a hang reaches).
    for _ in $(seq 1200); do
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
  # Some hundred reads of it follow: from one copy beside the scratch files.
  check=$dir/check-all.sh
  if ! cat "$(dirname "${BASH_SOURCE[0]}")/check-all.sh" > "$check"; then
    fail "check-all.sh cannot be copied to $check"
    return 1
  fi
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
    '"$(step_order_patch_body "$patch" | md5sum | cut -d' \
    '[ "$NODE_STEPS" = 0 ] || ! caller_frees_lock || CARGO_LATER=1' \
    'prio=$(step_order_test_gate_prio "${MITCAD_GATE_PRIO:-}" "$on")' 'MITCAD_GATE_PRIO=$prio \'; do
    grep -qF -e "$want" "$check" || fail "check-all.sh does not use $want"
  done
  # The crates' test build frees the caller's lock with the build step's
  # end: cargo_later right after links-done, both before the groups are told
  # that the build step has passed (mitcad#6847), and the line on it after
  # the last group's end.
  grep -x -A1 -e '  pipeline_mark links-done' "$check" | grep -qx -e '  cargo_later' ||
    fail "check-all.sh does not mark rust-later right after links-done"
  grep -x -A1 -e '  cargo_later' "$check" | grep -qxF -e '  echo ok > "$BUILD_PHASE"' ||
    fail "check-all.sh does not say that the build step has passed right after its marks"
  [ "$(grep -cF -e 'echo ok > "$BUILD_PHASE"' "$check")" = 1 ] ||
    fail "check-all.sh says that the build step has passed in more than one place"
  grep -x -A1 -e '  build_where "$build_start" ok' "$check" | grep -qx -e '  build_passed' ||
    fail "check-all.sh does not call build_passed after the build step"
  grep -x -A1 -e 'bg_join corpus' "$check" | grep -qx -e cargo_where ||
    fail "check-all.sh does not say where the crates' tests compiled after its groups"
  step_order_self_test_crates "$dir" "$check"
  step_order_self_test_gate "$dir" "$check"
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
