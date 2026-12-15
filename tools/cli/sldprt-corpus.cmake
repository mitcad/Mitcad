# SPDX-License-Identifier: MIT
# The .sldprt import on the corpus MITCAD_SLDPRT_CORPUS names (folders,
# with their subfolders; mitcad#2929): every part is imported with
# mitcad-cli import-sldprt --check. A part passes when its bodies are
# stored, every one built, every solid valid, and each body's box holds its
# own geometry; the others are counted by their first failing check (no
# file names: the corpus is private). Each part has a time limit
# (MITCAD_SLDPRT_FILE_TIMEOUT seconds, 360 when unset, times
# MITCAD_TEST_TIME_SCALE); a part over it is counted as "over its time
# limit", a reason like the others. The parts replayed with their feature
# history are counted too: only full replays (the report's replay kept, its
# `replay_result` matching), the replays the stored bodies replace apart
# (mitcad#3429). The test fails when an import ends
# without a report otherwise (a crash), or when fewer parts pass than the
# share MITCAD_SLDPRT_MIN_PASS (0 to 1; 0 when unset). Skipped without the
# corpus. A part whose file holds the same bytes as another's is imported
# once and counted with that one's outcome (mitcad#4853).
#
#   cmake -DCLI=<mitcad-cli> -DWORK=<dir> [-DRUNNER=<mitcad_run_parallel>]
#         [-DSHARD=<k> -DSHARDS=<n>] [-DSIZE=small|large -DLARGE=<bytes>]
#         -P sldprt-corpus.cmake
#
# With SHARD and SHARDS, only the k-th of every n parts (in the sorted
# list; k from 1): the corpus is n ctests that run beside each other
# (sldprt.corpus.1 ... sldprt.corpus.n), each within the ctest's time.
# With SIZE and LARGE, only the parts of at most LARGE bytes (small) or
# of more (large) are dealt so: the large files are the slow ones (a
# replayed history of many features, minutes each under a check's load),
# and get more ctests of fewer parts each.
# With RUNNER, each part is imported in a child process of its own (this
# script with -DPART=<file>), several at once, as the other corpus tests
# do (MITCAD_CORPUS_JOBS, MITCAD_CORPUS_MEMORY; the child's limit a minute
# over the part's, which the child keeps itself; MITCAD_CORPUS_JOBS=1
# imports them one after another in this process).

cmake_minimum_required(VERSION 3.24)

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "sldprt-corpus.cmake needs -D${var}=...")
  endif()
endforeach()

# The time limit of one part (seconds).
if(NOT DEFINED LIMIT)
  set(LIMIT "$ENV{MITCAD_SLDPRT_FILE_TIMEOUT}")
  if(NOT LIMIT MATCHES "^[0-9]+$" OR LIMIT EQUAL 0)
    set(LIMIT 360)
  endif()
  set(scale "$ENV{MITCAD_TEST_TIME_SCALE}")
  if(scale MATCHES "^[1-9][0-9]*$")
    math(EXPR LIMIT "${LIMIT} * ${scale}")
  endif()
endif()
set(over_limit "over its time limit")

# Imports one part; writes its outcome (`pass`, the first failing check,
# `over its time limit` or `no report`) to <WORK>/<id>.outcome.
function(check_part part id)
  set(report "${WORK}/${id}.json")
  string(TIMESTAMP started "%s")
  execute_process(
    COMMAND "${CLI}" import-sldprt "${part}" --check --report "${report}"
    TIMEOUT ${LIMIT}
    OUTPUT_VARIABLE out ERROR_VARIABLE err RESULT_VARIABLE status)
  if(status MATCHES "timeout")
    file(WRITE "${WORK}/${id}.outcome" "${over_limit}")
    message("== ${id}: ${over_limit}")
    return()
  endif()
  set(outcome "no report")
  # A report of this run (one of an earlier run is older).
  set(written 0)
  if(EXISTS "${report}")
    file(TIMESTAMP "${report}" written "%s")
  endif()
  if(written GREATER_EQUAL started)
    file(READ "${report}" json)
    # Its feature history: replayed only when the replay was kept, a full
    # one (`replay_result` matching); a replay the stored bodies replace
    # is counted apart, never as replayed (mitcad#3429).
    string(JSON kept ERROR_VARIABLE json_error GET "${json}" history replayed)
    string(JSON result ERROR_VARIABLE json_error GET "${json}" history replay replay_result)
    if((kept STREQUAL "ON" OR kept STREQUAL "true") AND result STREQUAL "matching")
      file(WRITE "${WORK}/${id}.replay" "replayed")
    elseif(result STREQUAL "replaced")
      file(WRITE "${WORK}/${id}.replay" "replaced")
    else()
      file(WRITE "${WORK}/${id}.replay" "not replayed")
    endif()
    string(JSON pass ERROR_VARIABLE json_error GET "${json}" pass)
    if(pass STREQUAL "ON" OR pass STREQUAL "true")
      set(outcome "pass")
    else()
      string(JSON n ERROR_VARIABLE json_error LENGTH "${json}" checks)
      set(outcome "failed")
      if(n GREATER 0)
        math(EXPR last "${n} - 1")
        foreach(i RANGE ${last})
          string(JSON ok GET "${json}" checks ${i} pass)
          if(NOT ok)
            string(JSON name GET "${json}" checks ${i} name)
            set(outcome "${name}")
            break()
          endif()
        endforeach()
      endif()
    endif()
  endif()
  file(WRITE "${WORK}/${id}.outcome" "${outcome}")
  message("== ${id}: ${outcome}")
