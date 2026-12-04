#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The memory of the work in a systemd scope of its own (mitcad#3010): what
# tools/check-all.sh records for the crates' test build beside the build
# step (core.cargo_build, core.cargo_build_release), next to its time.
#
# Usage:
#   tools/scope-memory.sh OUT COMMAND...
#       runs the command and, when it ends, writes OUT (key=value lines):
#         status=       the command's exit status (also this script's)
#         seconds=      its wall time, to a tenth
#         peak=         the cgroup's memory.peak, bytes (cgroup v2, Linux
#                       5.19 or later): the most it held since the scope
#                       started, the page cache included (a cargo build's
#                       artefacts it wrote and read; the kernel reclaims
#                       that cache under the limit)
#         working_set=  the largest working set seen, bytes: memory.current
#                       less the page cache (memory.stat's active_file and
#                       inactive_file), sampled each second, as the test
#                       runner measures a test (tools/testrun, sys/unix.rs)
#         limit=        the cgroup's memory.max, bytes (absent when it has
#                       none): a peak at it is the page cache filling the
#                       scope, not what the work needed
#       The cgroup is this process's own (/proc/self/cgroup), so run it as
#       the command of `systemd-run --user --scope … --`: in the caller's
#       own cgroup it would measure everything else there too.
#       SCOPE_MEMORY_CGROUP names another cgroup folder (the self-test).
#       Without a cgroup v2 folder only status and seconds are written.
#   tools/scope-memory.sh --self-test [DIR]
#       the self-test (the ctest repo.scope-memory); its scratch files in
#       DIR, overwritten by each run (default build/scope-memory-self-test).
#
# Sourced by tools/check-all.sh:
#   scope_memory_size BYTES       a size as the check prints it: 14.2G, 850M
#   scope_memory_value OUT KEY    a value of OUT (empty when not there)
#   scope_memory_summary OUT      "peak 14.2G, working set 9.8G" (what OUT
#                                 has of the two; empty without either);
#                                 "peak 24.0G (its limit), …" when the peak
#                                 is within 1 % of the scope's limit
#   scope_memory_cargo_units FILE...
#                                 what a cargo build compiled, from its JSON
#                                 messages (compiler-artifact): "built 96 of
#                                 168 own units, 0 of 310 dependencies" (own:
#                                 the workspace's path packages; the rest
#                                 were fresh); empty without such messages.
#                                 All built is a full rebuild, dependencies
#                                 too a cold one.

# A file that may be missing is read with `2> /dev/null < FILE`: redirections
# apply from left to right, so with `< FILE 2> /dev/null` the shell reports
# the missing file before stderr is redirected (mitcad#3062).

# scope_memory_cgroup: this process's cgroup v2 folder (or
# SCOPE_MEMORY_CGROUP), empty without one.
scope_memory_cgroup() {
  local line dir
  if [ -n "${SCOPE_MEMORY_CGROUP:-}" ]; then
    dir=$SCOPE_MEMORY_CGROUP
  else
    while IFS= read -r line; do
      case $line in 0::*) dir=/sys/fs/cgroup${line#0::} ;; esac
    done 2> /dev/null < /proc/self/cgroup
  fi
  [ -n "${dir:-}" ] && [ -r "$dir/memory.current" ] && echo "$dir"
  return 0
}

# scope_memory_working_set DIR: the cgroup's memory.current less its page
# cache, bytes (0 when unreadable). Builtins only: it runs each second.
scope_memory_working_set() {
  local current=0 cache=0 key value
  read -r current 2> /dev/null < "$1/memory.current" || current=0
  [[ $current =~ ^[0-9]+$ ]] || current=0
  while read -r key value; do
    case $key in active_file | inactive_file)
      [[ $value =~ ^[0-9]+$ ]] && cache=$((cache + value)) ;;
    esac
  done 2> /dev/null < "$1/memory.stat"
  if [ "$current" -gt "$cache" ]; then
    echo $((current - cache))
  else
    echo 0
  fi
}

# scope_memory_size bytes: GiB to a tenth from 1 GiB on, MiB below it.
scope_memory_size() {
  local bytes=$1 tenths
  [[ $bytes =~ ^[0-9]+$ ]] || return 0
  if [ "$bytes" -ge 1073741824 ]; then
    tenths=$(((bytes * 10 + 536870912) / 1073741824))
    echo "$((tenths / 10)).$((tenths % 10))G"
  else
    echo "$(((bytes + 524288) / 1048576))M"
  fi
}

