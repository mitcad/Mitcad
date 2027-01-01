# SPDX-License-Identifier: MIT
# Single .f3d designs checked item by item (mitcad#311): each found by its
# content id (the first 8 hex digits of its SHA-256; only files of its
# row's `file size:` are read for it, mitcad#7556) under the folders of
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
#   mitcad#3318); the items a row names `fallback:` (mitcad#5689: known
#   fallbacks, each with its open ticket in the row's comments) aside,
#   which may fall back and replace the replay's bodies after them, and
#   one of which that comes in parametric is a note to move it to
#   `parametric:`; so may the items a row names `broken in the design:`
#   (mitcad#5112), whose note in the report must then say that they are;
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
# - where a row gives `after the replay:` (the design's target on an idle
#   machine, whole seconds), the trace says in words why each of its cuts of the
#   bodies that differ stopped or failed (mitcad#5256,
#   f3d_design_after_replay), and a time from the trace's "comparing the
#   final bodies" to its last time stamp over the figure (SLOWER times it
#   under a time scale) is a note, not a failure, with the comparisons'
#   time, its slowest two bodies (their faces, their points' time and the
#   rest) and the bodies the trace cut: the comparison's and the cuts'
#   deadlines stretch with the machine's load on the wall clock (up to four
#   times), so a time gate would test the load. A line after the design's
#   time line (below) gives that time and where it went for every design,
#   with or without the key;
# - where a row gives a `volume tolerance:` (relative), every body stored in
#   the file has a body in the import whose volume is within it, and every
#   body the file hides is hidden (mitcad#1175);
# - where a row says `replay matches: yes`, the report's `replay_result` is
#   "matching": the replay's own final bodies are the stored ones, their
#   face counts included (mitcad#4313); or, where the row names items
#   `fallback:`, "replaced" by those items alone, no stored body brought
#   in at the end (f3d_design_replaced_by_fallbacks, mitcad#5689);
# - where a row gives a `surface deviation:` (mm), every body stored in the
#   file has a body in the import whose surface lies within it of the
#   stored one's (the body comparison's `max_deviation`; mitcad#4677),
#   bodies of over 300 faces measured by their points only
#   (`MITCAD_IMPORT_EVERY_BODY`, mitcad#5240; one left without a
#   deviation named on a line, mitcad#5252);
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
#   other item named parametric;
# - where a row names items `carried:` (mitcad#5252, the checks of the
#   former f3d.sweep_carried), the import also saves the design, and each
#   of those items is verified against the file's history with no base
#   feature of its component between its feature and the next item's (a
#   base feature the warnings name as the next item's start is printed,
#   not failed; f3d_design_carried_checks);
# - where a row gives `body trace:` (mitcad#5255) and the final bodies
#   differ from the stored ones, each body's measures and the trace's
#   lines telling where it leaves its history state are printed, not
#   failed (f3d_design_body_trace);
# - where a row says `deviation trace: yes` (mitcad#4868), each item's
#   line against its history state is printed, and then the first item
#   whose bodies lie farther than 0.01 mm from its state with its own part
#   of the trace, its walked faces' conversions first among its geometry
#   lines (mitcad#5202) and the faces only it or only its state has there
#   (mitcad#5353), or one line saying every item lies within; not failed
#   (departure_trace), unless the row also says `departure fails: <items>`
#   (mitcad#5353): then such an item fails the test, and the bodies of
#   <items>, written while the import ran (MITCAD_IMPORT_DUMP with
#   MITCAD_IMPORT_DUMP_ITEMS), are kept as `<WORK>/<id>.failed.dump/` and
#   listed. Then the items after which the bodies have more faces than
#   their history states, with the faces only one side has (mitcad#5658,
#   surplus_trace), or one line saying no item has more; not failed.
#
# A row with `diagnosis:` (mitcad#5112) is imported and checked as the
# others, but what the check finds does not fail the test: each problem is
# a line `diagnosis, not a failure`, and each item that is not parametric
# or whose inputs were not read is named by its place with its type,
# outcome, inputs, report note, deviation and retry (each on one line), how
# the replay ended, and, for an item that falls back, is partial or is
# skipped with something to build, its trace lines (those naming it, the
# decoder's about it, and its own part of the trace, from the line that
# starts it to the next item's; the import traces each item's first misses,
# MITCAD_IMPORT_TRACE_MISS, so that part says where the faces of a
# definition that missed and the file's new faces lie). With no runs of
# single designs, a design
# whose fallbacks' causes are not yet known is diagnosed so by the bundle
# check.
#
# A design whose check finds problems keeps that run's trace, report and
# output as `<WORK>/<id>.failed.trace`, `.failed.json` and `.failed.txt`
# (mitcad#5233), replaced only by its next failing run: a design that fails
# in some checks and passes in others is compared with a passing run's
# `<id>.trace` from them, which the next check overwrites. Each item the
# row names parametric that is not is a problem line with the report's
# note on why ("Fillet3 fallback, not parametric (<note>)"), and an import
# that ran low on memory says so in a line of its own (the report's
# `low_memory`: where, against which limit, how many items took the
# file's bodies), so that the check's log itself tells why an item went
# another way. The first of those items (in timeline order; the ones after
# it may only follow from it) has its trace lines printed as a diagnosed
# item's, each line starting `first item off <id> #<i>`.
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
# process of its own, several at once (MITCAD_CORPUS_JOBS; with 1 too, one
# child after another, so that the part keeps its own deadline and the test
# runner gets its designs' times, mitcad#7462; the longest first by the
# designs' own times when the test runner gives them, mitcad#832); each
# child is this script with DESIGN and DESIGN_FILE. The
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
# (mitcad#2683) for the designs' limits, and the part's own deadline
# takes the factor too. The import itself gives every time of an item
# that factor (its whole time, its own start and a thread's sizing
# offset; the bridges read the variable), so --own-start-time-scale gets
# SLOWER without it: the build's factor alone, not the time scale twice.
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
# With OWN=<id> (mitcad#6060) only that design is checked, as a part of one
# design: the ctest f3d.slow_designs.<id> of a design whose row says `own
# test:` (its import takes over about 60 s), which no part checks. Its
# lines and failure name it, and its limit is f3d_design_own_timeout's.
#
# Each import runs with MITCAD_TRACE_FILLET_SEAM_FORMS (mitcad#5859): the
# rounding walk (OCCT port patch 5549) says on the standard error, in the
# design's `<id>.trace`, each piece walked on past a face's seam that needs
# the quasi-angular sections after a piece before it with the rational ones
# (the order the patch leaves in two surfaces of other forms across the
# seam, which the faces' join cannot make one face). A design whose trace
# has such a line gets a note `f3d designs: <id>: <n> rounding pieces past
# a seam ...`, not a failure, so that the corpus check finds the designs
# with that order without the walk's whole trace.
#
# A row's `check script:` (mitcad#6053) names a script of tools/cli that
# checks more of the design's own run, with the traces its `check traces:`
# asks for and, with `check saved:`, the design the import saves: a test
# that imported the same design once more for a few items is then a part of
# the one import here. Its lines are printed, and its failure is one of the
# design's problems.
#
#   cmake -DCLI=<mitcad-cli> -DWORK=<dir> [-DSLOWER=<factor>] [-DRUNNER=<mitcad_run_parallel>]
#         [-DROWS=<folder of row files>] [-DPART=<k> -DPARTS=<n> | -DOWN=<id>] -P f3d-designs.cmake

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
elseif(DEFINED OWN)
  f3d_design_rows_read("${ROWS}" "${OWN}")
else()
  f3d_design_rows_read("${ROWS}")
