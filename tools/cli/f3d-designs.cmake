# SPDX-License-Identifier: MIT
# Single .f3d designs checked item by item (mitcad#311): each found by its
# content id (the first 8 hex digits of its SHA-256) under the folders of
# MITCAD_F3D_CORPUS and MITCAD_F3D_BACKUP (each one folder or several
# separated by ':' or ';') and the folders beside them whose names end in
# `-reported` (files reported with import faults, kept apart; mitcad#1175),
# imported with mitcad-cli import-f3d with the import trace on. Each design
# has a row file of its own, f3d-designs/<id>.txt (mitcad#4252; the keys in
# f3d-design-rows.cmake). Per design:
#
# - the items named parametric come in parametric, and no item falls back
#   (comes in as the file's stored bodies; the file's own base features
#   aside, which are stored bodies in the file too): a design known to
#   fall back is listed by its id in the lab queue of the MITCAD_F3D_CORPUS
#   and MITCAD_F3D_BACKUP folders (or of a reported folder beside them)
#   and skipped (lab-queue.cmake, mitcad#2739); nor do the stored bodies
#   replace the replay's at its end (`replay_result` "replaced",
#   mitcad#3318);
# - no parametric item went through a retry on the file's exact state,
#   and every modelling input was read, none inferred from the history
#   (but those of the items its row names `inferred:`);
# - reading the file and applying its appearances take less time than
#   replaying its items (the appearances made a design of hundreds of face
#   appearances 16 times slower to open: 25 s reading them and 159 s
#   applying them against 8 s of replay);
# - where a row gives a `time limit:` (seconds in a release build, SLOWER
#   times that in a debug build), the import takes no longer
#   (mitcad#642): about ten times its usual time, so that only a large
#   regression fails, as the recompute speed tests do;
# - where a row gives a `volume tolerance:` (relative), every body stored in
#   the file has a body in the import whose volume is within it, and every
#   body the file hides is hidden (mitcad#1175);
# - where a row says `replay matches: yes`, the report's `replay_result` is
#   "matching": the replay's own final bodies are the stored ones, their
#   face counts included (mitcad#4313);
# - where a row gives a `surface deviation:` (mm), every body stored in the
#   file has a body in the import whose surface lies within it of the
#   stored one's (the body comparison's `max_deviation`; mitcad#4677);
#   without it, every distance the comparison measured is within the
#   import's geometric tolerance (the report's `geometric_tolerance`, 0.01
#   mm; mitcad#4794), so a new difference shows (bodies it did not measure,
#   of over 300 faces or past its time, are not checked so);
# - the final bodies' face counts differ from the stored bodies' by at
#   most the row's `face difference:` in all (the sum over the stored
#   bodies; 0 without it, mitcad#4794): a known difference, its cause and
#   ticket in the row's comments, and any new one fails; a difference
#   that became smaller is named on a line of its own, to lower the row;
# - where a row names items `retried:`, those items may be
#   parametric after a retry on the file's exact state (an item whose
#   replay deviates within the tolerance but whose operation builds only on
#   the file's state; mitcad#1336): they must come in parametric, as any
#   other item named parametric.
#
# With SLOWER the imports also try an item from its own start, the route
# tried first, SLOWER times as long (mitcad-cli import-f3d
# --own-start-time-scale, mitcad#847): an item that gives its state that
# way hangs on that time (30 s, half of the item's), and a debug build's
# path pattern that takes 18 s by itself ran past it when the designs
# started at once beside the rest of the corpus step on a busy machine.
# The item's other routes keep their times: an item that falls back spends
# each of them in full, and with all of them scaled a sweep that passes
# over itself took 362 s instead of 95 s.
#
# Skipped when MITCAD_F3D_CORPUS and MITCAD_F3D_BACKUP name no folder, or
# none of the designs is found and every row file reads. A row file that
# cannot be read fails the test with its file named; the other designs are
# still checked. A row `out of the test:` is not checked (one line names
# it).
#
# With RUNNER (mitcad_run_parallel) each design is checked in a child
# process of its own, several at once (MITCAD_CORPUS_JOBS, not 1; the
# longest first by the designs' own times when the test runner gives them,
# mitcad#832); each child is this script with DESIGN and DESIGN_FILE. The
# runner gets every design's expected time and peak (the test runner's
# table of their last runs, the rows' check time and check memory for the
# others; f3d_design_files_table, mitcad#4837), so that its memory gate
# does not expect each child at the limit per child, and its lines go
# straight into the test's output, each design's as it ends. A
# child may commit the largest of MITCAD_CORPUS_MEMORY, 4G (a design's
# import has taken over 2G) and twice the largest `check memory:` of the
# designs it checks (mitcad#4782) and has no time limit of its own (the designs'
# limits above and ctest's TIMEOUT hold); each child gets SLOWER, for
# its time limit and its own-start time. (With the designs at once, a
# thread's sizing offset ran past its 2 s of wall time beside the others
# and the thread took another route, on whose faces db73863f's Fillet4
# failed. Since mitcad#874 the import's time limits are on a clock that
# leaves the load out, the offset's 2 s SLOWER times as long, and a
# definition cut short at its share goes on on its worker.)
#
# On a slower machine SLOWER is MITCAD_TEST_TIME_SCALE times more
# (mitcad#2683): the designs' limits and their own-start time alike.
#
# With PART and PARTS (mitcad#4782) only the designs of part PART of PARTS
# are checked, the rows dealt by their `check time:` as
# f3d_design_parts (f3d-design-rows.cmake) deals them: the ctests
# f3d.corpus_designs.1 to .PARTS, which the test runner spreads over the
# nodes and slots like any other tests, each with a TIMEOUT from its own
# designs' known-good check times (one test of all the designs, 61 of them
# in 2206 s of children, hid a slowed design until it ran into its 1500 s
# timeout under a check's load). The test's first line names the part's
# designs and their limit, its lines and its failure name the part; a row file that
# cannot be read and the rows out of the test are reported by part 1 only
# (the row is in no part). A part ends itself a few seconds before its
# TIMEOUT (the runner's --deadline, mitcad#5073), and its failure names
# each design that failed (with its first problem), was still running
# (with its time so far and its check time) or had not started; a design
# that fails prints "f3d designs: FAILED <id>: <its first problem>" first,
# the line the check summaries show.
#
#   cmake -DCLI=<mitcad-cli> -DWORK=<dir> [-DSLOWER=<factor>] [-DRUNNER=<mitcad_run_parallel>]
#         [-DROWS=<folder of row files>] [-DPART=<k> -DPARTS=<n>] -P f3d-designs.cmake

