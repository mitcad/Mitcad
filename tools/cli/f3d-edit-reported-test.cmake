# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Edits of an imported .f3d design recompute (mitcad#1904, GitHub #371) on
# a reported design (never committed): its archive in `github-371/` under
# MITCAD_MITCAD_REPORTED, found by its content id (the first 8 hex digits
# of its SHA-256), the design in it by its own, unpacked into WORK.
# Imported with mitcad-cli import-f3d: the cut that starts on a
# construction plane (timeline item 35) must come in parametric and
# verified against the file's history. Then mitcad-cli run with
# f3d_edit_reported.json edits the tower's height and two other
# dimensions: every feature after them recomputes and the tower's top
# moves; then Fillet1's rounding of 3 along the fin's foot and of 0.5
# along its top's edges, each added alone before the fillet, build
# (mitcad#1926). The whole of Fillet1 (timeline item 37) builds too, its
# legs' feet rounded before their tops where both end at one vertex
# (FootCorners in geometry/src/dressup.cpp, mitcad#1987), and comes in
# parametric and verified against the file's result, so that it
# recomputes on the edited tower. Chamfer3 (timeline item 38) builds on
# Fillet1's result (OCCT port
# patch 1730) and comes in parametric and verified, so that the final
# body's tower height follows the edit. After the support's height edit
# (d49 = 6 mm) Fillet1 builds too, its legs' feet rounded on the result of
# their tops' rounding (OCCT port patch 1780, mitcad#1987), and Chamfer3
# after it. The import runs with its trace (import.trace in WORK): where an
# item does not come in as expected, the failure names the replay's reason
# (its definitions' times, whether they gave way at their share or were cut
# short, or a definition's own error, mitcad#4880). The import and the edits
# run with the timing traces of slow-steps.cmake (mitcad#4965): each run
# prints how long both took, the import's items of 1 s or more on its clock
# and the slow definitions, features and fillet tries (the edits' in
# steps.log in WORK). Fillet1's kernel builds of 5 s or more are written
# for the OCCT lab into WORK/dump (the import) and WORK/dump-edits (the
# edits) with MITCAD_DRESSUP_DUMP_BUILDS, their lines printed (mitcad#5461).
# Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P f3d-edit-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "f3d-edit-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "671857f7") # the reporter's archive
set(design_id "4852c1b2") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "f3d edit reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-371/*.zip")
set(archive "")
foreach(candidate IN LISTS archives)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL archive_id)
    set(archive "${candidate}")
    break()
  endif()
endforeach()
if(archive STREQUAL "")
  message(STATUS "f3d edit reported: skipped (no archive ${archive_id} in ${reported}/github-371)")
  return()
endif()