# scope_memory_value out key: the value of key=… in the file.
scope_memory_value() {
  local line
  while IFS= read -r line; do
    case $line in "$2="*) echo "${line#*=}"; return 0 ;; esac
  done 2> /dev/null < "$1"
  return 0
}

scope_memory_summary() {
  local peak working limit bytes parts=()
  bytes=$(scope_memory_value "$1" peak)
  limit=$(scope_memory_value "$1" limit)
  peak=$(scope_memory_size "$bytes")
  working=$(scope_memory_size "$(scope_memory_value "$1" working_set)")
  # A peak at the limit (24.0G of a 24576M scope in most of the check's rows
  # on 2.–3.12.2026) is the page cache the kernel let fill it.
  if [ -n "$peak" ] && [[ $limit =~ ^[0-9]+$ ]] && [ "$limit" -gt 0 ] &&
    [ "$((bytes / 1048576 * 100))" -ge "$((limit / 1048576 * 99))" ]; then
    peak="$peak (its limit)"
  fi
  [ -z "$peak" ] || parts+=("peak $peak")
  [ -z "$working" ] || parts+=("working set $working")
  local IFS=,
  local text="${parts[*]}"
  echo "${text//,/, }"
}

# scope_memory_cargo_units file...: what the cargo build whose JSON messages
# the files hold compiled, own units and dependencies (missing files are
# skipped). Each compiler-artifact message is one line; "fresh":true marks a
# unit cargo found up to date, and the workspace's packages have path+file
# package ids.
scope_memory_cargo_units() {
  local file artefacts="" total own fresh own_fresh
  for file in "$@"; do
    [ -s "$file" ] || continue
    artefacts+=$(grep -h '"reason":"compiler-artifact"' "$file" 2> /dev/null)$'\n'
  done
  total=$(printf '%s' "$artefacts" | grep -c '"reason":"compiler-artifact"')
  [ "${total:-0}" -gt 0 ] || return 0
  own=$(printf '%s' "$artefacts" | grep -c '"package_id":"path+file:')
  fresh=$(printf '%s' "$artefacts" | grep -c '"fresh":true')
  own_fresh=$(printf '%s' "$artefacts" | grep '"package_id":"path+file:' | grep -c '"fresh":true')
  echo "built $((own - own_fresh)) of $own own units," \
    "$((total - own - fresh + own_fresh)) of $((total - own)) dependencies"
}

# scope_memory_now_us: the time in microseconds (whole seconds where the
# shell has no EPOCHREALTIME: macOS's bash 3.2, which runs the self-test).
scope_memory_now_us() {
  if [ -n "${EPOCHREALTIME:-}" ]; then
    echo "${EPOCHREALTIME/[.,]/}"
  else
    echo "$(($(date +%s) * 1000000))"
  fi
}

# scope_memory_run out command...: runs the command, writes OUT.
scope_memory_run() {
  local out=$1 dir start status tenths now peak="" working="" limit="" sampler=""
  shift
  dir=$(scope_memory_cgroup)
  start=$(scope_memory_now_us)
  if [ -n "$dir" ]; then
    # The sampler keeps its largest working set in OUT.working_set (each
    # change overwrites it; emptied first, so that no earlier run's
    # counts), read once the command has ended.
    : > "$out.working_set"
    (
      max=0
      while :; do
        now=$(scope_memory_working_set "$dir")
        if [ "$now" -gt "$max" ]; then
          max=$now
          echo "$max" > "$out.working_set"
        fi
        sleep 1
      done
    ) &
    sampler=$!
  fi
  "$@"
  status=$?
  tenths=$((($(scope_memory_now_us) - start) / 100000))
  [ "$tenths" -ge 0 ] || tenths=0
  if [ -n "$sampler" ]; then
    kill "$sampler" 2> /dev/null
    wait "$sampler" 2> /dev/null
    read -r working 2> /dev/null < "$out.working_set" || working=""
    now=$(scope_memory_working_set "$dir")
    [ -n "$working" ] && [ "$working" -ge "$now" ] || working=$now
    read -r peak 2> /dev/null < "$dir/memory.peak" || peak=""
    [[ $peak =~ ^[0-9]+$ ]] || peak=""
    # "max" (no limit) is no number and is left out.
    read -r limit 2> /dev/null < "$dir/memory.max" || limit=""
    [[ $limit =~ ^[0-9]+$ ]] || limit=""
  fi
  {
    echo "status=$status"
    echo "seconds=$((tenths / 10)).$((tenths % 10))"
    [ -z "$peak" ] || echo "peak=$peak"
    [ -z "$working" ] || echo "working_set=$working"
    [ -z "$limit" ] || echo "limit=$limit"
  } > "$out"
  return "$status"
}