cmake_minimum_required(VERSION 3.24)

# When this run started: a part's own deadline counts from it (mitcad#5073),
# F3D_DESIGN_PART_MARGIN seconds before its ctest TIMEOUT, time for the
# runner to end the designs still running (it looks every half second) and
# for the part to name them. Kept short: each second of it is a second less
# for the designs (the parts' deal replayed on the checks' measured times:
# all eight parts passed in 94 % of the checks with no margin, 88 % with
# 5 s of it, 62 % with 15 s).
string(TIMESTAMP script_start "%s")
set(F3D_DESIGN_PART_MARGIN 5)
# A design's child says where it is (mitcad#5073): `<WORK>/<id>.state` holds
# "started <epoch seconds>" while it runs and "ended" once it is through,
# `<WORK>/<id>.problems` its problems (empty when it has none), so that its
# part names every design that failed, ran out of the part's time or did
# not start.
if(DEFINED DESIGN AND DEFINED WORK)
  file(MAKE_DIRECTORY "${WORK}")
  file(WRITE "${WORK}/${DESIGN}.state" "started ${script_start}")
  file(WRITE "${WORK}/${DESIGN}.problems" "")
endif()

# The designs, one row file each in f3d-designs/ (mitcad#4252; ROWS names
# another folder, as the unit test f3d-design-rows-test.cmake does), read
# when the test runs: f3d-design-rows.cmake says what a row file holds. A
# row file that cannot be read fails the test with its file named, and the
# other designs are still checked.
if(NOT DEFINED ROWS)
  set(ROWS "${CMAKE_CURRENT_LIST_DIR}/f3d-designs")
endif()
include("${CMAKE_CURRENT_LIST_DIR}/f3d-design-rows.cmake")
if(DEFINED DESIGN)
  f3d_design_rows_read("${ROWS}" "${DESIGN}")
else()
  f3d_design_rows_read("${ROWS}")
endif()
set(designs "${f3d_designs}")
set(in_reference_folder "${f3d_in_reference_folder}")
set(problems "${f3d_row_problems}")
set(out_of_test "${f3d_out_of_test}")
set(check_memory "${f3d_check_memory}")