endfunction()

# A child of the parallel run: one part.
if(DEFINED PART)
  check_part("${PART}" "${ID}")
  return()
endif()

set(roots "$ENV{MITCAD_SLDPRT_CORPUS}")
if(roots STREQUAL "")
  message("sldprt corpus: skipped (MITCAD_SLDPRT_CORPUS not set)")
  return()
endif()
if(NOT WIN32)
  string(REPLACE ":" ";" roots "${roots}")
endif()
set(parts "")
foreach(root IN LISTS roots)
  if(IS_DIRECTORY "${root}")
    file(GLOB_RECURSE found LIST_DIRECTORIES false "${root}/*.sldprt" "${root}/*.SLDPRT" "${root}/*.Sldprt")
    list(APPEND parts ${found})
  endif()
endforeach()
list(REMOVE_DUPLICATES parts)
list(SORT parts)
list(LENGTH parts count)
if(count EQUAL 0)
  message("sldprt corpus: skipped (no parts under MITCAD_SLDPRT_CORPUS)")
  return()
endif()
file(MAKE_DIRECTORY "${WORK}")
# Each content once (mitcad#4853): a part whose file holds the same bytes as
# an earlier one (a copy in another folder; about one part in six, 13 % of
# the corpus's time) is not imported again but counted with that one's
# outcome (`copies_<id>`). Two contents whose ids (the first 8 hex digits)
# meet keep ids of their own.
set(ids "")
set(distinct "")
foreach(part IN LISTS parts)
  file(SHA256 "${part}" hash)
  if(DEFINED content_${hash})
    set(id "${content_${hash}}")
    math(EXPR copies_${id} "${copies_${id}} + 1")
    continue()
  endif()
  string(SUBSTRING "${hash}" 0 8 id)
  if(id IN_LIST ids)
    list(LENGTH ids n)
    set(id "${id}-${n}")
  endif()
  set(content_${hash} "${id}")
  set(copies_${id} 1)
  list(APPEND ids "${id}")
  list(APPEND distinct "${part}")
endforeach()
set(parts "${distinct}")
list(LENGTH parts count)
# Only the small or the large parts (by their file's size).
set(size_label "")
if(DEFINED SIZE AND DEFINED LARGE)
  set(sized_parts "")
  set(sized_ids "")
  math(EXPR last "${count} - 1")
  foreach(i RANGE ${last})
    list(GET parts ${i} part)
    file(SIZE "${part}" bytes)
    if((SIZE STREQUAL "large" AND bytes GREATER LARGE)
       OR (SIZE STREQUAL "small" AND NOT bytes GREATER LARGE))
      list(GET ids ${i} id)
      list(APPEND sized_parts "${part}")
      list(APPEND sized_ids "${id}")
    endif()
  endforeach()
  set(parts "${sized_parts}")
  set(ids "${sized_ids}")
  list(LENGTH parts count)
  set(size_label " (${SIZE} parts)")
  if(count EQUAL 0)
    message("sldprt corpus: skipped (no ${SIZE} parts)")
    return()
  endif()
endif()
# This shard's parts: the k-th of every n.
if(DEFINED SHARD AND DEFINED SHARDS AND SHARDS GREATER 1)
  set(shard_parts "")
  set(shard_ids "")
  math(EXPR last "${count} - 1")
  foreach(i RANGE ${last})
    math(EXPR k "${i} % ${SHARDS} + 1")
    if(k EQUAL SHARD)
      list(GET parts ${i} part)
      list(GET ids ${i} id)
      list(APPEND shard_parts "${part}")
      list(APPEND shard_ids "${id}")
    endif()
  endforeach()
  set(parts "${shard_parts}")
  set(ids "${shard_ids}")
  list(LENGTH parts count)
  if(count EQUAL 0)
    message("sldprt corpus: skipped (no parts in this part of the corpus)")
    return()
  endif()
endif()
# The parts counted: the contents imported and their copies.
set(files 0)
foreach(id IN LISTS ids)
  math(EXPR files "${files} + ${copies_${id}}")
endforeach()
math(EXPR copied "${files} - ${count}")
if(DEFINED SHARD AND DEFINED SHARDS AND SHARDS GREATER 1)
  message("sldprt corpus: part ${SHARD} of ${SHARDS}${size_label}: ${files} parts (${count} imported, ${copied} copies of their files counted with them), ${LIMIT} s each at most")
