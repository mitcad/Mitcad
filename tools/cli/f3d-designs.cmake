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
# mitcad#832); each child is this script with DESIGN and DESIGN_FILE. A
# child may commit the larger of MITCAD_CORPUS_MEMORY and 4G (a design's
# import has taken over 2G) and has no time limit of its own (the designs'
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
#   cmake -DCLI=<mitcad-cli> -DWORK=<dir> [-DSLOWER=<factor>] [-DRUNNER=<mitcad_run_parallel>]
#         [-DROWS=<folder of row files>] -P f3d-designs.cmake

cmake_minimum_required(VERSION 3.24)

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

# Fails the test with the problems found so far, if any.
function(fail_on_problems)
  if(problems)
    string(REPLACE ";" "\n  " shown "${problems}")
    message(FATAL_ERROR "f3d designs:\n  ${shown}")
  endif()
endfunction()

# Seconds as the trace gives them (two decimals) in hundredths.
function(hundredths seconds out)
  string(REPLACE "." "" digits "${seconds}")
  string(REGEX REPLACE "^0+([0-9])" "\\1" digits "${digits}")
  set(${out} "${digits}" PARENT_SCOPE)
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
foreach(variable MITCAD_F3D_CORPUS MITCAD_F3D_BACKUP)
  if(DEFINED ENV{${variable}})
    string(REPLACE ";" ":" value "$ENV{${variable}}")
    string(REPLACE ":" ";" value "${value}")
    foreach(folder IN LISTS value)
      if(IS_DIRECTORY "${folder}")
        list(APPEND folders "${folder}")
        # The reported files beside it (mitcad#1175).
        get_filename_component(parent "${folder}" DIRECTORY)
        file(GLOB reported LIST_DIRECTORIES true "${parent}/*-reported")
        foreach(r IN LISTS reported)
          if(IS_DIRECTORY "${r}")
            list(APPEND folders "${r}")
          endif()
        endforeach()
      endif()
    endforeach()
  endif()
endforeach()
if(folders)
  list(REMOVE_DUPLICATES folders)
endif()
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
  lab_queue_line("f3d designs" ${left_out})
  # The rows out of the test (mitcad#4252: what the list kept as commented
  # out rows).
  if(f3d_out_of_test)
    list(JOIN f3d_out_of_test ", " names)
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
    set(memory "${memory}M")
  endif()
  set(list "${WORK}/designs.txt")
  file(WRITE "${list}" "")
  set(not_found "")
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
  endforeach()
  foreach(id IN LISTS not_found)
    message("f3d designs: ${id} not found, not checked")
  endforeach()
  execute_process(COMMAND "${RUNNER}" --memory "${memory}" --file-timeout 0 "${list}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  string(REGEX REPLACE "\n$" "" shown "${out}")
  message("${shown}")
  if(NOT status EQUAL 0)
    list(APPEND problems "a design failed (FAILED lines above), or ${RUNNER} could not run them (exit ${status})")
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
  foreach(i RANGE ${last})
    string(JSON name GET "${report}" designs 0 items ${i} name)
    string(JSON type GET "${report}" designs 0 items ${i} type)
    string(JSON outcome GET "${report}" designs 0 items ${i} outcome)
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
  message("f3d designs: ${id}: ${took} s in all, reading ${reading} s, replay ${replay} s, appearances "
          "${applying} cs; falling back: ${fell}")
  if(beside GREATER replay_cs)
    list(APPEND problems "${id}: reading (${reading} s) and the appearances (${applying} cs) took longer than the replay (${replay} s)")
  endif()
endforeach()
fail_on_problems()