# One part of the designs (mitcad#4782): dealt by their check times, as the
# configure step dealt them for the parts' timeouts.
set(part_name "")
set(list_name "designs.txt")
if(DEFINED PART AND NOT DEFINED DESIGN)
  if(NOT PARTS MATCHES "^[1-9][0-9]*$" OR NOT PART MATCHES "^[1-9][0-9]*$" OR PART GREATER PARTS)
    message(FATAL_ERROR "f3d designs: PART and PARTS are whole numbers, 1 <= PART <= PARTS (not ${PART} of ${PARTS})")
  endif()
  # The lab-queued designs are in no part (f3d_design_deal).
  f3d_design_deal(${PARTS} ${designs})
  set(designs "${f3d_part_${PART}}")
  set(part_name " (part ${PART} of ${PARTS})")
  set(list_name "designs-${PART}.txt")
  set(part_ids "")
  foreach(design IN LISTS designs)
    string(REGEX REPLACE "\\|.*" "" id "${design}")
    list(APPEND part_ids "${id}")
  endforeach()
  list(LENGTH part_ids part_count)
  list(JOIN part_ids ", " part_shown)
  # Printed first, so that a part that runs into its TIMEOUT has named its
  # designs and the limit they make.
  message("f3d designs: part ${PART} of ${PARTS}: ${part_count} designs, ${f3d_part_${PART}_seconds} s of check time "
          "(limit ${f3d_part_${PART}_timeout} s): ${part_shown}")
  # The configure step dealt them with the environment it had: a different
  # deal now (a row file or the lab queue changed since) is named.
  if(DEFINED TIMEOUT AND NOT TIMEOUT STREQUAL "${f3d_part_${PART}_timeout}")
    message("f3d designs: part ${PART}'s TIMEOUT is ${TIMEOUT} s from the configure step, its designs now make "
            "${f3d_part_${PART}_timeout} s (the lab queue or the rows changed since; configure again)")
  endif()
  # A broken row file, the rows out of the test and the lab-queued designs
  # are in no part: part 1 names them (the lab queue's line below).
  if(PART GREATER 1)
    set(problems "")
    set(out_of_test "")
  else()
    list(APPEND designs ${f3d_queued_rows})
  endif()
endif()

# Fails the test with the problems found so far, if any. A design's child
# (DESIGN) first leaves its problems for its part and prints one line that
# names the design and its first problem (mitcad#5073): the first failing
# line of a part's log, which the check summaries show, then names the
# design and why, not a CMake error's place in this script.
function(fail_on_problems)
  if(DEFINED DESIGN AND DEFINED WORK)
    string(REPLACE ";" "\n" listed "${problems}")
    file(WRITE "${WORK}/${DESIGN}.problems" "${listed}")
    file(WRITE "${WORK}/${DESIGN}.state" "ended")
  endif()
  if(problems)
    if(DEFINED DESIGN)
      list(GET problems 0 first)
      if(NOT first MATCHES "^${DESIGN}")
        set(first "${DESIGN}: ${first}")
      endif()
      list(LENGTH problems count)
      set(more "")
      if(count GREATER 1)
        math(EXPR others "${count} - 1")
        set(more " (and ${others} more below)")
      endif()
      message("f3d designs: FAILED ${first}${more}")
    endif()
    string(REPLACE ";" "\n  " shown "${problems}")
    message(FATAL_ERROR "f3d designs${part_name}:\n  ${shown}")
  endif()
endfunction()

# Seconds as the trace gives them (two decimals) in hundredths.
function(hundredths seconds out)
  string(REPLACE "." "" digits "${seconds}")
  string(REGEX REPLACE "^0+([0-9])" "\\1" digits "${digits}")
  set(${out} "${digits}" PARENT_SCOPE)
endfunction()

# Seconds as the report gives them (a JSON number, any number of decimals)
# in hundredths; 0 for what is not one.
function(report_hundredths seconds out)
  set(cs 0)
  if(seconds MATCHES "^([0-9]+)(\\.([0-9]*))?$")
    set(whole "${CMAKE_MATCH_1}")
    set(fraction "${CMAKE_MATCH_3}00")
    string(SUBSTRING "${fraction}" 0 2 fraction)
    string(REGEX REPLACE "^0+([0-9])" "\\1" fraction "${fraction}")
    string(REGEX REPLACE "^0+([0-9])" "\\1" whole "${whole}")
    math(EXPR cs "${whole} * 100 + ${fraction}")
  endif()
  set(${out} "${cs}" PARENT_SCOPE)
endfunction()

# A size as MITCAD_CORPUS_MEMORY gives it (bytes, or with K, M or G) in
# MiB; 0 for none.
function(size_mib text out)
  string(TOUPPER "${text}" text)
  if(text MATCHES "^([0-9]+)([KMG]?)I?B?$")
    set(value "${CMAKE_MATCH_1}")
    if(CMAKE_MATCH_2 STREQUAL "G")
      math(EXPR value "${value} * 1024")
    elseif(CMAKE_MATCH_2 STREQUAL "K")
      math(EXPR value "${value} / 1024")
    elseif(CMAKE_MATCH_2 STREQUAL "")
      math(EXPR value "${value} / 1048576")
    endif()
    set(${out} "${value}" PARENT_SCOPE)
  else()
    set(${out} 0 PARENT_SCOPE)
  endif()
endfunction()

set(folders "")
if(DEFINED DESIGN)
  # A child of the parallel run: the one design, its file found already.
  set(found_ids "${DESIGN}")
  set(path_${DESIGN} "${DESIGN_FILE}")
endif()
# (f3d-design-rows.cmake: the corpus folders and the reported ones beside
# them, mitcad#1175.)
f3d_design_folders(folders)
if(NOT folders AND NOT DEFINED DESIGN)
  message("f3d designs: skipped (MITCAD_F3D_CORPUS and MITCAD_F3D_BACKUP name no folder)")
  return()
endif()