endif()
set(designs "${f3d_designs}")
set(in_reference_folder "${f3d_in_reference_folder}")
set(problems "${f3d_row_problems}")
set(out_of_test "${f3d_out_of_test}")
set(file_sizes "${f3d_file_sizes}")
set(check_memory "${f3d_check_memory}")
set(carried_rows "${f3d_carried}")
set(body_traced "${f3d_body_traced}")
set(deviation_trace "${f3d_deviation_trace}")
set(after_replay_limits "${f3d_after_replay_limits}")
set(probe_rows "${f3d_probes}")
set(departure_fails "${f3d_departure_fails}")
set(fallback_rows "${f3d_fallbacks}")
set(broken_rows "${f3d_broken_in_design}")
set(accepted_rows "${f3d_accepted_deviations}")
set(script_rows "${f3d_check_scripts}")
set(script_trace_rows "${f3d_check_traces}")
set(script_saved_rows "${f3d_check_saved}")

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
  # designs and the limit they make: the sum of their check times, which
  # the limit holds (f3d_design_part_timeout, mitcad#4852), and the time
  # they take two at once (the longest design or half the sum;
  # mitcad#4837).
  math(EXPR part_wall "(${f3d_part_${PART}_seconds} + 1) / 2")
  if(f3d_part_${PART}_longest GREATER part_wall)
    set(part_wall ${f3d_part_${PART}_longest})
  endif()
  message("f3d designs: part ${PART} of ${PARTS}: ${part_count} designs, ${f3d_part_${PART}_seconds} s of check time, "
          "${part_wall} s two at once (limit ${f3d_part_${PART}_timeout} s): ${part_shown}")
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
    # The designs no part checks (mitcad#6060).
    if(f3d_own_tests)
      list(JOIN f3d_own_tests ", " own_shown)
      message("f3d designs: in tests of their own, f3d.slow_designs.<id>, not checked here: ${own_shown}")
    endif()
  endif()
  set(part_budget "its designs' check times make ${f3d_part_${PART}_seconds} s, ${part_wall} s two at once")
endif()

# One design by itself (mitcad#6060): its row alone was read above.
if(DEFINED OWN AND NOT DEFINED DESIGN)
  if(DEFINED PART)
    message(FATAL_ERROR "f3d designs: OWN (one design) and PART are not for the same run")
  endif()
  set(part_name " (${OWN} by itself)")
  set(list_name "designs-${OWN}.txt")
  foreach(design IN LISTS designs)
    f3d_design_row_seconds(own_seconds "${design}")
    f3d_design_own_timeout(own_timeout "${design}")
    message("f3d designs: ${OWN} by itself: ${own_seconds} s of check time (limit ${own_timeout} s)")
    set(part_budget "its check time makes ${own_seconds} s")
    if(DEFINED TIMEOUT AND NOT TIMEOUT STREQUAL "${own_timeout}")
      message("f3d designs: ${OWN}'s TIMEOUT is ${TIMEOUT} s from the configure step, its row now makes "
              "${own_timeout} s (the row changed since; configure again)")
    endif()
  endforeach()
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

# The designs' ids, then their files, by their rows' sizes and their
# contents (f3d_design_files_find, mitcad#7556).
set(wanted "")
set(wanted_files "")
foreach(design IN LISTS designs)
  string(REPLACE "|" ";" fields "${design}")
  list(GET fields 0 id)
  list(APPEND wanted "${id}")
  foreach(entry IN LISTS file_sizes)
    if(entry MATCHES "^([^:]+):([0-9]+)$" AND CMAKE_MATCH_1 STREQUAL id)
      list(APPEND wanted_files "${entry}")
      set(size_${id} "${CMAKE_MATCH_2}")
    endif()
  endforeach()
endforeach()
if(NOT DEFINED DESIGN)
  f3d_design_files_find(FOLDERS ${folders} WANTED ${wanted_files} REFERENCE ${in_reference_folder})
  set(found_ids "${f3d_found}")
  foreach(id IN LISTS found_ids)
    set(path_${id} "${f3d_found_path_${id}}")
  endforeach()
  list(LENGTH found_ids found_count)
  list(LENGTH wanted wanted_count)
  message("f3d designs: ${found_count} of ${wanted_count} designs found, ${f3d_files_hashed} files read for their content ids")
endif()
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
# A design's own budget, its row's check time (a bundle check's time on the
# usual machines), takes the factor too (the part and each design's child
# alike): the note on a design over twice it and the part's failure that
# names a design still running at its deadline compare and name the scaled
# time, not the usual machines' one.
set(check_time_scale 1)
if(time_scale MATCHES "^([1-9][0-9]?|100)$")
  set(check_time_scale "${time_scale}")
endif()
# check_time_text(<out> <seconds>): "<seconds> s", and under a time scale
# "<seconds> s, <scaled> s at the time scale <factor>".
function(check_time_text out seconds)
  set(text "${seconds} s")
  if(check_time_scale GREATER 1 AND seconds MATCHES "^[0-9]+$")
    math(EXPR scaled "${seconds} * ${check_time_scale}")
    string(APPEND text ", ${scaled} s at the time scale ${check_time_scale}")
  endif()
  set(${out} "${text}" PARENT_SCOPE)
endfunction()
if(NOT DEFINED DESIGN AND NOT time_scale STREQUAL "" AND NOT time_scale STREQUAL "1")
  if(NOT time_scale MATCHES "^([1-9][0-9]?|100)$")
    message(FATAL_ERROR "MITCAD_TEST_TIME_SCALE must be a whole number from 1 to 100, not \"${time_scale}\"")
  endif()
  if(NOT DEFINED SLOWER)
    set(SLOWER 1)
  endif()
  math(EXPR SLOWER "${SLOWER} * ${time_scale}")
  message("f3d designs: time scale ${time_scale} (MITCAD_TEST_TIME_SCALE): limits and own-start time ${SLOWER} times")
  # The part's own deadline too: ctest's TIMEOUT took the factor when the
  # build was configured (cmake/TestTimeScale.cmake), the -DTIMEOUT the
  # part was given did not, and the deadline below it ended the part at a
  # third of its scaled TIMEOUT (the slower machine's rehearsal of 17.12.).
  if(DEFINED TIMEOUT AND TIMEOUT MATCHES "^[1-9][0-9]*$")
    math(EXPR TIMEOUT "${TIMEOUT} * ${time_scale}")
    message("f3d designs: the part's TIMEOUT ${TIMEOUT} s (${time_scale} times its designs' limit)")
  endif()
endif()

file(MAKE_DIRECTORY "${WORK}")
if(DEFINED RUNNER AND NOT DEFINED DESIGN)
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
    message("f3d designs: ${id} not found, not checked (its row's file size: ${size_${id}} bytes)")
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
  # time so far and its check time. The time in which the designs waited for
  # a processor does not count, up to three times the deadline (W-145), as
  # the test runner counts the part's TIMEOUT (tools/testrun/src/limit.rs).
  # Ended by ctest instead, a part showed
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
  # Out of time: the runner says by its exit status 3 that its deadline came,
  # and a design had not ended. Not by the seconds the run took: the runner
  # leaves out the wait for a processor, so on a full node a run may take
  # longer than the deadline without its deadline having come (W-627).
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
  if(deadline GREATER 0 AND status STREQUAL "3" AND unfinished GREATER 0)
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
        check_time_text(budget "${check_seconds_${id}}")
        list(APPEND problems "${id}: still running at the part's deadline, after ${ran} s (its check time ${budget})")
      else()
        list(APPEND problems "${id}: ended after ${ran} s without its result (FAILED line above)")
      endif()
      math(EXPR named "${named} + 1")
    elseif(state STREQUAL "" AND out_of_time)
      check_time_text(budget "${check_seconds_${id}}")
      list(APPEND problems "${id}: not started before the part's deadline (its check time ${budget})")
      math(EXPR named "${named} + 1")
    endif()
  endforeach()
  if(out_of_time)
    string(CONCAT out_of_time_line "the part ran out of its time: stopped after ${run_seconds} s at its own deadline of "
                  "${deadline} s, the wait for a processor not counted, ${F3D_DESIGN_PART_MARGIN} s before its TIMEOUT "
                  "of ${TIMEOUT} s (${part_budget})")
    list(APPEND problems "${out_of_time_line}")
  elseif(NOT status EQUAL 0 AND named EQUAL 0)
    list(APPEND problems "a design${part_name} failed (FAILED lines above), or ${RUNNER} could not run them (exit ${status})")
  endif()
  fail_on_problems()
  return()
endif()
# A diagnosed design's problems (its row's `diagnosis:`, mitcad#5112) are
# lines of their own, not failures: those it added since diagnosis_from
# (the problems' count when it started) are printed and taken out.
set(diagnosis_from "")
macro(diagnosis_settle)
  if(NOT diagnosis_from STREQUAL "")
    list(LENGTH problems problem_count)
    if(problem_count GREATER diagnosis_from)
      list(SUBLIST problems ${diagnosis_from} -1 found)
      list(SUBLIST problems 0 ${diagnosis_from} problems)
      foreach(problem IN LISTS found)
        message("f3d designs: diagnosis, not a failure: ${problem}")
      endforeach()
    endif()
    set(diagnosis_from "")
  endif()