else()
  message("sldprt corpus: ${files} parts (${count} imported, ${copied} copies of their files counted with them), ${LIMIT} s each at most")
endif()
math(EXPR last "${count} - 1")
# Each part's outcome of this run (a part whose child ends without one
# stays without a report).
foreach(id IN LISTS ids)
  file(WRITE "${WORK}/${id}.outcome" "no report")
  file(WRITE "${WORK}/${id}.replay" "not replayed")
endforeach()
set(jobs "$ENV{MITCAD_CORPUS_JOBS}")
if(DEFINED RUNNER AND NOT jobs STREQUAL "1")
  # (One list per part of the corpus: they run beside each other.)
  set(list "${WORK}/parts${SIZE}${SHARD}.txt")
  file(WRITE "${list}" "")
  foreach(i RANGE ${last})
    list(GET ids ${i} id)
    list(GET parts ${i} part)
    file(APPEND "${list}" "${id}\t${CMAKE_COMMAND}\t-DCLI=${CLI}\t-DWORK=${WORK}\t-DLIMIT=${LIMIT}\t-DPART=${part}\t-DID=${id}\t-P\t${CMAKE_CURRENT_LIST_FILE}\n")
  endforeach()
  # The child keeps the part's limit; the runner ends one that does not, a
  # minute later.
  math(EXPR child_limit "${LIMIT} + 60")
  execute_process(COMMAND "${RUNNER}" --file-timeout ${child_limit} "${list}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(NOT status MATCHES "^[01]$")
    message(FATAL_ERROR "${RUNNER}: ${out}")
  endif()
  # A child the runner ended: its part over its time limit.
  foreach(id IN LISTS ids)
    file(READ "${WORK}/${id}.outcome" outcome)
    if(outcome STREQUAL "no report" AND out MATCHES "FAILED ${id}: the child process was ended after")
      file(WRITE "${WORK}/${id}.outcome" "${over_limit}")
    endif()
  endforeach()
else()
  foreach(i RANGE ${last})
    list(GET ids ${i} id)
    list(GET parts ${i} part)
    check_part("${part}" "${id}")
  endforeach()
endif()
# The outcomes by kind, each content counted as many times as there are
# parts of it (its copies).
set(kinds "")
set(passed 0)
set(no_report 0)
set(no_report_imports 0)
set(replayed 0)
set(replaced 0)
foreach(id IN LISTS ids)
  set(n ${copies_${id}})
  set(outcome "no report")
  if(EXISTS "${WORK}/${id}.outcome")
    file(READ "${WORK}/${id}.outcome" outcome)
  endif()
  set(replay "not replayed")
  if(EXISTS "${WORK}/${id}.replay")
    file(READ "${WORK}/${id}.replay" replay)
  endif()
  if(replay STREQUAL "replayed")
    math(EXPR replayed "${replayed} + ${n}")
  elseif(replay STREQUAL "replaced")
    math(EXPR replaced "${replaced} + ${n}")
  endif()
  if(outcome STREQUAL "pass")
    math(EXPR passed "${passed} + ${n}")
  elseif(outcome STREQUAL "no report")
    math(EXPR no_report "${no_report} + ${n}")
    math(EXPR no_report_imports "${no_report_imports} + 1")
  endif()
  string(MAKE_C_IDENTIFIER "${outcome}" key)
  if(NOT DEFINED kind_${key})
    set(kind_${key} 0)
    list(APPEND kinds "${outcome}")
  endif()
  math(EXPR kind_${key} "${kind_${key}} + ${n}")
endforeach()
foreach(kind IN LISTS kinds)
  string(MAKE_C_IDENTIFIER "${kind}" key)
  message("sldprt corpus: ${kind_${key}} ${kind}")
endforeach()
message("sldprt corpus: ${passed} of ${files} parts pass their checks")
message("sldprt corpus: ${replayed} of ${files} parts replayed with their feature history; ${replaced} replays the stored bodies replace, not counted as replayed")
if(no_report GREATER 0)
  message(FATAL_ERROR "sldprt corpus: ${no_report_imports} of ${count} imports ended without a report (${no_report} of ${files} parts)")
endif()
set(count ${files})
set(min "$ENV{MITCAD_SLDPRT_MIN_PASS}")
if(min MATCHES "^0?\\.([0-9]+)$" OR min MATCHES "^(1|0)$")
  # The share in thousandths, compared as integers.
  if(min STREQUAL "1")
    set(thousandths 1000)
  elseif(min STREQUAL "0")
    set(thousandths 0)
  else()
    string(SUBSTRING "${CMAKE_MATCH_1}000" 0 3 thousandths)
  endif()
  math(EXPR needed "${count} * ${thousandths} / 1000")
  if(passed LESS needed)
    message(FATAL_ERROR "sldprt corpus: ${passed} of ${count} pass, fewer than ${min} of them")
  endif()
endif()