# The designs that fall back wait in the lab queue of the folders, not
# checked (mitcad#2739; a child of the parallel run gets a design that is
# not queued).
if(NOT DEFINED DESIGN)
  include("${CMAKE_CURRENT_LIST_DIR}/lab-queue.cmake")
  lab_queue_read(queued ${folders})
  set(checked "")
  set(left_out "")
  foreach(design IN LISTS designs)
    string(REPLACE "|" ";" fields "${design}")
    list(GET fields 0 id)
    # (An `-outside` entry is queued with its content id.)
    string(REGEX REPLACE "-outside$" "" content "${id}")
    list(FIND queued "${content}" at)
    if(at GREATER -1)
      list(APPEND left_out "${id}")
    else()
      list(APPEND checked "${design}")
    endif()
  endforeach()
  set(designs "${checked}")
  lab_queue_line("f3d designs${part_name}" ${left_out})
  # The rows out of the test (mitcad#4252: what the list kept as commented
  # out rows).
  if(out_of_test)
    list(JOIN out_of_test ", " names)
    message("f3d designs: out of the test by their row files, not checked: ${names}")
  endif()
  if(NOT designs)
    fail_on_problems()
    message("f3d designs: no design to check")
    return()
  endif()
endif()

# The designs' ids, then each file's id until all are found.
set(wanted "")
foreach(design IN LISTS designs)
  string(REPLACE "|" ";" fields "${design}")
  list(GET fields 0 id)
  list(APPEND wanted "${id}")
endforeach()
if(DEFINED DESIGN)
  set(folders "")
else()
  set(found_ids "")