endmacro()
# A trace line shown in a diagnosis (mitcad#5112), cut at 2000 characters
# (a line may list thousands of curves). A function, not a macro: a macro
# pastes its arguments into its body, where a quote of the line would end
# the string. The lines start with `diagnosis`, or with `trace_label` where
# the caller sets it (the first item that went another way in a failing
# check, mitcad#5233).
function(diagnosis_line id index kind line)
  string(STRIP "${line}" shown_line)
  string(LENGTH "${shown_line}" shown_length)
  if(shown_length GREATER 2000)
    string(SUBSTRING "${shown_line}" 0 2000 shown_line)
    set(shown_line "${shown_line} ...")
  endif()
  set(label diagnosis)
  if(DEFINED trace_label)
    set(label "${trace_label}")
  endif()
  message("f3d designs: ${label} ${id} #${index} ${kind}: ${shown_line}")
endfunction()
# The trace lines of a diagnosed design's item (mitcad#5112): those naming
# it by its place (`item <i>:` and `(item <i>)`, at most 80), the
# decoder's lines about it (`decode: item <i + 1>:`), and the item's own
# part of the trace (`own:`): from the line that starts it to the line that
# starts the next item, at most 250 lines, and of the lines after them the
# shapes written as BREP text (`boolean-trace: operand` and `brep|`), whole or
# of no use (mitcad#6282). The trace counts the items from
# 1 (`item <i + 1>: <name>`), the report's places from 0: the 60 lines
# after the first line naming item i, shown before, were mostly the item
# before it (the sketch of a revolve). The trace's brackets and semicolons
# are shown as parentheses and commas, as a CMake list would split or join
# lines at them. (Its lines start as diagnosis_line's: `diagnosis` or the
# caller's `trace_label`.)
function(diagnosis_trace id index text)
  set(label diagnosis)
  if(DEFINED trace_label)
    set(label "${trace_label}")
  endif()
  math(EXPR number "${index} + 1")
  math(EXPR next "${index} + 2")
  string(REGEX MATCHALL "\nimport: [^\n]*item ${index}[:)][^\n]*" named "${text}")
  # (Not the line that starts the item before it, `item <i>: <name>`.)
  list(FILTER named EXCLUDE REGEX "^\nimport: \\([0-9.]+\\) item ${index}: ")
  list(LENGTH named named_count)
  set(shown 0)
  foreach(line IN LISTS named)
    if(shown GREATER_EQUAL 80)
      math(EXPR more "${named_count} - ${shown}")
      message("f3d designs: ${label} ${id} #${index} trace: ... ${more} more lines")
      break()
    endif()
    diagnosis_line("${id}" "${index}" trace "${line}")
    math(EXPR shown "${shown} + 1")
  endforeach()
  string(REGEX MATCHALL "\ndecode: item ${number}:[^\n]*" decoded "${text}")
  foreach(line IN LISTS decoded)
    diagnosis_line("${id}" "${index}" decode "${line}")
  endforeach()
  string(REGEX MATCH "\nimport: \\([0-9.]+\\) item ${number}: [^\n]*" header "${text}")
  if(header STREQUAL "")
    message("f3d designs: ${label} ${id} #${index}: no trace line starts the item")
    return()
  endif()
  string(FIND "${text}" "${header}" at)
  string(SUBSTRING "${text}" ${at} -1 own)
  string(REGEX MATCH "\nimport: \\([0-9.]+\\) item ${next}: " next_header "${own}")
  if(NOT next_header STREQUAL "")
    string(FIND "${own}" "${next_header}" end)
    string(SUBSTRING "${own}" 0 ${end} own)
  endif()
  string(REPLACE "\n" ";" own "${own}")
  # (The sketch's curves, regions and profile loops one line each: only the
  # first 10 of each kind, so a sketch of thousands of curves leaves room
  # for the definitions' lines after them; mitcad#5112, an extrusion's 5859
  # lines of curves hid why its definitions were refused.)
  set(listed_curve 0)
  set(listed_region 0)
  set(listed_loop 0)
  set(listed_left 0)
  set(kept "")
  foreach(line IN LISTS own)
    if(line STREQUAL "")
      continue()
    endif()
    set(kind "")
    if(line MATCHES "^import:   curve c")
      set(kind curve)
    elseif(line MATCHES "^import:   region r")
      set(kind region)
    elseif(line MATCHES "^import: profile loop ")
      set(kind loop)
    endif()
    if(NOT kind STREQUAL "")
      if(listed_${kind} GREATER_EQUAL 10)
        math(EXPR listed_left "${listed_left} + 1")
        continue()
      endif()
      math(EXPR listed_${kind} "${listed_${kind}} + 1")
    endif()
    list(APPEND kept "${line}")
  endforeach()
  set(shown 0)
  set(more 0)
  foreach(line IN LISTS kept)
    if(line MATCHES "^boolean-trace: (brep[|]|operand )")
      diagnosis_line("${id}" "${index}" own "${line}")
    elseif(shown GREATER_EQUAL 250)
      math(EXPR more "${more} + 1")
    else()
      diagnosis_line("${id}" "${index}" own "${line}")
      math(EXPR shown "${shown} + 1")
    endif()
  endforeach()
  if(more GREATER 0)
    message("f3d designs: ${label} ${id} #${index} own: ... about ${more} more lines")
  endif()
  if(listed_left GREATER 0)
    message("f3d designs: ${label} ${id} #${index} own: ${listed_left} more lines of the sketch's curves, regions and profile loops left out")
  endif()
endfunction()
# The first departure of a row's `deviation trace: yes` (mitcad#5202): the
# first item whose bodies lie farther from its history state than the
# import's default geometric tolerance, 0.01 mm (mitcad#224), either way,
# read from the deviation lines the trace has after each item, and that
# item's own part of the trace, from the line that starts it to its
# deviation line: the lines of its walked faces' conversions (the dressup
# trace, MITCAD_DRESSUP_TRACE: each converted face with how far its boundary
# moved, boundary_moved in geometry/src/canonical.cpp, and the conversions
# refused) at most 100, the lines naming the faces only the replay or only
# the state has (`<item>: departing`, the import's first departing item,
# core/import-replay/src/departure.rs, mitcad#5353) at most 40, its other
# geometry lines at most 200, its import lines at most 60, the rest
# counted, each cut at 600 characters. With no
# such item, one line says so. Sets departure_first in the caller's scope:
# the first departing item's deviation line, empty with none. <text> is the trace with a newline first and
# its brackets and semicolons shown as parentheses and commas. The deviation
# lines give their distances with four decimals (trace_state_deviation in
# core/import-replay), compared here in units of 0.0001 mm.
function(departure_trace id text)
  string(REGEX MATCHALL "\nimport: [^\n]*: against its history state [^\n]*: the replay's samples [0-9]+\\.[0-9]+ mm off[^\n]*"
         deviations "${text}")
  set(first "")
  foreach(line IN LISTS deviations)
    if(NOT line MATCHES "the replay's samples ([0-9]+)\\.([0-9][0-9][0-9][0-9]) mm off.* the state's ([0-9]+)\\.([0-9][0-9][0-9][0-9]) mm")
      continue()
    endif()
    # (The replay's distance and the state's, whole millimetres and four
    # decimals each, kept before the next regular expression resets them.)
    set(parts "${CMAKE_MATCH_1}" "${CMAKE_MATCH_2}" "${CMAKE_MATCH_3}" "${CMAKE_MATCH_4}")
    set(farther FALSE)
    foreach(at IN ITEMS 0 2)
      math(EXPR fraction_at "${at} + 1")
      list(GET parts ${at} whole)
      list(GET parts ${fraction_at} fraction)
      # (No leading zeros: math(EXPR) reads the digits as they are.)
      string(REGEX REPLACE "^0+([0-9])" "\\1" whole "${whole}")
      string(REGEX REPLACE "^0+([0-9])" "\\1" fraction "${fraction}")
      math(EXPR units "${whole} * 10000 + ${fraction}")
      if(units GREATER 100)
        set(farther TRUE)
      endif()
    endforeach()
    if(farther)
      set(first "${line}")
      break()
    endif()
  endforeach()
  list(LENGTH deviations deviation_count)
  set(departure_first "" PARENT_SCOPE)
  if(first STREQUAL "")
    message("f3d designs: ${id}: every one of the ${deviation_count} items traced lies within 0.01 mm of its history state")
    return()
  endif()
  string(STRIP "${first}" shown_first)
  message("f3d designs: ${id}: the first departure: ${shown_first}")
  # (For a row's `departure fails`, mitcad#5353.)
  set(departure_first "${shown_first}" PARENT_SCOPE)
  string(FIND "${text}" "${first}" end)
  string(LENGTH "${first}" first_length)
  math(EXPR end "${end} + ${first_length}")
  string(SUBSTRING "${text}" 0 ${end} before)
  string(REGEX MATCHALL "\nimport: \\([0-9.]+\\) item [0-9]+: [^\n]*" headers "${before}")
  set(start 0)
  if(headers)
    list(GET headers -1 header)
    string(FIND "${before}" "${header}" start REVERSE)
  else()
    message("f3d designs: ${id} departure: no trace line starts the item")
  endif()
  string(SUBSTRING "${before}" ${start} -1 own)
  string(REPLACE "\n" ";" own "${own}")
  set(walked_shown 0)
  set(departing_shown 0)
  set(geometry_shown 0)
  set(import_shown 0)
  set(left 0)
  foreach(line IN LISTS own)
    if(line STREQUAL "")
      continue()
    endif()
    # (An item's extra faces are shown in their own part, surplus_trace,
    # mitcad#5658.)
    if(line MATCHES "^import: [^:]*: more faces")
      continue()
    endif()
    if(line MATCHES "^dressup-trace: walked ")
      # (Limited apart: a rounding's conversions come after its build's
      # lines, which alone may fill the other lines' limit.)
      if(walked_shown GREATER_EQUAL 100)
        math(EXPR left "${left} + 1")
        continue()
      endif()
      math(EXPR walked_shown "${walked_shown} + 1")
    elseif(line MATCHES "^import: [^:]*: departing")
      # (Limited apart too: they come last, right before the deviation
      # line, after import lines that may fill their limit.)
      if(departing_shown GREATER_EQUAL 40)
        math(EXPR left "${left} + 1")
        continue()
      endif()
      math(EXPR departing_shown "${departing_shown} + 1")
    elseif(line MATCHES "^import: ")
      if(import_shown GREATER_EQUAL 60)
        math(EXPR left "${left} + 1")
        continue()
      endif()
      math(EXPR import_shown "${import_shown} + 1")
    else()
      if(geometry_shown GREATER_EQUAL 200)
        math(EXPR left "${left} + 1")
        continue()
      endif()
      math(EXPR geometry_shown "${geometry_shown} + 1")
    endif()
    string(LENGTH "${line}" length)
    if(length GREATER 600)
      string(SUBSTRING "${line}" 0 600 line)
      set(line "${line} ...")
    endif()
    message("f3d designs: ${id} departure: ${line}")
  endforeach()
  if(left GREATER 0)
    message("f3d designs: ${id} departure: ... ${left} more lines")
  endif()
