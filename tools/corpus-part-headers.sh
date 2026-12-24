#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The f3d designs parts' header lines in the check log: for every part of
# f3d.corpus_designs (f3d.corpus_designs.1 to .16, tools/cli/f3d-designs.cmake)
# that the corpus step's test runner ran, passed or not, the header line the
# part printed first ("f3d designs: part N of M: …", its designs and its
# limit), so that the check log names each part's designs without opening
# the part's own log.
#
# Usage:
#   tools/corpus-part-headers.sh --self-test [DIR]
#       the self-test (the ctest repo.corpus-part-headers); its scratch files
#       in DIR, overwritten by each run (default
#       build/corpus-part-headers-self-test). Its results file and part logs
#       are written at run time from tools/corpus-part-headers-fixtures.txt
#       (the repository ignores *.log files).
#
# Sourced by tools/check-all.sh (test_step, the corpus step only, right after
# testrun_lines):
#   corpus_part_headers RESULTS LOGS STARTED
#       one line a part, in part-number order, to standard output only (never
#       to the step's own log, which ctest_rows reads):
#         "   f3d designs part N (<result>): f3d designs: part N of M: …"
#       RESULTS is the runner's results.tsv: its rows named
#       f3d.corpus_designs.<number> are the parts (not the logs folder, which
#       can hold a stale undivided f3d.corpus_designs.log). A part's log is in
#       LOGS as testrun_lines names it, its rerun's log (.rerun.log) preferred.
#       A log is read only when it is newer than STARTED (the step's
#       changed.txt, written before the runner starts: the runner never
#       clears its logs folder); a part that did not run ("not run") is never
#       read. The header is the first line holding "f3d designs: part N of
#       M:", from there on (the ctest prefix such as "1244: " cut), and N is
#       the part's own number; without one (no fresh log, or the part was
#       killed or not run before it printed one) the line says
#         "   f3d designs part N (<result>): no header line (<log path>)"
#       and a skipped part's says only "   f3d designs part N (skipped)".
#       No line contains " - " or the word FAILED in upper case (the check
#       log's readers of failed tests would take it for one); a header that
#       did has them replaced. Works under `set -u` and keeps every variable
#       local (sourced: a bare assignment would change test_step's own).
#       Not covered: when the runner does not finish and the step falls back
#       to `ctest -j`, nothing is printed.

