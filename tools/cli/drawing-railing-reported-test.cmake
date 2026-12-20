# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# GitHub #923's railing (mitcad#2871; never committed): the reporter's
# archive in `github-923/` under MITCAD_MITCAD_REPORTED, found by its
# content id, the design in it by its own (13 tube bodies of one base
# feature: four posts, a handrail notched around them, end plates and wall
# tubes, all their axes in one plane), unpacked into WORK. Its Front view
# was the reported case: a drawing of the whole design, Front, the scale
# fitting the sheet, without hidden edges, tangent edges or shading. It
# ran past the kernel's 300 s limit and left the sheet blank: seen along
# the posts, the handrail's notch edges and the posts' cut edges (all
# B-splines) lie on each other on the posts' circles, which the exact
# hidden-line removal works over pair by pair. Such a view takes the quick
# path now. export-drawing writes that view on an A0 sheet with the
# drawing trace on: each of its `drawing-trace: view total=` lines must say
# the quick path took it (`result=quick` or `result=split`) and count the
# overlapping pairs, the view must hold seen lines and arcs, and the export
# must finish within the 300 s limit (also the ctest's TIMEOUT). Skipped
# when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P drawing-railing-reported-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "drawing-railing-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "9a5c32a8") # the reporter's archive
set(design_id "a0f79afe") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-923")
  message(STATUS "drawing railing reported: skipped (MITCAD_MITCAD_REPORTED/github-923 is not there)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-923/*.zip")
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
  message(STATUS "drawing railing reported: skipped (no archive ${archive_id} in ${reported}/github-923)")
  return()
endif()

# Unpacked into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/unpacked")
file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/unpacked/*.mitcad")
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

# The reported view: the whole design, Front, fitted to the sheet, no
# hidden or tangent edges (export-drawing's defaults).
string(TIMESTAMP started "%s" UTC)
set(ENV{MITCAD_DRAWING_TRACE} "1")
execute_process(
  COMMAND "${CLI}" export-drawing "${design}" "${WORK}/front.svg" --views front --sheet A0
  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
unset(ENV{MITCAD_DRAWING_TRACE})
string(TIMESTAMP finished "%s" UTC)
math(EXPR seconds "${finished} - ${started}")
if(NOT status EQUAL 0)
  message(FATAL_ERROR "export-drawing failed (${status}) after ${seconds} s:\n${out}${err}")
endif()
# Each projection's own line (`drawing-trace: view total=…`), not the
# sheet's summary (`drawing-trace: views of sheet …`), which says no path.
# export-drawing may project the view more than once (each at its own
# deflection): every projection must be on the quick path.
# Without the overlap rule the design would go to the exact algorithm (its
# work count is far below the limit and it has no freeform faces), so a
# quick result here shows the rule reached the reported case.
# (A ';' in a trace note would split a line into list items, the result
# left out of the item looked at: none are kept.)
string(REPLACE ";" "," err "${err}")
string(REGEX MATCHALL "drawing-trace: view total=[^\n]*" traces "${err}")
if(traces STREQUAL "")
  message(FATAL_ERROR "no drawing-trace line for the view:\n${err}")
endif()
# (Times a slower machine's time scale, mitcad#2683.)
include("${CMAKE_CURRENT_LIST_DIR}/test-time-scale.cmake")
test_time_scale_limit(limit_s 300 limit_text UNIT " s")
if(seconds GREATER_EQUAL limit_s)
  message(FATAL_ERROR "export-drawing took ${seconds} s, over its limit of ${limit_text}")
endif()
foreach(trace IN LISTS traces)
  message(STATUS "${trace}")
  if(NOT trace MATCHES "result=(quick|split)")
    message(FATAL_ERROR "the Front view did not take the quick path: ${trace}")
  endif()
  if(NOT trace MATCHES "overlapping-pairs=[0-9]+")
    message(FATAL_ERROR "the trace counts no overlapping edges: ${trace}")
  endif()
endforeach()
message(STATUS "ok   the Front view on the quick path in ${seconds} s")

# The view's seen lines: its group in the SVG (the groups are flat), with
# straight lines and arcs (round edges seen end on: the tubes', the
# plates').
file(READ "${WORK}/front.svg" text)
string(FIND "${text}" "<g class=\"view\"" start)
if(start EQUAL -1)
  message(FATAL_ERROR "no view in the SVG")
endif()
string(SUBSTRING "${text}" ${start} -1 view)
string(FIND "${view}" "</g>" stop)
string(SUBSTRING "${view}" 0 ${stop} view)
string(REGEX MATCHALL "<line " lines "${view}")
string(REGEX MATCHALL "<path d=\"M [^\"]* A " arcs "${view}")
list(LENGTH lines line_count)
list(LENGTH arcs arc_count)
if(line_count LESS 4 OR arc_count LESS 4)
  message(FATAL_ERROR "the Front view holds ${line_count} lines and ${arc_count} arcs: too few for the railing's outlines")
endif()
message(STATUS "ok   the Front view drawn: ${line_count} lines, ${arc_count} arcs")