endfunction()
# The extra faces of a row's `deviation trace: yes` (mitcad#5658): the
# items after which the replay's bodies have more faces than their history
# states, by another number than after the item before (at most six, the
# import's departure.rs), each with the faces only the replay or only the
# state has (`<item>: more faces than its history state …` and `<item>:
# more faces: only in the replay: …`), at most 300 lines, each cut at 600
# characters; the first such item named on a line of its own, or one line
# saying no item has more faces. <text> as for departure_trace.
function(surplus_trace id text)
  string(REGEX MATCHALL "\nimport: [^\n:]*: more faces[^\n]*" lines "${text}")
  if(NOT lines)
    message("f3d designs: ${id}: no item's bodies have more faces than its history state")
    return()
  endif()
  set(named FALSE)
  set(shown 0)
  set(left 0)
  foreach(line IN LISTS lines)
    string(STRIP "${line}" line)
    if(NOT named AND line MATCHES "^import: ([^:]*): more faces than its history state")
      set(named TRUE)
      message("f3d designs: ${id}: the first item with more faces than its history state: ${CMAKE_MATCH_1}")
    endif()
    if(shown GREATER_EQUAL 300)
      math(EXPR left "${left} + 1")
      continue()
    endif()
    math(EXPR shown "${shown} + 1")
    string(LENGTH "${line}" length)
    if(length GREATER 600)
      string(SUBSTRING "${line}" 0 600 line)
      set(line "${line} ...")
    endif()
    message("f3d designs: ${id} more faces: ${line}")
  endforeach()
  if(left GREATER 0)
    message("f3d designs: ${id} more faces: ... ${left} more lines")
  endif()
endfunction()
# A design whose check found problems (more than the `from` it started
# with) keeps its run's trace, report and output (mitcad#5233):
# `<WORK>/<id>.failed.trace`, `.failed.json` and `.failed.txt`, replaced
# only by its next failing run. The next check overwrites `<id>.trace`,
# and a design that fails in some checks and passes in others (its
# replay taking another route) needs a failing run's trace beside a
# passing one's to find where it went another way.
function(keep_failed_run id from)
  list(LENGTH problems now)
  if(now LESS_EQUAL from)
    return()
  endif()
  set(kept "")
  foreach(kind IN ITEMS trace json txt)
    # (Only what this run wrote: an import that ended early leaves the
    # report of the design's run before.)
    set(written "")
    if(EXISTS "${WORK}/${id}.${kind}")
      file(TIMESTAMP "${WORK}/${id}.${kind}" written "%s")
    endif()
    if(written AND NOT written LESS started)
      file(COPY_FILE "${WORK}/${id}.${kind}" "${WORK}/${id}.failed.${kind}")
      list(APPEND kept "${id}.failed.${kind}")
    endif()
  endforeach()
  if(kept)
    list(JOIN kept ", " shown)
    message("f3d designs: ${id}: the failing run's files kept in ${WORK}: ${shown}")
  endif()
endfunction()
# Hundredths of a second shown as seconds with two decimals.
function(shown_seconds cs out)
  math(EXPR whole "${cs} / 100")
  math(EXPR fraction "${cs} % 100")
  if(fraction LESS 10)
    set(fraction "0${fraction}")
  endif()
  set(${out} "${whole}.${fraction}" PARENT_SCOPE)
endfunction()
# The modelled threads' time (mitcad#5000): each thread's line of its
# phases (`thread-trace:`, given under the import's trace), summed: in
# all, joining their pieces into whole faces (`whole=`) and checking the
# faces they changed (`check=`), so that the check's own log shows what
# whole faces cost a design without a run of its own. <label> follows the
# id (empty for the design's own run, " probe" for its probe's).
function(thread_times id label trace_path)
  if(NOT EXISTS "${trace_path}")
    return()
  endif()
  file(STRINGS "${trace_path}" thread_lines REGEX "^thread-trace: [^ ]+ faces=[0-9]+ total=")
  list(LENGTH thread_lines thread_count)
  if(thread_count GREATER 0)
    set(thread_total 0)
    set(thread_whole 0)
    set(thread_check 0)
    foreach(line IN LISTS thread_lines)
      foreach(phase IN ITEMS total whole check)
        # (`whole=` is also the note of the pieces and faces, `whole=105->25`:
        # only a time, with its decimals, is summed.)
        if(line MATCHES " ${phase}=([0-9]+\\.[0-9]+)")
          report_hundredths("${CMAKE_MATCH_1}" phase_cs)
          math(EXPR thread_${phase} "${thread_${phase}} + ${phase_cs}")
        endif()
      endforeach()
    endforeach()
    message("f3d designs: ${id}${label}: ${thread_count} threads in ${thread_total} cs, their whole faces "
            "${thread_whole} cs, their checks ${thread_check} cs")
  endif()