# corpus_part_headers_clean TEXT: TEXT without " - " (each becomes " -- ")
# and with FAILED in lower case.
corpus_part_headers_clean() {
  local text=$1
  text=${text//FAILED/failed}
  while [[ $text == *" - "* ]]; do text=${text// - / -- }; done
  printf '%s\n' "$text"
}

corpus_part_headers() {
  local results=${1:-} logs=${2:-} started=${3:-} part kind base log header number
  [ -f "$results" ] || return 0
  while IFS=$'\t' read -r part kind; do
    if [ "$kind" = skipped ]; then
      echo "   f3d designs part $part (skipped)"
      continue
    fi
    # As testrun_lines names it (the part's name has no character it
    # replaces).
    base=$logs/f3d.corpus_designs.$part
    if [ "$base.rerun.log" -nt "$started" ]; then log=$base.rerun.log; else log=$base.log; fi
    header=""
    if [ "$kind" != "not run" ] && [ -f "$log" ] && [ "$log" -nt "$started" ]; then
      header=$(awk 'match($0, /f3d designs: part [0-9]+ of [0-9]+:/) { print substr($0, RSTART); exit }' "$log" 2> /dev/null)
      number=${header#f3d designs: part }
      number=${number%% *}
      [ "$number" = "$part" ] || header=""
    fi
    if [ -n "$header" ]; then
      corpus_part_headers_clean "   f3d designs part $part ($kind): $header"
    else
      corpus_part_headers_clean "   f3d designs part $part ($kind): no header line ($log)"
    fi
  done < <(awk -F'\t' 'NR > 1 && $1 ~ /^f3d\.corpus_designs\.[0-9]+$/ {
      part = $1; sub(/^f3d\.corpus_designs\./, "", part); print part "\t" tolower($2)
    }' "$results" | sort -t "$(printf '\t')" -n -k1,1)
  return 0
}

corpus_part_headers_self_test() {
  local here self fixtures dir failed=0 line mode=none current="" path when results logs i got want pattern
  local files=() times=() runs=()
  here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
  self=$here/corpus-part-headers.sh
  fixtures=$here/corpus-part-headers-fixtures.txt
  dir=${1:-$here/../build/corpus-part-headers-self-test}
  mkdir -p "$dir" || return 1
  corpus_part_headers_fail() { echo "corpus-part-headers: FAIL: $*"; failed=1; }

  # The fixtures: "@@ file PATH TIME" starts a file (TIME: start, fresh or
  # old; "|" in a .tsv file is a tab), "@@ expect RESULTS LOGS" the output
  # expected of RESULTS and the logs folder LOGS (@LOGS@ in it is that
  # folder's path); lines starting with "#" and empty lines are comments.
  while IFS= read -r line || [ -n "$line" ]; do
    case $line in
      '#'* | '') ;;
      '@@ file '*)
        read -r path when <<< "${line#@@ file }"
        mkdir -p "$(dirname "$dir/$path")"
        current=$dir/$path
        : > "$current"
        files+=("$current")
        times+=("$when")
        mode=file
        ;;
      '@@ expect '*)
        runs+=("${line#@@ expect }")
        current=$dir/expect-${#runs[@]}.txt
        : > "$current"
        mode=expect
        ;;
      *)
        [ "$mode" != none ] || continue
        if [ "$mode" = file ] && [ "${current##*.}" = tsv ]; then line=${line//|/$'\t'}; fi
        printf '%s\n' "$line" >> "$current"
        ;;
    esac
  done < "$fixtures"
  [ ${#runs[@]} -gt 0 ] || corpus_part_headers_fail "no expected output in $fixtures"

  # Fixed times, not the order of writing within a second: the step started
  # at noon, the fresh logs half an hour later, the old ones a day before.
  for i in "${!files[@]}"; do
    case ${times[$i]} in
      start) touch -d 2026-01-01T12:00:00 "${files[$i]}" ;;
      fresh) touch -d 2026-01-01T12:30:00 "${files[$i]}" ;;
      old) touch -d 2025-12-31T12:00:00 "${files[$i]}" ;;
      *) corpus_part_headers_fail "fixture ${files[$i]}: unknown time ${times[$i]}" ;;
    esac
  done

  # The readers of the check log that must not take a header line for a
  # failed test, their patterns copied here (the Python ones in POSIX
  # classes, \b as a non-word character or the line's end): the check
  # history's ctest and UI failure lines and a test's output block, the
  # send-back's failing line, the recheck's list of failed tests, the
  # summary's two reads of the lines after ctest's list of failed tests, a
  # quiet runner's list of failure lines, and the starts and words the
  # change rules out.
  local patterns=(
    '^[[:space:]]+ctest [^[:space:]]+ \([^)]*\): '
    '^[[:space:]]+(FAIL|TIMEOUT) ui-[A-Za-z0-9_-]+ \('
    '^(FAIL|TestDriver: FAIL)'
    '^---- [^[:space:]]+: output \([^[:space:]]+\)'
    '^ +ctest [^ ]+ \([^)]*\): '
    '^ +FAIL [^ ]+([^[:alnum:]_]|$)'
    '^[[:space:]]*[0-9]+ - [^[:space:]]+ \([^)]+\)[[:space:]]*$'
    '[0-9]+ - [^ ]+ \((Failed|Not Run|Timeout|SEGFAULT)\)'
    ' - [^ ]+ '
    '^FAIL|TestDriver: FAIL|(^|[^[:alnum:]_])FAILED([^[:alnum:]_]|$)|\*\*\*Failed|error(\[E[0-9]+\])?:|panicked at|^thread .* panicked|Assertion|assertion|Segmentation|Killed|out of memory|Timeout|not in the log'
    '^[[:space:]]*(ctest |---- |\| |== |[0-9]+ - )'
    'FAILED'
    ' - '
  )

  for i in "${!runs[@]}"; do
    read -r results logs <<< "${runs[$i]}"
    want=$(sed "s|@LOGS@|$dir/$logs|g" "$dir/expect-$((i + 1)).txt")
    # Sourced as the check script sources it: under set -u, beside the
    # variables of the caller (test_step's locals and the helper's own
    # names), which it must neither change nor end.
    got=$(bash -c 'set -uo pipefail
      name=keep jobs=keep out=keep start=keep status=keep result=keep changed=keep release=keep
      names=keep fallback=keep rows=keep beside=keep built=keep runner=keep least=keep also=keep here=keep
      results=keep logs=keep started=keep part=keep kind=keep base=keep log=keep header=keep number=keep text=keep
      source "$1"
      corpus_part_headers "$2" "$3" "$4"
      returned=$?
      kept=kept
      for v in name jobs out start status result changed release names fallback rows beside built runner least \
        also here results logs started part kind base log header number text; do
        [ "${!v}" = keep ] || kept="changed ($v)"
      done
      echo "returned $returned, the caller'\''s variables $kept"' corpus-part-headers \
      "$self" "$dir/$results" "$dir/$logs" "$dir/changed.txt" 2>&1)
    want+=$'\n'"returned 0, the caller's variables kept"
    if [ "$got" != "$want" ]; then
      corpus_part_headers_fail "$results: output differs (expected, then got):"
      printf '%s\n' "$want" "----" "$got"
    fi
    for pattern in "${patterns[@]}"; do
      line=$(printf '%s\n' "$got" | sed '$d' | grep -E -e "$pattern" | head -n 1)
      [ -z "$line" ] || corpus_part_headers_fail "$results: a line a reader takes ($pattern): $line"
    done
  done

  # A header holding what the readers take is changed so that they do not.
  got=$(corpus_part_headers_clean "a - b - - c FAILED")
  [ "$got" = "a -- b -- -- c failed" ] || corpus_part_headers_fail "clean: $got"

  # No results file: nothing, and no failure.
  got=$(corpus_part_headers "$dir/none.tsv" "$dir/logs" "$dir/changed.txt"; echo "returned $?")
  [ "$got" = "returned 0" ] || corpus_part_headers_fail "without a results file: $got"

  unset -f corpus_part_headers_fail
  [ "$failed" = 0 ] && echo "corpus-part-headers: self-test passed"
  return "$failed"
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  case ${1:-} in
    --self-test) corpus_part_headers_self_test "${2:-}"; exit ;;
    *) sed -n '3,/^$/{s/^# \{0,1\}//;p}' "$0"; exit 2 ;;
  esac
fi