scope_memory_self_test() {
  local failed=0 dir cg out got
  fail() {
    echo "FAIL: $*" >&2
    failed=1
  }
  dir=${1:-$(dirname "${BASH_SOURCE[0]}")/../build/scope-memory-self-test}
  cg=$dir/cgroup
  mkdir -p "$cg" || return 1
  out=$dir/out.txt

  # Sizes as the check prints them.
  [ "$(scope_memory_size 15246995456)" = 14.2G ] || fail "size of 14.2 GiB: $(scope_memory_size 15246995456)"
  [ "$(scope_memory_size 1073741824)" = 1.0G ] || fail "size of 1 GiB: $(scope_memory_size 1073741824)"
  [ "$(scope_memory_size 891289600)" = 850M ] || fail "size of 850 MiB: $(scope_memory_size 891289600)"
  [ -z "$(scope_memory_size "")" ] || fail "size of nothing is not empty"

  # The working set: memory.current less the page cache.
  echo 3221225472 > "$cg/memory.current"
  printf '%s\n' "anon 2000000000" "file 1073741824" "active_file 536870912" "inactive_file 536870912" \
    "shmem 0" > "$cg/memory.stat"
  echo 5368709120 > "$cg/memory.peak"
  # No limit, as an unlimited cgroup says it (an earlier run's limit is
  # overwritten here).
  echo max > "$cg/memory.max"
  got=$(scope_memory_working_set "$cg")
  [ "$got" = 2147483648 ] || fail "working set: $got, not 2147483648"
  echo 100 > "$cg/memory.current"
  got=$(scope_memory_working_set "$cg")
  [ "$got" = 0 ] || fail "working set below the cache: $got, not 0"
  echo 3221225472 > "$cg/memory.current"

  # A run in the (stand-in) scope: its status passed on, the peak and the
  # largest working set seen written with its time.
  SCOPE_MEMORY_CGROUP=$cg scope_memory_run "$out" true || fail "run of true failed"
  [ "$(scope_memory_value "$out" status)" = 0 ] || fail "status of true: $(scope_memory_value "$out" status)"
  [ "$(scope_memory_value "$out" peak)" = 5368709120 ] || fail "peak: $(scope_memory_value "$out" peak)"
  [ "$(scope_memory_value "$out" working_set)" = 2147483648 ] ||
    fail "working set of the run: $(scope_memory_value "$out" working_set)"
  [[ $(scope_memory_value "$out" seconds) =~ ^[0-9]+\.[0-9]$ ]] ||
    fail "seconds: $(scope_memory_value "$out" seconds)"
  got=$(scope_memory_summary "$out")
  [ "$got" = "peak 5.0G, working set 2.0G" ] || fail "summary: \"$got\""
  [ -z "$(scope_memory_value "$out" limit)" ] || fail "limit of an unlimited cgroup: $(scope_memory_value "$out" limit)"

  # A limit: written, and a peak at it (within 1 %) marked as the limit; one
  # well below it is not.
  echo 5368709120 > "$cg/memory.max"
  SCOPE_MEMORY_CGROUP=$cg scope_memory_run "$out" true
  [ "$(scope_memory_value "$out" limit)" = 5368709120 ] || fail "limit: $(scope_memory_value "$out" limit)"
  got=$(scope_memory_summary "$out")
  [ "$got" = "peak 5.0G (its limit), working set 2.0G" ] || fail "summary at the limit: \"$got\""
  echo 5400000000 > "$cg/memory.max"
  SCOPE_MEMORY_CGROUP=$cg scope_memory_run "$out" true
  got=$(scope_memory_summary "$out")
  [ "$got" = "peak 5.0G (its limit), working set 2.0G" ] || fail "summary within 1 % of the limit: \"$got\""
  echo 10737418240 > "$cg/memory.max"
  SCOPE_MEMORY_CGROUP=$cg scope_memory_run "$out" true
  got=$(scope_memory_summary "$out")
  [ "$got" = "peak 5.0G, working set 2.0G" ] || fail "summary below the limit: \"$got\""
  echo max > "$cg/memory.max"

  # What a cargo build compiled, from its JSON messages: own units (path
  # packages) and dependencies, built or fresh; other messages, empty and
  # missing files do not count.
  local own='"package_id":"path+file:///w/core/model#mitcad-model@0.48.0"'
  local dep='"package_id":"registry+https://github.com/rust-lang/crates.io-index#memchr@2.8.3"'
  printf '%s\n' \
    "{\"reason\":\"compiler-artifact\",$own,\"target\":{\"name\":\"mitcad_model\"},\"fresh\":false}" \
    "{\"reason\":\"compiler-artifact\",$own,\"target\":{\"name\":\"mitcad_model\"},\"fresh\":true}" \
    "{\"reason\":\"compiler-artifact\",$own,\"target\":{\"name\":\"api\"},\"fresh\":false}" \
    "{\"reason\":\"compiler-artifact\",$dep,\"target\":{\"name\":\"memchr\"},\"fresh\":true}" \
    "{\"reason\":\"build-script-executed\",$dep}" \
    "{\"reason\":\"build-finished\",\"success\":true}" > "$dir/debug.json"
  printf '%s\n' "{\"reason\":\"compiler-artifact\",$dep,\"target\":{\"name\":\"memchr\"},\"fresh\":false}" \
    > "$dir/release.json"
  : > "$dir/empty.json"
  got=$(scope_memory_cargo_units "$dir/debug.json" "$dir/release.json" "$dir/empty.json" "$dir/missing.json")
  [ "$got" = "built 2 of 3 own units, 1 of 2 dependencies" ] || fail "cargo units: \"$got\""
  got=$(scope_memory_cargo_units "$dir/empty.json" "$dir/missing.json")
  [ -z "$got" ] || fail "cargo units without messages: \"$got\""

  SCOPE_MEMORY_CGROUP=$cg scope_memory_run "$out" bash -c 'exit 3'
  got=$?
  [ "$got" = 3 ] || fail "the command's status not passed on: $got"
  [ "$(scope_memory_value "$out" status)" = 3 ] || fail "status written: $(scope_memory_value "$out" status)"

  # The working set grows while the command runs: the sampler sees it.
  echo 3221225472 > "$cg/memory.current"
  SCOPE_MEMORY_CGROUP=$cg scope_memory_run "$out" \
    bash -c 'sleep 1; echo 6442450944 > "$1/memory.current"; sleep 3; echo 1073741824 > "$1/memory.current"' _ "$cg"
  got=$(scope_memory_value "$out" working_set)
  [ "$got" = 5368709120 ] || fail "the largest working set while it ran: $got, not 5368709120"

  # Without memory.peak (an older kernel) only the working set; without a
  # cgroup folder neither, and the summary is empty. The missing file is
  # not an error: nothing on stderr (mitcad#3062).
  echo 3221225472 > "$cg/memory.current"
  mv "$cg/memory.peak" "$dir/memory.peak.kept"
  got=$(SCOPE_MEMORY_CGROUP=$cg scope_memory_run "$out" true 2>&1 > /dev/null)
  [ -z "$got" ] || fail "run without memory.peak wrote to stderr: $got"
  [ "$(scope_memory_summary "$out")" = "working set 2.0G" ] || fail "summary without memory.peak: $(scope_memory_summary "$out")"
  mv "$dir/memory.peak.kept" "$cg/memory.peak"
  SCOPE_MEMORY_CGROUP=$dir/none scope_memory_run "$out" true
  [ -z "$(scope_memory_summary "$out")" ] || fail "summary without a cgroup: $(scope_memory_summary "$out")"
  [ "$(scope_memory_value "$out" status)" = 0 ] || fail "status without a cgroup"

  # The check script runs the crates' test build beside the build step
  # through it, in that build's scope, and records what it wrote. It takes
  # this script from the pipeline's checkout ($PIPE, the checked tree's
  # $ROOT before the pinned pipeline; mitcad#3062), so the patterns
  # (extended regular expressions) accept either.
  local check want
  check="$(dirname "${BASH_SOURCE[0]}")/check-all.sh"
  for want in 'source "\$(PIPE|ROOT)/tools/scope-memory\.sh"' \
    'bash "\$(PIPE|ROOT)/tools/scope-memory\.sh" "\$memory"' \
    'scope_memory_summary "\$memory"' 'scope_memory_cargo_units "\$CARGO_MESSAGES/debug\.json"' \
    'record "  cargo-tests build: '; do
    grep -qE -e "$want" "$check" || fail "check-all.sh does not use $want"
  done

  [ "$failed" = 0 ] && echo "scope-memory: self-test passed"
  return "$failed"
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  case ${1:-} in
    --self-test) scope_memory_self_test "${2:-}"; exit ;;
    "" | -*) sed -n '3,/^$/{s/^# \{0,1\}//;p}' "$0"; exit 2 ;;
    *) scope_memory_run "$@"; exit ;;
  esac
fi