endfunction()
# The time lines of a design with a probe (its row's `probe:`, mitcad#5261),
# each under the item in whose part of the trace it stands (`#<place>`, as
# the report counts them; the trace's `item <i + 1>:` starts it): its
# definitions evaluated ahead (seconds on the import's clock and of the
# wall clock), its modelled threads' phases (`thread-trace:`), its face
# copy's steps with their seconds (`face-copy:` lines naming a time) and
# its offsets of faces (mitcad#5946: each way's end, built or failed, with
# its seconds, the kernel offset's end with its longest steps, and the
# steps of the regions the faces enclose), at most 300 lines. The items' names stay out of the lines (mitcad#719); the
# trace's brackets and semicolons are shown as parentheses and commas.
function(item_time_lines id label trace_path)
  if(NOT EXISTS "${trace_path}")
    return()
  endif()
  file(READ "${trace_path}" text)
  string(REPLACE "[" "(" text "\n${text}")
  string(REPLACE "]" ")" text "${text}")
  string(REPLACE ";" "," text "${text}")
  string(REPLACE "\\" "/" text "${text}")
  string(REGEX MATCHALL
         "\n(import: \\([0-9.]+\\) item [0-9]+: |import: \\([0-9.]+\\) [^\n]*: definition [0-9]+ evaluated ahead in |face-copy: [^\n]* in [0-9.]+ s|thread-trace: |offset faces trace: (the offset of the body|the regions the faces enclose|the region the faces sweep) (built in|failed after) |offset faces trace: the regions the faces enclose, step by step: |offset faces trace: the kernel's offset: [^\n]*, its steps by time)[^\n]*"
         lines "${text}")
  set(where "before the first item")
  set(shown 0)
  foreach(line IN LISTS lines)
    string(SUBSTRING "${line}" 1 -1 line)
    if(line MATCHES "^import: \\([0-9.]+\\) item ([0-9]+): ")
      math(EXPR place "${CMAKE_MATCH_1} - 1")
      set(where "#${place}")
      continue()
    endif()
    if(line MATCHES ": definition ([0-9]+) evaluated ahead in ([0-9.]+ s.*)$")
      set(shown_line "definition ${CMAKE_MATCH_1} evaluated ahead in ${CMAKE_MATCH_2}")
    elseif(line MATCHES "^face-copy: (.*)$")
      set(shown_line "face copy: ${CMAKE_MATCH_1}")
    elseif(line MATCHES "^thread-trace: (.*)$")
      set(shown_line "thread: ${CMAKE_MATCH_1}")
    elseif(line MATCHES "^offset faces trace: (.*)$")
      # (mitcad#5946) The kernel's steps without the path every one of
      # them shares, so that its longest steps fit the line.
      string(REPLACE "- > Making offset shape > Connect offset faces by intersection > " "" shown_line
                     "offset: ${CMAKE_MATCH_1}")
    else()
      continue()
    endif()
    if(shown GREATER_EQUAL 300)
      message("f3d designs: ${id} ${label}: more time lines in ${trace_path}")
      break()
    endif()
    string(SUBSTRING "${shown_line}" 0 400 shown_line)
    message("f3d designs: ${id} ${label} ${where}: ${shown_line}")
    math(EXPR shown "${shown} + 1")
  endforeach()
endfunction()
# A row's probe (mitcad#5261): the design imported once more with the row's
# switches, as its own run was (the import's trace, the own-start time),
# its trace, report and output kept as `<id>.probe.trace`, `.probe.json`
# and `.probe.txt`. Nothing it finds is a failure: it prints its time, each
# item whose outcome differs from the own run's or that took half a second
# or more in either run (outcome, seconds, and the probe's note where the
# outcome differs), the threads' line and its time lines
# (item_time_lines). Reads the design's run from the caller: `report`,
# `took`, `own_start`, `path_<id>`, `accepted_env` (the row's accepted
# deviation, mitcad#5907).
function(probe_run id switches)
  string(REPLACE " " ";" switch_list "${switches}")
  string(TIMESTAMP probe_started "%s")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env MITCAD_IMPORT_TRACE=1 MITCAD_DRESSUP_TRACE=1 ${accepted_env} ${switch_list}
            "${CLI}" import-f3d "${path_${id}}" --report "${WORK}/${id}.probe.json" ${own_start}
    OUTPUT_FILE "${WORK}/${id}.probe.txt" ERROR_FILE "${WORK}/${id}.probe.trace" RESULT_VARIABLE probe_status)
  string(TIMESTAMP probe_ended "%s")
  math(EXPR probe_took "${probe_ended} - ${probe_started}")
  if(NOT probe_status EQUAL 0)
    message("f3d designs: ${id} probe (${switches}): import-f3d failed (${probe_status}) after ${probe_took} s "
            "(a probe, not a failure)")
    return()
  endif()
  message("f3d designs: ${id} probe (${switches}): ${probe_took} s in all, the design's own run ${took} s "
          "(a probe, not a failure; its trace ${WORK}/${id}.probe.trace)")
  file(READ "${WORK}/${id}.probe.json" probe_report)
  string(JSON count ERROR_VARIABLE count_missing LENGTH "${probe_report}" designs 0 items)
  string(JSON own_count ERROR_VARIABLE own_missing LENGTH "${report}" designs 0 items)
  if(count_missing OR own_missing OR NOT count EQUAL own_count)
    message("f3d designs: ${id} probe: its items are not those of the own run")
  elseif(count GREATER 0)
    math(EXPR last "${count} - 1")
    foreach(i RANGE ${last})
      string(JSON index GET "${probe_report}" designs 0 items ${i} index)
      string(JSON type GET "${probe_report}" designs 0 items ${i} type)
      string(JSON outcome GET "${probe_report}" designs 0 items ${i} outcome)
      string(JSON own_outcome GET "${report}" designs 0 items ${i} outcome)
      set(probe_cs 0)
      set(own_cs 0)
      string(JSON seconds ERROR_VARIABLE seconds_missing GET "${probe_report}" designs 0 items ${i} seconds)
      if(NOT seconds_missing)
        report_hundredths("${seconds}" probe_cs)
      endif()
      string(JSON seconds ERROR_VARIABLE seconds_missing GET "${report}" designs 0 items ${i} seconds)
      if(NOT seconds_missing)
        report_hundredths("${seconds}" own_cs)
      endif()
      if(outcome STREQUAL own_outcome AND probe_cs LESS 50 AND own_cs LESS 50)
        continue()
      endif()
      shown_seconds(${probe_cs} probe_s)
      shown_seconds(${own_cs} own_s)
      set(note "")
      if(NOT outcome STREQUAL own_outcome)
        string(JSON note ERROR_VARIABLE note_missing GET "${probe_report}" designs 0 items ${i} note)
        if(note_missing)
          set(note "")
        else()
          string(REGEX REPLACE "\n[ \t]*" " " note "${note}")
          string(SUBSTRING "${note}" 0 600 note)
          set(note "; its note: ${note}")
        endif()
      endif()
      message("f3d designs: ${id} probe #${index} ${type}: ${outcome} in ${probe_s} s; own run: ${own_outcome} "
              "in ${own_s} s${note}")
    endforeach()
  endif()
  thread_times("${id}" " probe" "${WORK}/${id}.probe.trace")
  item_time_lines("${id}" "probe" "${WORK}/${id}.probe.trace")
endfunction()
# The report's note of item `i` (place in the report's items) on one line,
# for a problem line (mitcad#5233); empty without one. Semicolons and
# square brackets are shown as commas and parentheses, as the problems'
# list would split a line at a semicolon and join lines at an unbalanced
# bracket; cut at 400 characters.
function(f3d_design_item_note report i out)
  string(JSON note ERROR_VARIABLE missing GET "${report}" designs 0 items ${i} note)
  if(missing)
    set(${out} "" PARENT_SCOPE)
    return()
  endif()
  string(REGEX REPLACE "[\r\n\t ]+" " " note "${note}")
  string(REPLACE ";" "," note "${note}")
  string(REPLACE "[" "(" note "${note}")
  string(REPLACE "]" ")" note "${note}")
  string(REPLACE "\\" "/" note "${note}")
  string(STRIP "${note}" note)
  string(LENGTH "${note}" length)
  if(length GREATER 400)
    string(SUBSTRING "${note}" 0 400 note)
    set(note "${note} ...")
  endif()
  set(${out} "${note}" PARENT_SCOPE)
endfunction()
# The report's `low_memory` (mitcad#80) as a line of the design's output
# (mitcad#5233): where the import first ran low on memory, against which
# limit, and how many items took the file's bodies while it was. A
# definition cut short there makes its item fall back, which the problem
# lines name; this line says why.
function(f3d_design_low_memory_line report id)
  string(JSON memory ERROR_VARIABLE missing GET "${report}" designs 0 low_memory memory)
  if(missing)
    return()
  endif()
  string(JSON item ERROR_VARIABLE item_missing GET "${report}" designs 0 low_memory item)
  string(JSON items ERROR_VARIABLE items_missing GET "${report}" designs 0 low_memory items)
  if(item_missing)
    set(where "before the first item or after the last")
  else()
    set(where "at #${item}")
  endif()
  if(items_missing)
    set(items 0)
  endif()
  string(REPLACE ";" "," memory "${memory}")
  message("f3d designs: ${id}: the import ran low on memory ${where} (${memory}), "
          "${items} items took the file's bodies while it was")