endif()
foreach(folder IN LISTS folders)
  file(GLOB_RECURSE files "${folder}/*.f3d")
  list(SORT files)
  foreach(f IN LISTS files)
    # (A name with a semicolon falls apart in the list: not looked at.)
    if(NOT EXISTS "${f}" OR IS_DIRECTORY "${f}")
      continue()
    endif()
    file(SHA256 "${f}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    get_filename_component(dir "${f}" DIRECTORY)
    set(in_refs FALSE)
    if(dir MATCHES "\\.refs$")
      set(in_refs TRUE)
    endif()
    # The design's own entry and its `-outside` entry (mitcad#4243).
    foreach(entry "${id}" "${id}-outside")
      list(FIND wanted "${entry}" at)
      list(FIND found_ids "${entry}" seen)
      if(at EQUAL -1 OR seen GREATER -1)
        continue()
      endif()
      if(entry MATCHES "-outside$")
        # (Its copy outside a reference folder only.)
        if(in_refs)
          continue()
        endif()
      else()
        # (A design checked from its reference folder's copy: another copy
        # is not it.)
        list(FIND in_reference_folder "${id}" in_folder)
        if(in_folder GREATER -1 AND NOT in_refs)
          continue()
        endif()
      endif()
      list(APPEND found_ids "${entry}")
      set(path_${entry} "${f}")
    endforeach()
  endforeach()
endforeach()
if(NOT found_ids)
  # (A row file that cannot be read fails the test here too: skipped, it
  # would hide that.)
  fail_on_problems()
  message("f3d designs: skipped (none of ${wanted} under ${folders})")
  return()
endif()
# A slower machine (MITCAD_TEST_TIME_SCALE, mitcad#2683): SLOWER that many
# times more, for the designs' time limits and their own-start time alike.
# Once, here: a design's child gets the product as its SLOWER.
set(time_scale "$ENV{MITCAD_TEST_TIME_SCALE}")
if(NOT DEFINED DESIGN AND NOT time_scale STREQUAL "" AND NOT time_scale STREQUAL "1")
  if(NOT time_scale MATCHES "^([1-9][0-9]?|100)$")
    message(FATAL_ERROR "MITCAD_TEST_TIME_SCALE must be a whole number from 1 to 100, not \"${time_scale}\"")
  endif()
  if(NOT DEFINED SLOWER)
    set(SLOWER 1)
  endif()
  math(EXPR SLOWER "${SLOWER} * ${time_scale}")
  message("f3d designs: time scale ${time_scale} (MITCAD_TEST_TIME_SCALE): limits and own-start time ${SLOWER} times")
endif()

file(MAKE_DIRECTORY "${WORK}")
set(jobs "$ENV{MITCAD_CORPUS_JOBS}")
if(DEFINED RUNNER AND NOT DEFINED DESIGN AND NOT jobs STREQUAL "1")
  # Each design in a child process of its own; the runner prints their
  # lines in this order and "FAILED <id>: ..." for a child that failed.
  set(memory "$ENV{MITCAD_CORPUS_MEMORY}")
  if(NOT memory STREQUAL "none" AND NOT memory STREQUAL "0")
    size_mib("${memory}" memory)
    if(memory LESS 4096)
      set(memory 4096)
    endif()
    # Twice the largest known peak of the designs checked here (their rows'
    # `check memory:`, mitcad#4782), as the test runner gives a corpus test
    # with a history: a part without its own history yet got 4G, and
    # 6de035fa's import (3.2G at its peak) ran out of it.
    foreach(entry IN LISTS check_memory)
      string(REGEX REPLACE ":.*" "" entry_id "${entry}")
      string(REGEX REPLACE ".*:" "" entry_mib "${entry}")
      foreach(design IN LISTS designs)
        string(REGEX REPLACE "\\|.*" "" id "${design}")
        if(id STREQUAL entry_id)
          math(EXPR twice "2 * ${entry_mib}")
          if(twice GREATER memory)
            set(memory ${twice})
          endif()
        endif()
      endforeach()
    endforeach()
    set(memory "${memory}M")
  endif()
  # (A list of its own per part: the parts run at once in one WORK.)
  set(list "${WORK}/${list_name}")
  file(WRITE "${list}" "")
  set(not_found "")
  set(listed_ids "")
  foreach(design IN LISTS designs)
    string(REPLACE "|" ";" fields "${design}")
    list(GET fields 0 id)
    list(FIND found_ids "${id}" at)
    if(at EQUAL -1)
      list(APPEND not_found "${id}")
      continue()
    endif()
    set(slower "")
    if(DEFINED SLOWER)
      set(slower "\t-DSLOWER=${SLOWER}")
    endif()
    file(APPEND "${list}" "${id}\t${CMAKE_COMMAND}\t-DCLI=${CLI}\t-DWORK=${WORK}${slower}\t-DDESIGN=${id}\t"
                          "-DDESIGN_FILE=${path_${id}}\t-DROWS=${ROWS}\t-P\t${CMAKE_CURRENT_LIST_FILE}\n")
    # Its state from an earlier run cleared: not started yet (mitcad#5073).
    file(WRITE "${WORK}/${id}.state" "")
    file(WRITE "${WORK}/${id}.problems" "")
    list(APPEND listed_ids "${id}")
    list(LENGTH fields field_count)
    set(check_seconds_${id} "${F3D_DESIGN_DEFAULT_SECONDS}")
    if(field_count GREATER 8)
      list(GET fields 8 row_seconds)
      if(NOT row_seconds STREQUAL "")
        set(check_seconds_${id} "${row_seconds}")
      endif()
    endif()
  endforeach()
  foreach(id IN LISTS not_found)
    message("f3d designs: ${id} not found, not checked")
  endforeach()
  # The designs' expected times and peaks for the runner's start order and
  # memory gate (mitcad#4837, f3d_design_files_table): the test runner's
  # table of their last runs, and the rows' for the designs it lacks.
  set(given "")
  if(DEFINED ENV{MITCAD_CORPUS_FILES} AND EXISTS "$ENV{MITCAD_CORPUS_FILES}")
    file(READ "$ENV{MITCAD_CORPUS_FILES}" given)
  endif()
  f3d_design_files_table(table "${given}" MEMORY ${check_memory} ROWS ${designs})
  string(REGEX REPLACE "\\.txt$" "-files.tsv" files_name "${list_name}")
  file(WRITE "${WORK}/${files_name}" "${table}")
  set(ENV{MITCAD_CORPUS_FILES} "${WORK}/${files_name}")
  # A deadline of its own, F3D_DESIGN_PART_MARGIN seconds before ctest's
  # TIMEOUT ends it (mitcad#5073): the runner then ends the designs still
  # running and starts no more, and this part names each of them with its
  # time so far and its check time. Ended by ctest instead, a part showed
  # only the designs before the first one still running (the runner prints
  # them in the list's order) and "Timeout", which was taken for dev's own
  # failure and skipped.
  set(deadline_option "")
  set(deadline 0)
  if(DEFINED TIMEOUT AND TIMEOUT MATCHES "^[1-9][0-9]*$")
    string(TIMESTAMP now "%s")
    math(EXPR deadline "${TIMEOUT} - (${now} - ${script_start}) - ${F3D_DESIGN_PART_MARGIN}")
    if(deadline GREATER 0)
      set(deadline_option --deadline "${deadline}")
    else()
      set(deadline 0)
    endif()
  endif()
  # The runner's lines straight into the test's output (mitcad#4837): each
  # design's as it ends, so that a part that runs into its TIMEOUT has
  # named the designs that finished, their times, and a design that waited
  # for memory.
  string(TIMESTAMP run_start "%s")
  execute_process(COMMAND "${RUNNER}" --memory "${memory}" --file-timeout 0 ${deadline_option} "${list}"
                  RESULT_VARIABLE status)
  string(TIMESTAMP run_end "%s")
  math(EXPR run_seconds "${run_end} - ${run_start}")
  # Each design that did not pass, named with why (mitcad#5073): its first
  # problem, or that the part's deadline ended it or came before it started.
  # Out of time: the deadline came (in whole seconds) and a design had not
  # ended, not a run that ended just before it.
  set(unfinished 0)
  foreach(id IN LISTS listed_ids)
    set(state_${id} "")
    if(EXISTS "${WORK}/${id}.state")
      file(READ "${WORK}/${id}.state" state_${id})
    endif()
    if(NOT state_${id} STREQUAL "ended")
      math(EXPR unfinished "${unfinished} + 1")
    endif()
  endforeach()
  set(out_of_time FALSE)
  if(deadline GREATER 0 AND run_seconds GREATER_EQUAL deadline AND unfinished GREATER 0)
    set(out_of_time TRUE)
  endif()
  set(named 0)
  foreach(id IN LISTS listed_ids)
    set(state "${state_${id}}")
    set(found_problems "")
    if(EXISTS "${WORK}/${id}.problems")
      file(STRINGS "${WORK}/${id}.problems" found_problems)
    endif()
    if(found_problems)
      list(GET found_problems 0 first)
      list(LENGTH found_problems count)
      if(NOT first MATCHES "^${id}")
        set(first "${id}: ${first}")
      endif()
      if(count GREATER 1)
        math(EXPR others "${count} - 1")
        set(first "${first} (and ${others} more, above)")
      endif()
      list(APPEND problems "${first}")
      math(EXPR named "${named} + 1")
    elseif(state MATCHES "^started ([0-9]+)$")
      math(EXPR ran "${run_end} - ${CMAKE_MATCH_1}")
      if(out_of_time)
        list(APPEND problems "${id}: still running at the part's deadline, after ${ran} s (its check time ${check_seconds_${id}} s)")
      else()
        list(APPEND problems "${id}: ended after ${ran} s without its result (FAILED line above)")
      endif()
      math(EXPR named "${named} + 1")
    elseif(state STREQUAL "" AND out_of_time)
      list(APPEND problems "${id}: not started before the part's deadline (its check time ${check_seconds_${id}} s)")
      math(EXPR named "${named} + 1")
    endif()
  endforeach()
  if(out_of_time)
    string(CONCAT out_of_time_line "the part ran out of its time: stopped after ${run_seconds} s at its own deadline, "
                  "${F3D_DESIGN_PART_MARGIN} s before its TIMEOUT of ${TIMEOUT} s (its designs' check times make "
                  "${f3d_part_${PART}_seconds} s)")
    list(APPEND problems "${out_of_time_line}")
  elseif(NOT status EQUAL 0 AND named EQUAL 0)
    list(APPEND problems "a design${part_name} failed (FAILED lines above), or ${RUNNER} could not run them (exit ${status})")
  endif()
  fail_on_problems()
  return()
endif()
foreach(design IN LISTS designs)
  string(REPLACE "|" ";" fields "${design}")
  list(GET fields 0 id)
  list(GET fields 1 parametric)
  set(inferred "")
  set(limit "")
  set(volumes "")
  list(LENGTH fields field_count)
  if(field_count GREATER 2)
    list(GET fields 2 inferred)
  endif()
  if(field_count GREATER 3)
    list(GET fields 3 limit)
    if(limit AND DEFINED SLOWER)
      math(EXPR limit "${limit} * ${SLOWER}")
    endif()
  endif()
  if(field_count GREATER 4)
    list(GET fields 4 volumes)
  endif()
  set(retried "")
  if(field_count GREATER 5)
    list(GET fields 5 retried)
  endif()
  set(replay_matches "")
  if(field_count GREATER 6)
    list(GET fields 6 replay_matches)
  endif()
  set(deviation "")
  if(field_count GREATER 7)
    list(GET fields 7 deviation)
  endif()
  set(face_difference "")
  if(field_count GREATER 9)
    list(GET fields 9 face_difference)
  endif()
  if(face_difference STREQUAL "")
    set(face_difference 0)
  endif()
  string(REPLACE "," ";" parametric "${parametric}")
  string(REPLACE "," ";" inferred "${inferred}")
  string(REPLACE "," ";" retried "${retried}")
  list(FIND found_ids "${id}" at)
  if(at EQUAL -1)
    if(NOT DEFINED DESIGN)
      message("f3d designs: ${id} not found, not checked")
    endif()
    continue()
  endif()
  set(own_start "")
  if(DEFINED SLOWER)
    set(own_start --own-start-time-scale "${SLOWER}")
  endif()
  string(TIMESTAMP started "%s")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env MITCAD_IMPORT_TRACE=1 MITCAD_DRESSUP_TRACE=1
            "${CLI}" import-f3d "${path_${id}}" --report "${WORK}/${id}.json" ${own_start}
    OUTPUT_FILE "${WORK}/${id}.txt" ERROR_FILE "${WORK}/${id}.trace" RESULT_VARIABLE status)
  string(TIMESTAMP ended "%s")
  math(EXPR took "${ended} - ${started}")
  if(limit AND took GREATER limit)
    list(APPEND problems "${id}: the import took ${took} s, more than its limit of ${limit} s")
  endif()
  if(NOT status EQUAL 0)
    list(APPEND problems "${id}: import-f3d failed (${status})")
    continue()
  endif()
  file(READ "${WORK}/${id}.json" report)
  string(JSON count LENGTH "${report}" designs 0 items)
  math(EXPR last "${count} - 1")
  set(fell "")
  set(item_times "")
  foreach(i RANGE ${last})
    string(JSON name GET "${report}" designs 0 items ${i} name)
    string(JSON type GET "${report}" designs 0 items ${i} type)
    string(JSON outcome GET "${report}" designs 0 items ${i} outcome)
    # Its time on the import's clock (mitcad#4796), for the slowest items
    # in the design's line below.
    string(JSON item_seconds ERROR_VARIABLE item_seconds_missing GET "${report}" designs 0 items ${i} seconds)
    string(JSON item_index GET "${report}" designs 0 items ${i} index)
    if(NOT item_seconds_missing)
      report_hundredths("${item_seconds}" item_cs)
      list(APPEND item_times "${item_cs}:#${item_index}")
    endif()
    string(JSON retry ERROR_VARIABLE retry_missing GET "${report}" designs 0 items ${i} exact_retry)
    string(JSON provenance ERROR_VARIABLE provenance_missing GET "${report}" designs 0 items ${i}
           input_provenance)
    string(JSON index GET "${report}" designs 0 items ${i} index)
    list(FIND parametric "${name}" named)
    if(named EQUAL -1)
      list(FIND parametric "#${index}" named)
    endif()
    if(named GREATER -1 AND NOT outcome STREQUAL "parametric")
      list(APPEND problems "${id}: ${name} ${outcome}, not parametric")
    endif()
    if(outcome STREQUAL "fallback" AND NOT type STREQUAL "BaseFeature")
      # Named by its place on the timeline, `#<i>`: a name a user gave the
      # item stays out of the test's lines.
      list(APPEND fell "#${index}")
    endif()
    list(FIND retried "${name}" may_retry)
    if(may_retry EQUAL -1)
      list(FIND retried "#${index}" may_retry)
    endif()
    if(outcome STREQUAL "parametric" AND NOT retry_missing AND may_retry EQUAL -1)
      list(APPEND problems "${id}: ${name} is parametric after a retry on the file's exact state")
    endif()
    list(FIND inferred "${name}" may_infer)
    if(may_infer EQUAL -1)
      list(FIND inferred "#${index}" may_infer)
    endif()
    if(outcome STREQUAL "parametric" AND NOT provenance_missing AND NOT provenance STREQUAL "read"
       AND may_infer EQUAL -1)
      list(APPEND problems "${id}: ${name}'s inputs ${provenance}, not read")
    endif()
  endforeach()
  # Fully parametric (mitcad#2739): a design whose items fall back goes to
  # the lab queue.
  if(fell)
    string(REPLACE ";" ", " shown "${fell}")
    list(APPEND problems "${id}: items fall back (not in the lab queue): ${shown}")
  endif()
  # Nor do the stored bodies replace the replay's at its end where they
  # differ (mitcad#3318): the final bodies then match the file's because
  # they are its own, and the design is not replayed.
  string(JSON replay_result ERROR_VARIABLE replay_missing GET "${report}" designs 0 replay_result)
  if(NOT replay_missing AND replay_result STREQUAL "replaced" AND NOT fell)
    string(JSON replay_message GET "${report}" designs 0 replay_message)
    list(APPEND problems "${id}: the stored bodies replace the replay's (not in the lab queue): ${replay_message}")
  endif()
  # Where the row says so (`replay matches: yes`, mitcad#4313), the replay's
  # own final bodies match the stored ones, face counts included: not only
  # within the volume tolerance.
  if(replay_matches STREQUAL "yes" AND NOT replay_result STREQUAL "matching")
    string(JSON first_warning ERROR_VARIABLE warning_missing GET "${report}" designs 0 warnings 0)
    if(warning_missing)
      set(first_warning "")
    endif()
    list(APPEND problems "${id}: the replay is \"${replay_result}\", not matching the stored bodies: ${first_warning}")
  endif()
  # The final bodies against those stored in the file, and the bodies the
  # file hides (mitcad#1175).
  if(volumes)
    string(JSON body_count LENGTH "${report}" designs 0 bodies)
    if(body_count EQUAL 0)
      list(APPEND problems "${id}: no stored body compared")
    else()
      math(EXPR last_body "${body_count} - 1")
      foreach(b RANGE ${last_body})
        string(JSON file GET "${report}" designs 0 bodies ${b} file)
        string(JSON dv ERROR_VARIABLE dv_missing GET "${report}" designs 0 bodies ${b} volume_difference)
        if(dv_missing)
          list(APPEND problems "${id}: the stored body ${file} has no body in the import")
          continue()
        endif()
        string(REGEX REPLACE "^-" "" dv_abs "${dv}")
        if(dv_abs GREATER volumes)
          list(APPEND problems "${id}: the body of ${file} differs in volume by ${dv} (relative), more than ${volumes}")
        endif()
      endforeach()
    endif()
    string(JSON hidden ERROR_VARIABLE hidden_missing GET "${report}" designs 0 appearances hidden)
    string(JSON hidden_set ERROR_VARIABLE hidden_set_missing GET "${report}" designs 0 appearances hidden_set)
    if(hidden_missing)
      set(hidden 0)
    endif()
    if(hidden_set_missing)
      set(hidden_set 0)
    endif()
    if(NOT hidden EQUAL hidden_set)
      list(APPEND problems "${id}: ${hidden_set} of the file's ${hidden} hidden bodies hidden")
    endif()
  endif()
  # The final bodies against the stored ones (f3d_design_body_checks in
  # f3d-design-rows.cmake): their surfaces within the row's `surface
  # deviation:` (mm, mitcad#4677), or within the import's geometric
  # tolerance where the row gives none, and their face counts within its
  # `face difference:` (0 without it; mitcad#4794).
  f3d_design_body_checks("${report}" "${id}" "${deviation}" "${face_difference}")
  list(APPEND problems ${f3d_body_problems})
  foreach(note IN LISTS f3d_body_notes)
    message("f3d designs: ${note}")
  endforeach()
  # The phases' times from the trace.
  file(STRINGS "${WORK}/${id}.trace" reading REGEX "file read: inputs found in [0-9.]+ s")
  file(STRINGS "${WORK}/${id}.trace" items REGEX "^import: \\[[0-9.]+\\] item [0-9]+:")
  file(STRINGS "${WORK}/${id}.trace" faces REGEX "^import: appearance of face .* in [0-9.]+ s$")
  if(NOT reading OR NOT items)
    list(APPEND problems "${id}: the trace has no reading time or no items")
    continue()
  endif()
  list(GET reading 0 reading)
  string(REGEX REPLACE ".* in ([0-9.]+) s.*" "\\1" reading "${reading}")
  # The replay's time is the trace's last time stamp, where the last item
  # ends: the last item's own line is where it starts, 0.00 s in a design
  # of three items whose last one, its only body, took 0.06 s (its reading,
  # 0.01 s under load, then counted as longer than the replay).
  # The largest stamp: workers' lines may come out of order. Only the stamps
  # themselves are listed: whole lines hold unbalanced brackets (an item's
  # inputs as JSON), inside which CMake does not split a list, so lines ran
  # together and most stamps were lost.
  file(READ "${WORK}/${id}.trace" trace_text)
  string(REGEX MATCHALL "\nimport: \\[[0-9.]+\\]" stamps "${trace_text}")
  set(replay "0.00")
  set(replay_max 0)
  foreach(line IN LISTS stamps)
    string(REGEX REPLACE "^\nimport: \\[([0-9.]+)\\]$" "\\1" stamp "${line}")
    hundredths("${stamp}" stamp_cs)
    if(stamp_cs GREATER replay_max)
      set(replay_max ${stamp_cs})
      set(replay "${stamp}")
    endif()
  endforeach()
  set(applying 0)
  foreach(line IN LISTS faces)
    string(REGEX REPLACE ".* in ([0-9.]+) s$" "\\1" s "${line}")
    hundredths("${s}" s)
    math(EXPR applying "${applying} + ${s}")
  endforeach()
  hundredths("${reading}" reading_cs)
  hundredths("${replay}" replay_cs)
  math(EXPR beside "${reading_cs} + ${applying}")
  # The three slowest items with their times (mitcad#4796): a design that
  # slows down names the items that did, by their places on the timeline.
  list(SORT item_times COMPARE NATURAL ORDER DESCENDING)
  set(slowest "")
  foreach(entry IN LISTS item_times)
    list(LENGTH slowest shown_count)
    if(shown_count GREATER_EQUAL 3)
      break()
    endif()
    string(REGEX REPLACE "^([0-9]+):(.*)$" "\\1" entry_cs "${entry}")
    string(REGEX REPLACE "^([0-9]+):(.*)$" "\\2" entry_item "${entry}")
    math(EXPR entry_whole "${entry_cs} / 100")
    math(EXPR entry_fraction "${entry_cs} % 100")
    if(entry_fraction LESS 10)
      set(entry_fraction "0${entry_fraction}")
    endif()
    list(APPEND slowest "${entry_item} ${entry_whole}.${entry_fraction} s")
  endforeach()
  string(REPLACE ";" ", " slowest "${slowest}")
  message("f3d designs: ${id}: ${took} s in all, reading ${reading} s, replay ${replay} s, appearances "
          "${applying} cs; slowest items: ${slowest}; falling back: ${fell}")
  if(beside GREATER replay_cs)
    list(APPEND problems "${id}: reading (${reading} s) and the appearances (${applying} cs) took longer than the replay (${replay} s)")
  endif()
endforeach()
fail_on_problems()
