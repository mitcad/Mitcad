# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The weighted rounding of the valleys where three tubes meet at a node
# (mitcad#5074): a design of MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS (never
# committed), found by its content id (the first 8 hex digits of its
# SHA-256). Its suppressed Fillet1 (item 37, feature F38) rounds four
# edges, valleys where tubes meet at a node narrower than its radius, with
# a tangency weight. In bundle-dev-1005 it came in skipped: the weighted
# fillet's first try took 147 s, its construction through the node refused
# it ("a valley's fill is 4 solids, not one"), the retry on the bodies
# without the suppressed items took 110 s more and refused the same way.
#
# The design is imported up to the item (--last-item 37, without the final
# bodies' comparison: --no-compare), and the test checks that Fillet1 comes
# in parametric, suppressed in the file, with its definition. While it
# fails it prints what tells where the fill splits and where the time goes
# (none of these changes a result, docs/development.md):
#
# - every "tube node:" line of the construction through the nodes
#   (MITCAD_DRESSUP_TRACE): each valley's radius, weight and ends, the
#   solids (volume, box) of the rods' rounding, of its conic re-cut, of a
#   fill in pieces and of a fill the third tubes cut, and the step that
#   refuses;
# - the rounding's tries with their seconds and the kernel's errors
#   (MITCAD_DRESSUP_TRIES) and its other trace lines;
# - the item's times (MITCAD_IMPORT_TRACE, MITCAD_LOG_TIMING);
# - dump/ has the rounding's input body and the kernel builds of 5 s or
#   more (MITCAD_DRESSUP_DUMP, MITCAD_DRESSUP_DUMP_ONLY=F38,
#   MITCAD_DRESSUP_DUMP_BUILDS=5), steps.log the import's standard error,
#   report.txt its report.
#
# Skipped when the design is not there.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<dir> -P f3d-tube-node-rounding-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "f3d-tube-node-rounding-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(design_id "9c3751cd")
set(bytes 399677)
set(label "f3d tube node rounding")
set(item 37)
set(feature "F38")

# The design under the folders of MITCAD_F3D_BACKUP and MITCAD_F3D_CORPUS
# (each one folder or several separated by ':' or ';').
set(design "")
string(REPLACE ";" ":" folders "$ENV{MITCAD_F3D_BACKUP}:$ENV{MITCAD_F3D_CORPUS}")
string(REPLACE ":" ";" folders "${folders}")
foreach(folder IN LISTS folders)
  if(NOT IS_DIRECTORY "${folder}" OR NOT design STREQUAL "")
    continue()
  endif()
  file(GLOB_RECURSE files LIST_DIRECTORIES false "${folder}/*.f3d")
  list(SORT files)
  foreach(f IN LISTS files)
    # (A name with a ';' is split by the list and a broken link has no
    # file: such entries are passed over.)
    if(NOT EXISTS "${f}" OR IS_DIRECTORY "${f}")
      continue()
    endif()
    file(SIZE "${f}" size)
    # (Only files of the design's size are hashed.)
    if(NOT size EQUAL bytes)
      continue()
    endif()
    file(SHA256 "${f}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    if(id STREQUAL design_id)
      set(design "${f}")
      break()
    endif()
  endforeach()
endforeach()
if(design STREQUAL "")
  message("${label}: skipped (no design ${design_id} in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS)")
  return()
endif()

# (The files of an earlier run are overwritten; the dumps carry the run's
# stamp in their names.)
file(MAKE_DIRECTORY "${WORK}/dump")
execute_process(
  COMMAND "${CMAKE_COMMAND}" -E env "MITCAD_DRESSUP_DUMP=${WORK}/dump" "MITCAD_DRESSUP_DUMP_ONLY=${feature}"
          MITCAD_DRESSUP_DUMP_BUILDS=5 MITCAD_IMPORT_TRACE=1 MITCAD_DRESSUP_TRACE=1 MITCAD_DRESSUP_TRIES=1
          MITCAD_LOG_TIMING=1 "${CLI}" import-f3d "${design}" --no-compare --last-item ${item}
          --report "${WORK}/report.json"
  RESULT_VARIABLE rc OUTPUT_VARIABLE out ERROR_VARIABLE err)
file(WRITE "${WORK}/steps.log" "${err}")
file(WRITE "${WORK}/report.txt" "${out}")
message("${label}: the import's standard error in ${WORK}/steps.log, its report in ${WORK}/report.txt")
if(NOT rc EQUAL 0)
  string(LENGTH "${err}" length)
  set(tail "${err}")
  if(length GREATER 4000)
    math(EXPR from "${length} - 4000")
    string(SUBSTRING "${err}" ${from} 4000 tail)
  endif()
  message(FATAL_ERROR "${label}: the import of ${design_id} failed (${rc}):\n${out}\n...${tail}")
endif()

# (The lines without their semicolons, which would split them as list
# items.)
string(REPLACE ";" "," flat "${err}")

# The lines matching `pattern`, each cut to 300 characters, at most `most`
# of them, as "\n  <prefix><line>" into `result`.
function(shown_lines result pattern prefix most)
  string(REGEX MATCHALL "${pattern}" lines "${flat}")
  set(text "")
  set(count 0)
  foreach(l IN LISTS lines)
    if(count EQUAL most)
      string(APPEND text "\n  ${prefix}(more in steps.log)")
      break()
    endif()
    string(SUBSTRING "${l}" 0 300 l)
    string(APPEND text "\n  ${prefix}${l}")
    math(EXPR count "${count} + 1")
  endforeach()
  set(${result} "${text}" PARENT_SCOPE)
endfunction()

# The dumped inputs of this run.
shown_lines(dumps "dressup-dump:[^\n]*" "" 20)
# The construction through the nodes, step by step.
shown_lines(nodes "dressup-trace: tube node:[^\n]*" "" 160)
# The rounding's tries with their seconds and errors, and its other lines.
shown_lines(tries "dressup-tries: +${feature}[^\n]*" "" 60)
shown_lines(traces "dressup-trace: fillet ${feature}:[^\n]*" "" 40)
# The item's times (its definitions evaluated, the retry without the
# suppressed items, the feature's evaluation).
shown_lines(times "(import: [^\n]*Fillet1: [^\n]*(evaluated|failed|without the suppressed)[^\n]*|Timing evaluate ${feature} [^\n]*)"
            "time: " 20)

set(failed "")
string(REGEX MATCH "\n +${item} [^\n]*" row "${out}")
string(STRIP "${row}" row)
# (The row names the component the item is in: "parametric -> F38 in
# Component1: suppressed in the file; ...".)
if(NOT row MATCHES "Fillet1" OR NOT row MATCHES " parametric +-> F[0-9]+ in [^:\n]+: suppressed in the file")
  string(SUBSTRING "${row}" 0 400 shown)
  string(APPEND failed "\n  Fillet1: ${shown}")
endif()
# With its weight: the definition it came in as keeps the set's tangency
# weight.
if(NOT flat MATCHES "Fillet1: suppressed in the file, came in as [^\n]*\"tangency_weight\"")
  string(APPEND failed "\n  Fillet1 did not come in with its set's tangency weight")
endif()

if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}${times}${nodes}${tries}${traces}${dumps}\n  inputs: ${WORK}/dump, ${WORK}/steps.log")
endif()
message("${label}: ok (${row})${times}${nodes}")