endfunction()
foreach(design IN LISTS designs)
  diagnosis_settle()
  list(LENGTH problems design_problems_from)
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
  set(check_time "")
  if(field_count GREATER 8)
    list(GET fields 8 check_time)
  endif()
  set(face_difference "")
  if(field_count GREATER 9)
    list(GET fields 9 face_difference)
  endif()
  if(face_difference STREQUAL "")
    set(face_difference 0)
  endif()
  set(deviation_least "")
  if(field_count GREATER 11)
    list(GET fields 11 deviation_least)
  endif()
  set(diagnosis "")
  if(field_count GREATER 10)
    list(GET fields 10 diagnosis)
  endif()
  if(diagnosis STREQUAL "yes")
    list(LENGTH problems diagnosis_from)
    message("f3d designs: ${id} is diagnosed: what its check finds is printed, not failed (its row's diagnosis)")
  endif()
  set(diagnosed_items "")
  # (The first item the row names parametric that is not, mitcad#5233.)
  set(first_off_item "")
  string(REPLACE "," ";" parametric "${parametric}")
  string(REPLACE "," ";" inferred "${inferred}")
  string(REPLACE "," ";" retried "${retried}")
  # The items the row names `fallback:` (mitcad#5689): known to fall back.
  set(fallback_items "")
  foreach(entry IN LISTS fallback_rows)
    if(entry MATCHES "^([^:]+):(.*)$" AND CMAKE_MATCH_1 STREQUAL id)
      string(REPLACE "," ";" fallback_items "${CMAKE_MATCH_2}")
    endif()
  endforeach()
  # Those of them broken in the design itself (mitcad#5112).
  set(broken_items "")
  foreach(entry IN LISTS broken_rows)
    if(entry MATCHES "^([^:]+):(.*)$" AND CMAKE_MATCH_1 STREQUAL id)
      string(REPLACE "," ";" broken_items "${CMAKE_MATCH_2}")
    endif()
  endforeach()
  list(FIND found_ids "${id}" at)
  if(at EQUAL -1)
    if(NOT DEFINED DESIGN)
      message("f3d designs: ${id} not found, not checked (its row's file size: ${size_${id}} bytes)")
    endif()
    continue()
  endif()
  set(own_start "")
  if(DEFINED SLOWER)
    # (Without the time scale the import applies itself, mitcad#2683.)
    set(own_start_slower "${SLOWER}")
    if(time_scale MATCHES "^([1-9][0-9]?|100)$" AND SLOWER MATCHES "^[1-9][0-9]*$")
      math(EXPR own_start_slower "${SLOWER} / ${time_scale}")
      if(own_start_slower LESS 1)
        set(own_start_slower 1)
      endif()
    endif()
    set(own_start --own-start-time-scale "${own_start_slower}")
  endif()
  # A row that gives a `surface deviation:` wants every stored body
  # measured: also those of over 300 faces, by their points (mitcad#5240).
  set(every_body "")
  if(NOT deviation STREQUAL "")
    set(every_body MITCAD_IMPORT_EVERY_BODY=1)
  endif()
  # A row's `accepted deviation:` (mitcad#5907): the one stored body's known
  # deviation, measured by its points alone up to it (no booleans, no
  # trace's cut). Its probe run gets it too (probe_run).
  set(accepted_env "")
  foreach(entry IN LISTS accepted_rows)
    if(entry MATCHES "^([^:]+):(.*)$" AND CMAKE_MATCH_1 STREQUAL id)
      set(accepted_env "MITCAD_IMPORT_ACCEPTED_DEVIATION=${CMAKE_MATCH_2}")
    endif()
  endforeach()
  # The items whose results the replay must carry on (the row's `carried:`,
  # mitcad#5252): the design is saved for their check.
  set(carried "")
  set(save_args "")
  foreach(entry IN LISTS carried_rows)
    if(entry MATCHES "^([^:]+):(.*)$" AND CMAKE_MATCH_1 STREQUAL id)
      set(carried "${CMAKE_MATCH_2}")
      set(save_args --save "${WORK}/${id}.mitcad")
      # (Not an earlier run's.)
      file(REMOVE "${WORK}/${id}.mitcad")
    endif()
  endforeach()
  # A row's `check saved: yes`: the design is saved for its check script.
  if(id IN_LIST script_saved_rows AND NOT save_args)
    set(save_args --save "${WORK}/${id}.mitcad")
    file(REMOVE "${WORK}/${id}.mitcad")
  endif()
  # A row's `deviation trace: yes` (mitcad#4868): each modelling item's
  # bodies against its history state, printed below.
  set(trace_env "")
  list(FIND deviation_trace "${id}" traced)
  if(traced GREATER -1)
    set(trace_env MITCAD_IMPORT_TRACE_DEVIATION=1)
  endif()
  # A diagnosed row (mitcad#5112): the first misses of each item traced
  # (MITCAD_IMPORT_TRACE_MISS), where the faces a definition made lie off
  # the item's history state and where the file's own new faces lie, so that
  # an item whose every definition misses shows in its own part of the trace
  # which way and how far the file's result goes.
  if(diagnosis STREQUAL "yes")
    list(APPEND trace_env MITCAD_IMPORT_TRACE_MISS=1)
  endif()
  # A row's `departure fails: <items>` (mitcad#5353): those items' bodies
  # written while the import runs, kept when the departure fails the test.
  set(departure_items "")
  foreach(entry IN LISTS departure_fails)
    if(entry MATCHES "^([^:]+):(.*)$" AND CMAKE_MATCH_1 STREQUAL id)
      set(departure_items "${CMAKE_MATCH_2}")
    endif()
  endforeach()
  if(NOT departure_items STREQUAL "")
    # (Not an earlier run's bodies.)
    file(REMOVE_RECURSE "${WORK}/${id}.dump")
    file(MAKE_DIRECTORY "${WORK}/${id}.dump")
    list(APPEND trace_env "MITCAD_IMPORT_DUMP=${WORK}/${id}.dump" "MITCAD_IMPORT_DUMP_ITEMS=${departure_items}")
  endif()
  # A row's `check script:` (mitcad#6053): more checks of this one run, and
  # the traces they read.
  set(check_script "")
  foreach(entry IN LISTS script_rows)
    if(entry MATCHES "^([^:]+):(.*)$" AND CMAKE_MATCH_1 STREQUAL id)
      set(check_script "${CMAKE_MATCH_2}")
    endif()
  endforeach()
  foreach(entry IN LISTS script_trace_rows)
    if(entry MATCHES "^([^:]+):(.*)$" AND CMAKE_MATCH_1 STREQUAL id)
      string(REPLACE " " ";" script_traces "${CMAKE_MATCH_2}")
      list(APPEND trace_env ${script_traces})
    endif()
  endforeach()
  string(TIMESTAMP started "%s")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env MITCAD_IMPORT_TRACE=1 MITCAD_DRESSUP_TRACE=1
            MITCAD_TRACE_FILLET_SEAM_FORMS=1 ${every_body} ${accepted_env} ${trace_env}
            "${CLI}" import-f3d "${path_${id}}" --report "${WORK}/${id}.json" ${own_start} ${save_args}
    OUTPUT_FILE "${WORK}/${id}.txt" ERROR_FILE "${WORK}/${id}.trace" RESULT_VARIABLE status)
  string(TIMESTAMP ended "%s")
  # The rounding pieces past a seam in two forms (mitcad#5859, the header):
  # a note, not a failure.
  if(EXISTS "${WORK}/${id}.trace")
    file(STRINGS "${WORK}/${id}.trace" seam_form_lines
         REGEX "^fillet walk: the piece past a seam has the quasi-angular sections")
    list(LENGTH seam_form_lines seam_form_count)
    if(seam_form_count GREATER 0)
      message("f3d designs: ${id}: ${seam_form_count} rounding pieces past a seam have the quasi-angular "
              "sections after a piece with the rational ones (two forms across the seam, mitcad#5859)")
    endif()
  endif()
  if(traced GREATER -1 AND EXISTS "${WORK}/${id}.trace")
    # Each line's brackets (the points) are balanced, so the lines stay
    # apart as a list.
    file(STRINGS "${WORK}/${id}.trace" deviation_lines REGEX "^import: .*: against its history state")
    foreach(line IN LISTS deviation_lines)
      message("f3d designs: ${id}: ${line}")
    endforeach()
  endif()
  math(EXPR took "${ended} - ${started}")
  if(limit AND took GREATER limit)
    list(APPEND problems "${id}: the import took ${took} s, more than its limit of ${limit} s")
  endif()
  if(NOT status EQUAL 0)
    list(APPEND problems "${id}: import-f3d failed (${status})")
    keep_failed_run("${id}" ${design_problems_from})
    continue()
  endif()
  file(READ "${WORK}/${id}.json" report)
  string(JSON count LENGTH "${report}" designs 0 items)
  math(EXPR last "${count} - 1")
  set(fell "")
  # (The row's fallback items that fell back, mitcad#5689.)
  set(fallen "")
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
      # With the report's note on why (mitcad#5233): a design whose item
      # falls back in some checks only says in each failing check's log
      # what went another way, not only in the run's kept files.
      f3d_design_item_note("${report}" ${i} item_note)
      if(item_note STREQUAL "")
        list(APPEND problems "${id}: ${name} ${outcome}, not parametric")
      else()
        list(APPEND problems "${id}: ${name} ${outcome}, not parametric (${item_note})")
      endif()
      if(first_off_item STREQUAL "")
        set(first_off_item "${index}")
      endif()
    endif()
    list(FIND fallback_items "${name}" may_fall)
    if(may_fall EQUAL -1)
      list(FIND fallback_items "#${index}" may_fall)
    endif()
    if(outcome STREQUAL "fallback" AND NOT type STREQUAL "BaseFeature")
      # Named by its place on the timeline, `#<i>`: a name a user gave the
      # item stays out of the test's lines. (One the row names `fallback:`
      # may, mitcad#5689.)
      if(may_fall GREATER -1)
        list(APPEND fallen "#${index}")
        # An item the row names broken in the design says so in its note.
        list(FIND broken_items "${name}" broken_at)
        if(broken_at EQUAL -1)
          list(FIND broken_items "#${index}" broken_at)
        endif()
        if(broken_at GREATER -1)
          f3d_design_item_note("${report}" ${i} item_note)
          f3d_design_broken_note(says_broken "${item_note}")
          if(says_broken)
            message("f3d designs: ${id}: #${index} ${type} is broken in the design itself, as its row says")
          else()
            list(APPEND problems "${id}: #${index} ${type} falls back, but its note does not say that it is broken in the design, as its row does (${item_note})")
          endif()
        endif()
      else()
        list(APPEND fell "#${index}")
      endif()
    endif()
    # One of them that comes in parametric is a note, its retry and inputs
    # not held to the row's `retried:` and `inferred:` until it is moved to
    # `parametric:` (where they are).
    if(may_fall GREATER -1 AND outcome STREQUAL "parametric")
      if(provenance_missing)
        set(shown_inputs "not given")
      else()
        set(shown_inputs "${provenance}")
      endif()
      if(retry_missing)
        set(shown_retry "no retry")
      else()
        set(shown_retry "after a retry on the file's exact state")
      endif()
      message("f3d designs: ${id}: #${index} ${type} came in parametric (inputs ${shown_inputs}, ${shown_retry}), "
              "which its row names fallback: move it to the row's parametric (a note, not a failure)")
    endif()
    list(FIND retried "${name}" may_retry)
    if(may_retry EQUAL -1)
      list(FIND retried "#${index}" may_retry)
    endif()
    if(outcome STREQUAL "parametric" AND NOT retry_missing AND may_retry EQUAL -1 AND may_fall EQUAL -1)
      list(APPEND problems "${id}: ${name} is parametric after a retry on the file's exact state")
    endif()
    list(FIND inferred "${name}" may_infer)
    if(may_infer EQUAL -1)
      list(FIND inferred "#${index}" may_infer)
    endif()
    if(outcome STREQUAL "parametric" AND NOT provenance_missing AND NOT provenance STREQUAL "read"
       AND may_infer EQUAL -1 AND may_fall EQUAL -1)
      list(APPEND problems "${id}: ${name}'s inputs ${provenance}, not read")
    endif()
    # A diagnosed design's items that are not parametric, or whose inputs
    # were not read (mitcad#5112): outcome, inputs, note, deviation and
    # retry from the report; the trace lines of those that fall back or are
    # partial follow below.
    if(diagnosis STREQUAL "yes"
       AND (NOT outcome STREQUAL "parametric" OR (NOT provenance_missing AND NOT provenance STREQUAL "read")))
      if(provenance_missing)
        set(provenance "not given")
      endif()
      string(JSON note ERROR_VARIABLE note_missing GET "${report}" designs 0 items ${i} note)
      if(note_missing)
        set(note "none")
      endif()
      message("f3d designs: diagnosis ${id} #${index} ${type}: ${outcome}, inputs ${provenance}; note: ${note}")
      foreach(report_key IN ITEMS deviation accepted_deviation exact_retry geometric_check geometric_deviation
                                  change_difference verified)
        string(JSON value ERROR_VARIABLE value_missing GET "${report}" designs 0 items ${i} ${report_key})
        if(NOT value_missing)
          # On one line: the JSON comes indented over many lines, of which
          # a log of the check's own lines kept only the first.
          string(REGEX REPLACE "\n[ \t]*" " " value "${value}")
          string(LENGTH "${value}" value_length)
          if(value_length GREATER 3000)
            string(SUBSTRING "${value}" 0 3000 value)
            set(value "${value} ...")
          endif()
          message("f3d designs: diagnosis ${id} #${index} ${report_key}: ${value}")
        endif()
      endforeach()
      # (And a skipped item that has something to build: a construction
      # plane whose geometry was not decoded.)
      if(outcome STREQUAL "fallback" OR outcome STREQUAL "partial"
         OR (outcome STREQUAL "skipped" AND NOT note MATCHES "^no geometry"))
        list(APPEND diagnosed_items "${index}")
      endif()
    endif()
  endforeach()
  f3d_design_low_memory_line("${report}" "${id}")
  # The row's carried items (mitcad#5252): verified, and no base feature of
  # their component after them before the next item's feature.
  if(NOT carried STREQUAL "")
    f3d_design_carried_checks("${report}" "${WORK}/${id}.mitcad" "${id}" "${carried}")
    list(APPEND problems ${f3d_carried_problems})
    foreach(note IN LISTS f3d_carried_notes)
      message("f3d designs: ${note}")
    endforeach()
  endif()
  # The row's own check script on this run (mitcad#6053).
  if(NOT check_script STREQUAL "")
    f3d_design_check_script("${id}" "${check_script}" "${WORK}")
    message("f3d designs: ${id}: ${check_script}:\n${f3d_script_out}")
    if(NOT f3d_script_problem STREQUAL "")
      list(APPEND problems "${f3d_script_problem}")
    endif()
  endif()
  # Fully parametric (mitcad#2739): a design whose items fall back goes to
  # the lab queue.
  if(fell)
    string(REPLACE ";" ", " shown "${fell}")
    list(APPEND problems "${id}: items fall back (not in the lab queue): ${shown}")
  endif()
  # Nor do the stored bodies replace the replay's at its end where they
  # differ (mitcad#3318): the final bodies then match the file's because
  # they are its own, and the design is not replayed. (The row's fallback
  # items, mitcad#5689, may replace it, as their stored bodies come in: by
  # them alone, no stored body brought in at the end.)
  string(JSON replay_result ERROR_VARIABLE replay_missing GET "${report}" designs 0 replay_result)
  f3d_design_replaced_by_fallbacks("${report}" "${fallen}")
  if(NOT replay_missing AND replay_result STREQUAL "replaced" AND NOT fell AND NOT f3d_replaced_by_fallbacks)
    string(JSON replay_message GET "${report}" designs 0 replay_message)
    if(fallen)
      list(APPEND problems "${id}: the stored bodies replace the replay's beyond the row's fallback items: ${replay_message}")
    else()
      list(APPEND problems "${id}: the stored bodies replace the replay's (not in the lab queue): ${replay_message}")
    endif()
  endif()
  # Where the row says so (`replay matches: yes`, mitcad#4313), the replay's
  # own final bodies match the stored ones, face counts included: not only
  # within the volume tolerance. (Past the row's fallback items, where
  # those alone replaced it, mitcad#5689.)
  if(replay_matches STREQUAL "yes" AND NOT replay_result STREQUAL "matching" AND NOT f3d_replaced_by_fallbacks)
    string(JSON first_warning ERROR_VARIABLE warning_missing GET "${report}" designs 0 warnings 0)
    if(warning_missing)
      string(JSON first_warning ERROR_VARIABLE warning_missing GET "${report}" designs 0 replay_message)
      if(warning_missing)
        set(first_warning "the report says no more")
      endif()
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
  # `face difference:` (0 without it; mitcad#4794); where the row gives a
  # `surface deviation at least:`, every stored body measured completely
  # and the largest distance reaching it (mitcad#4992).
  f3d_design_body_checks("${report}" "${id}" "${deviation}" "${face_difference}" "${deviation_least}")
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
    keep_failed_run("${id}" ${design_problems_from})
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
  # Where the row asks for it (`body trace:`, mitcad#5255): where the final
  # bodies differ, each body's measures and the trace's lines telling where
  # it leaves its history state.
  list(FIND body_traced "${id}" traced)
  if(traced GREATER -1)
    f3d_design_body_trace("${report}" "${trace_text}" "${id}")
    foreach(line IN LISTS f3d_body_trace_lines)
      message("f3d designs: body trace ${line}")
    endforeach()
  endif()
  # Where the row traces each item's bodies (`deviation trace: yes`,
  # mitcad#5202): the first item off its history state, with its own part
  # of the trace, so that the bundle check's log names what that item's
  # geometry did there.
  list(FIND deviation_trace "${id}" deviation_traced)
  if(deviation_traced GREATER -1)
    string(REPLACE "[" "(" departure_text "\n${trace_text}")
    string(REPLACE "]" ")" departure_text "${departure_text}")
    string(REPLACE ";" "," departure_text "${departure_text}")
    string(REPLACE "\\" "/" departure_text "${departure_text}")
    departure_trace("${id}" "${departure_text}")
    # (And the items that leave the bodies with more faces than their
    # states, mitcad#5658.)
    surplus_trace("${id}" "${departure_text}")
    # A row's `departure fails` (mitcad#5353): the departure is a failure,
    # and the bodies dumped for it are kept beside the failing run's trace.
    if(NOT departure_items STREQUAL "" AND NOT departure_first STREQUAL "")
      string(LENGTH "${departure_first}" departure_length)
      if(departure_length GREATER 600)
        string(SUBSTRING "${departure_first}" 0 600 departure_first)
        set(departure_first "${departure_first} ...")
      endif()
      list(APPEND problems "${id}: an item lies more than 0.01 mm off its history state (the row's \"departure fails\"; its lines above): ${departure_first}")
      file(REMOVE_RECURSE "${WORK}/${id}.failed.dump")
      file(GLOB dumped LIST_DIRECTORIES false "${WORK}/${id}.dump/*")
      list(SORT dumped)
      if(dumped)
        file(MAKE_DIRECTORY "${WORK}/${id}.failed.dump")
        file(COPY ${dumped} DESTINATION "${WORK}/${id}.failed.dump")
        foreach(f IN LISTS dumped)
          get_filename_component(f_name "${f}" NAME)
          file(SIZE "${f}" f_size)
          message("f3d designs: ${id} departure: body dumped: ${WORK}/${id}.failed.dump/${f_name} (${f_size} bytes)")
        endforeach()
      else()
        message("f3d designs: ${id} departure: no bodies dumped of ${departure_items} (an item not checked against its state, or another name)")
      endif()
    endif()
  endif()
  # A diagnosed design (mitcad#5112): how its replay ended, and the trace
  # lines of the items that fall back or are partial.
  if(diagnosis STREQUAL "yes")
    string(JSON replay_message ERROR_VARIABLE replay_message_missing GET "${report}" designs 0 replay_message)
    if(replay_message_missing)
      set(replay_message "none")
    endif()
    message("f3d designs: diagnosis ${id}: replay ${replay_result}: ${replay_message}")
    if(diagnosed_items)
      string(REPLACE "[" "(" shown_trace "\n${trace_text}")
      string(REPLACE "]" ")" shown_trace "${shown_trace}")
      string(REPLACE ";" "," shown_trace "${shown_trace}")
      string(REPLACE "\\" "/" shown_trace "${shown_trace}")
      foreach(index IN LISTS diagnosed_items)
        diagnosis_trace("${id}" "${index}" "${shown_trace}")
      endforeach()
    endif()
  elseif(NOT first_off_item STREQUAL "")
    # The first item the row names parametric that is not (mitcad#5233):
    # its trace lines as a diagnosed item's, so that a design that falls
    # back in some checks only shows in the failing check's log itself
    # where its replay went another way (the items after it may only
    # follow from it), to set beside a passing run's `<id>.trace`.
    message("f3d designs: ${id}: the trace of #${first_off_item}, the first item named parametric that is not:")
    string(REPLACE "[" "(" shown_trace "\n${trace_text}")
    string(REPLACE "]" ")" shown_trace "${shown_trace}")
    string(REPLACE ";" "," shown_trace "${shown_trace}")
    string(REPLACE "\\" "/" shown_trace "${shown_trace}")
    set(trace_label "first item off")
    diagnosis_trace("${id}" "${first_off_item}" "${shown_trace}")
    unset(trace_label)
  endif()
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
  # The time after the replay (mitcad#5256): the comparison of the final
  # bodies and the trace's cuts. Every cut that stopped or failed is told in
  # words (else a failure); a time over the row's `after the replay:`
  # (SLOWER times it under a time scale) is a note saying where the time
  # went, not a failure: the comparison's and the cuts' deadlines stretch
  # with the machine's load on the wall clock.
  set(after_limit "")
  foreach(entry IN LISTS after_replay_limits)
    if(entry MATCHES "^${id}:([0-9]+)$")
      set(after_limit "${CMAKE_MATCH_1}")
      if(DEFINED SLOWER)
        math(EXPR after_limit "${after_limit} * ${SLOWER}")
      endif()
    endif()
  endforeach()
  f3d_design_after_replay("${WORK}/${id}.trace" "${id}" "${after_limit}")
  if(NOT after_limit STREQUAL "")
    list(APPEND problems ${f3d_after_replay_problems})
    foreach(note IN LISTS f3d_after_replay_notes)
      message("f3d designs: ${note}")
    endforeach()
  endif()
  message("f3d designs: ${id}: ${took} s in all, reading ${reading} s, replay ${replay} s, appearances "
          "${applying} cs; slowest items: ${slowest}; falling back: ${fell}")
  # (Its own line after the time line, for every design whose trace
  # compares the final bodies.)
  if(NOT f3d_after_replay STREQUAL "")
    message("f3d designs: ${id}: ${f3d_after_replay_shown}")
  endif()
  # A design over twice its known-good time is named (mitcad#4837): its
  # part's TIMEOUT comes from the check times, so a part that runs into it
  # names the designs that slowed. Not a failure, and the row's check time
  # stays (it is never raised to fit a slowed design). On a slower machine
  # twice its check time times the time scale (mitcad#2683): a design on
  # that machine's pace is not named.
  if(check_time MATCHES "^[1-9][0-9]*$")
    math(EXPR twice_known "2 * ${check_time} * ${check_time_scale}")
    if(took GREATER twice_known)
      check_time_text(budget "${check_time}")
      message("f3d designs: ${id}: slowed: ${took} s, more than twice its check time of ${budget}")
    endif()
  endif()
  thread_times("${id}" "" "${WORK}/${id}.trace")
  # The row's probe (mitcad#5261): both runs' times item by item, then the
  # import again with the row's switches, as a diagnosis.
  set(probe "")
  foreach(entry IN LISTS probe_rows)
    if(entry MATCHES "^([^:]+):(.*)$" AND CMAKE_MATCH_1 STREQUAL id)
      set(probe "${CMAKE_MATCH_2}")
    endif()
  endforeach()
  if(NOT probe STREQUAL "")
    item_time_lines("${id}" "own run" "${WORK}/${id}.trace")
    probe_run("${id}" "${probe}")
  endif()
  if(beside GREATER replay_cs)
    list(APPEND problems "${id}: reading (${reading} s) and the appearances (${applying} cs) took longer than the replay (${replay} s)")
  endif()
  keep_failed_run("${id}" ${design_problems_from})
endforeach()
diagnosis_settle()
fail_on_problems()