# Unpacked into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/unpacked")
file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/unpacked/*.f3d")
set(design "")
foreach(candidate IN LISTS designs)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL design_id)
    set(design "${candidate}")
    break()
  endif()
endforeach()
if(design STREQUAL "")
  message(FATAL_ERROR "the archive ${archive_id} holds no design ${design_id}")
endif()

# With the import's trace (MITCAD_IMPORT_TRACE) in a file beside the design,
# so that a failure of an item names the replay's reason (mitcad#4880):
# whether its definitions gave way at their share or were cut short, how long
# each took and when the item fell back (the item's time), or a definition's
# own error. With the timing traces of slow-steps.cmake too (mitcad#4965):
# every run, the bundle checks' included, prints how long the import and the
# edits took, the items of 1 s or more on the import's clock (Fillet1's
# against its 60 s), their slow definitions and the fillets' and chamfers'
# slow tries (which step of Fillet1's definition takes its time), without a
# run of its own to measure them.
include("${CMAKE_CURRENT_LIST_DIR}/slow-steps.cmake")
set(trace_file "${WORK}/import.trace")
mitcad_slow_steps_env(traced IMPORT)
# Fillet1's (F35) kernel builds of 5 s or more written for DRAW into
# WORK/dump as they were given to the kernel (MITCAD_DRESSUP_DUMP_BUILDS,
# mitcad#5461): its 48- and 56-edge build of 15-19 s, to time and profile
# that build alone in the OCCT lab. Builds under 5 s are not written (the
# outermost fillet's input is, one body each time Fillet1 is evaluated), so
# the import takes about as long as before. The dump lines are printed.
file(MAKE_DIRECTORY "${WORK}/dump")
list(APPEND traced "MITCAD_DRESSUP_DUMP=${WORK}/dump" MITCAD_DRESSUP_DUMP_ONLY=F35 MITCAD_DRESSUP_DUMP_BUILDS=5)
string(TIMESTAMP began "%s" UTC)
execute_process(COMMAND ${traced} "${CLI}" import-f3d "${design}" --save "${WORK}/imported.mitcad"
                        --report "${WORK}/report.json"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_FILE "${trace_file}")
string(TIMESTAMP ended "%s" UTC)
math(EXPR import_wall "${ended} - ${began}")
if(NOT status EQUAL 0)
  # (The end of its standard error: the trace before it is long.)
  file(SIZE "${trace_file}" size)
  math(EXPR offset "${size} - 4000")
  if(offset LESS 0)
    set(offset 0)
  endif()
  file(READ "${trace_file}" err OFFSET ${offset})
  message(FATAL_ERROR "mitcad-cli import-f3d failed (${status}):\n${out}${err}")
endif()
# Where the import's time went (mitcad#4965): its items of 1 s or more on
# the import's clock, which leaves the machine's load out (an item has 60 s
# of it), and their slow definitions and tries.
message(STATUS "f3d edit reported: imported in ${import_wall} s of the wall clock")
if(EXISTS "${WORK}/report.json")
  file(READ "${WORK}/report.json" report)
  mitcad_slow_items("f3d edit reported: import" "${report}")
endif()
mitcad_slow_steps("f3d edit reported: import" "${trace_file}")
# Fillet1's slow kernel builds written for the OCCT lab (mitcad#5461).
file(STRINGS "${trace_file}" dumped REGEX "^dressup-dump: fillet F35: a kernel build")
foreach(line IN LISTS dumped)
  message(STATUS "f3d edit reported: ${line}")
endforeach()
# The replay's reason for an item (`name`) from the trace: its lines that say
# a definition gave way or was cut short, how long it took, or that the item
# fell back, each cut to 240 characters, the last 16.
function(replay_reason name result)
  file(STRINGS "${trace_file}" lines
       REGEX "import: .*${name}: .*(gives way|cut short|time was over|did not stop|: fallback in |evaluated ahead in |evaluated in )")
  list(LENGTH lines count)
  if(count GREATER 16)
    math(EXPR first "${count} - 16")
    list(SUBLIST lines ${first} 16 lines)
  endif()
  set(text "")
  foreach(line IN LISTS lines)
    string(SUBSTRING "${line}" 0 240 line)
    string(APPEND text "\n  ${line}")
  endforeach()
  if(text STREQUAL "")
    set(text "\n  (no line of the trace names it)")
  endif()
  set(${result} "the replay's reason (${trace_file}):${text}" PARENT_SCOPE)
endfunction()
string(REGEX MATCH "\n +35 [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES " parametric +-> F33 [^\n]*\\(verified\\)")
  message(FATAL_ERROR "the cut that starts on a construction plane did not come in parametric: ${row}")
endif()
message(STATUS "ok   ${row}")
# Fillet1 builds its rounding of all its sets (OCCT port patches up to
# 1729), the file's result (its legs' foot corners, mitcad#1987).
string(REGEX MATCH "\n +37 [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES " parametric +-> F35 [^\n]*\\(verified\\)")
  # The replay's lines about Fillet1: its definitions' times, whether they
  # gave way or were cut short (mitcad#3818, mitcad#4880).
  replay_reason("Fillet1" reason)
  message(FATAL_ERROR "Fillet1 did not come in parametric and verified: ${row}\n${reason}")
endif()
message(STATUS "ok   ${row}")
# Chamfer3 builds on the kernel's Fillet1 result (OCCT port patch 1730).
string(REGEX MATCH "\n +38 [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES " parametric +-> F36 [^\n]*\\(verified\\)")
  message(FATAL_ERROR "Chamfer3 did not come in parametric and verified: ${row}")
endif()
message(STATUS "ok   ${row}")

# (Each feature's and dressup try's time of the edits in steps.log, the slow
# ones printed: slow-steps.cmake, mitcad#4965.)
mitcad_slow_steps_env(traced)
# (Fillet1's slow kernel builds of the edits, its 56-edge one, in
# WORK/dump-edits, as for the import above, mitcad#5461.)
file(MAKE_DIRECTORY "${WORK}/dump-edits")
list(APPEND traced "MITCAD_DRESSUP_DUMP=${WORK}/dump-edits" MITCAD_DRESSUP_DUMP_ONLY=F35 MITCAD_DRESSUP_DUMP_BUILDS=5)
string(TIMESTAMP began "%s" UTC)
execute_process(COMMAND ${traced} "${CLI}" run "${SCRIPTS}/f3d_edit_reported.json" --open "${WORK}/imported.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
string(TIMESTAMP ended "%s" UTC)
math(EXPR run_wall "${ended} - ${began}")
file(WRITE "${WORK}/steps.log" "${err}")
if(NOT status EQUAL 0)
  mitcad_log_tail(tail "${err}")
  message(FATAL_ERROR "f3d_edit_reported failed (${status}):\n${out}${tail}\n(whole log: ${WORK}/steps.log)")
endif()
message(STATUS "f3d edit reported: the edits opened, recomputed and checked in ${run_wall} s of the wall clock")
mitcad_slow_steps("f3d edit reported: edits" "${WORK}/steps.log")
file(STRINGS "${WORK}/steps.log" dumped REGEX "^dressup-dump: fillet F35: a kernel build")
foreach(line IN LISTS dumped)
  message(STATUS "f3d edit reported: edits: ${line}")
endforeach()
message(STATUS "ok   the edits of the tower's height and two other dimensions recompute every feature after them, Fillet1 and Chamfer3 too (also after the support's height edit), and the final tower height follows")
message(STATUS "ok   the fillet's rounding of 3 along the fin's foot and of 0.5 along its top's edges build")
