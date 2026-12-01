#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The time scale of a slower machine in tools/check-all.sh (mitcad#2683).
#
# MITCAD_TEST_TIME_SCALE, a whole number from 1 to 100 (1 when unset or
# empty), says how many times longer than on the usual machines the tests
# may take on this one (e.g. 3 on a laptop processor beside a workstation's
# 32 threads). The check script reads it here and runs its UI tests and its
# layout probe that many times as long; the ctests' timeouts take it when
# the build is configured (cmake/TestTimeScale.cmake), the corpus children
# and the tests that check their own speed when they run
# (core/tests/parallel_runs.cpp, tools/test-bundle/test_time_scale.hpp,
# core/test-time). docs/development.md, "A slower machine".
#
# Sourced by tools/check-all.sh:
#   test_time_scale_read
#       sets TIME_SCALE from MITCAD_TEST_TIME_SCALE; for a value that is
#       not a whole number from 1 to 100 prints the reason and returns 2
#   test_time_scale_head UI_SECONDS CORPUS_SECONDS
#       the check's log head line on the factor, with the UI tests' and
#       the corpus children's limits as written (seconds) times it;
#       nothing with the factor 1
# Run:
#   tools/test-time-scale.sh --self-test
#       checks both with the variable unset, set and malformed (the ctest
#       repo.test-time-scale)

test_time_scale_read() {
  local value=${MITCAD_TEST_TIME_SCALE:-}
  if [ -z "$value" ]; then
    TIME_SCALE=1
    return 0
  fi
  if ! [[ $value =~ ^([1-9][0-9]?|100)$ ]]; then
    echo "MITCAD_TEST_TIME_SCALE must be a whole number from 1 to 100, not \"$value\"" >&2
    return 2
  fi
  TIME_SCALE=$value
}

test_time_scale_head() {
  [ "${TIME_SCALE:-1}" != 1 ] || return 0
  echo "== time scale $TIME_SCALE (MITCAD_TEST_TIME_SCALE): the ctests' timeouts (set when the build is configured)," \
    "the tests' own speed checks, the corpus children's limit ($(($2 * TIME_SCALE)) s) and the UI tests'" \
    "($(($1 * TIME_SCALE)) s) $TIME_SCALE times as long"
}

# The self-test: each case in a subshell of its own.
test_time_scale_self_test() {
  local failed=0 out bad
  fail() {
    echo "FAIL: $*" >&2
    failed=1
  }
  # Unset and empty: 1, and no line in the log head.
  out=$(unset MITCAD_TEST_TIME_SCALE; test_time_scale_read && echo "$TIME_SCALE" && test_time_scale_head 1800 300)
  [ "$out" = 1 ] || fail "unset: \"$out\", not 1 and no head line"
  out=$(MITCAD_TEST_TIME_SCALE='' && test_time_scale_read && echo "$TIME_SCALE" && test_time_scale_head 1800 300)
  [ "$out" = 1 ] || fail "empty: \"$out\", not 1 and no head line"
  out=$(MITCAD_TEST_TIME_SCALE=1 && test_time_scale_read && echo "$TIME_SCALE" && test_time_scale_head 1800 300)
  [ "$out" = 1 ] || fail "1: \"$out\", not 1 and no head line"
  # Set: the factor, and the head line naming it and the limits it gives.
  out=$(MITCAD_TEST_TIME_SCALE=3 && test_time_scale_read && echo "$TIME_SCALE" && test_time_scale_head 1800 300)
  local want="3
== time scale 3 (MITCAD_TEST_TIME_SCALE): the ctests' timeouts (set when the build is configured), the tests' own\
 speed checks, the corpus children's limit (900 s) and the UI tests' (5400 s) 3 times as long"
  [ "$out" = "$want" ] || fail "3: \"$out\""
  out=$(MITCAD_TEST_TIME_SCALE=100 && test_time_scale_read && echo "$TIME_SCALE")
  [ "$out" = 100 ] || fail "100: \"$out\""
  # Malformed: refused with the reason, status 2.
  for bad in 0 101 03 1.5 -2 ' 3' three; do
    out=$(MITCAD_TEST_TIME_SCALE=$bad && test_time_scale_read 2>&1)
    local status=$?
    [ "$status" = 2 ] || fail "\"$bad\": status $status, not 2"
    [ "$out" = "MITCAD_TEST_TIME_SCALE must be a whole number from 1 to 100, not \"$bad\"" ] ||
      fail "\"$bad\": \"$out\""
  done
  # The check script reads the factor here and prints the head line.
  local check
  check="$(dirname "${BASH_SOURCE[0]}")/check-all.sh"
  grep -q '^test_time_scale_read ||' "$check" || fail "check-all.sh does not read the time scale"
  grep -q '^test_time_scale_head ' "$check" || fail "check-all.sh prints no time scale line in its log head"
  [ "$failed" = 0 ] && echo "test-time-scale: self-test passed"
  return "$failed"
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  case ${1:-} in
    --self-test) test_time_scale_self_test; exit ;;
    *) sed -n '3,/^$/{s/^# \{0,1\}//;p}' "$0"; exit 2 ;;
  esac
fi
