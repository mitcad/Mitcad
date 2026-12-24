# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The rounding of a valley between two tubes standing on a plate, which runs
# on down the crease between the tubes' foot roundings to the plate
# (mitcad#5884): a design of MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS (never
# committed), found by its content id (the first 8 hex digits of its
# SHA-256). Its Fillet15 (item 65, feature F66) rounds the tubes' meeting
# edge and the two short creases where the foot roundings of Fillet14 (item
# 64, feature F65) meet, both ends on the plate. It built parametric in
# bundle-dev-982 (16.12.2026), when each foot rounding came out in two
# pieces (the body 41 faces against the file's 39); since the face join puts
# such pieces on one surface also where their ranges of u differ
# (mitcad#5334, mitcad#5267: "a B-spline piece's u 0..2.1475 taken onto the
# first piece's 0..9.6487" in Fillet14), the body before Fillet15 has the
# file's 36 faces and the kernel cannot end Fillet15 at the vertex where the
# two foot roundings meet the plate ("the walk round the vertex along the
# faces at the end does not come back to the rounding", "two faces met
# round the vertex share no edge"): it falls back to the stored bodies.
# Bundle-dev-1172 showed the cause: with that join left out (the comparison
# below) Fillet15 built parametric; with it, each foot rounding's edge with
# the plate stayed in two pieces, 0.142 mm from that vertex, the piece
# joint's end left as a vertex of two edges between the same two faces,
# round which the kernel's corner found no face to go on to. The face join
# now joins such edges into one (with_whole_edges_at_joint_ends in
# geometry/src/face_join.cpp), as the file has them.
#
# The design is imported up to the item (--last-item 65, without the final
# bodies' comparison: --no-compare), and the test checks that Fillet15
# comes in parametric. On the way it evaluates the suppressed Fillet3
# (item 41, feature F42), the rims of three tubes on a plane, each of which
# starts with an edge 1e-6 mm long: the test checks that it comes in
# parametric and that no kernel build of it fails (mitcad#6082; before port
# patch 6082 six builds of 2.8 to 3.9 s failed before the seventh built,
# 23.1 s in all). While it fails it prints what tells why (none of these
# changes a result, docs/development.md):
#
# - Fillet14's face join: its pieces taken onto one surface or left apart,
#   and the joined faces' edges joined at their pieces' joints' ends
#   (MITCAD_IMPORT_TRACE);
# - what lies round each vertex where the kernel's corner failed
#   (MITCAD_DRESSUP_TRACE, "corner at" lines: the edges there with their
#   faces and continuity, the faces with their surfaces and the knots where
#   a joined surface is only continuous);
# - the rounding's tries with their seconds and the kernel's errors
#   (MITCAD_DRESSUP_TRIES) and its other trace lines;
# - dump/ has the input bodies of Fillet14 and Fillet15 with DRAW scripts,
#   and every kernel build of theirs as it was given to the kernel, for the
#   OCCT lab (MITCAD_DRESSUP_DUMP, MITCAD_DRESSUP_DUMP_ONLY=F65,F66,
#   MITCAD_DRESSUP_DUMP_BUILDS); steps.log the import's standard error,
#   report.txt its report.
#
# Where Fillet15 falls back, the design is imported a second time with the
# face join of mitcad#5334 and mitcad#5267 left out for the comparison
# (MITCAD_JOIN_SPLINE_PIECES_SAME_U=1: pieces whose ranges of u differ stay
# apart, as in bundle-dev-982), into dump-same-u/, steps-same-u.log and
# report-same-u.txt, and the test prints how Fillet15 came in there. That
# run changes results and decides nothing: the test fails on the first.
#
# The same import checks a kernel build not made twice (mitcad#6069): before
# port patch 6082 the geometry kernel failed the three contours of Fillet3
# (F42) at the default tolerances with the tangent chains' edges added, and
# gave the same contours of the selection alone the same 3.6 s again before
# the tight tolerances built it. Now its first build succeeds and none is
# left out; should one fail again, the test says whether it was also made
# twice. Fillet3 and the suppressed Fillet1 (F38) come in with their
# definitions.
#
# Skipped when the design is not there.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<dir> -P f3d-tube-valley-end-rounding-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "f3d-tube-valley-end-rounding-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(design_id "9c3751cd")
set(bytes 399677)
set(label "f3d tube valley end rounding")
set(item 65)
set(name "Fillet15")
set(feature "F66")
set(before_feature "F65")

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

# One import up to the item with the traces and dumps above, `extra` more
# environment (a list of NAME=VALUE), `suffix` naming its files and dump
# folder; its standard error and report into `err_var` and `out_var`.
function(import_traced suffix extra err_var out_var)
  # (The files of an earlier run are overwritten; the dumps carry the run's
  # stamp in their names.)
  file(MAKE_DIRECTORY "${WORK}/dump${suffix}")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env "MITCAD_DRESSUP_DUMP=${WORK}/dump${suffix}"
            "MITCAD_DRESSUP_DUMP_ONLY=${before_feature},${feature}" MITCAD_DRESSUP_DUMP_BUILDS=0.001
            MITCAD_IMPORT_TRACE=1 MITCAD_DRESSUP_TRACE=1 MITCAD_DRESSUP_TRIES=1 MITCAD_LOG_TIMING=1 ${extra}
            "${CLI}" import-f3d "${design}" --no-compare --last-item ${item}
            --report "${WORK}/report${suffix}.json"
    RESULT_VARIABLE rc OUTPUT_VARIABLE out ERROR_VARIABLE err)
  file(WRITE "${WORK}/steps${suffix}.log" "${err}")
  file(WRITE "${WORK}/report${suffix}.txt" "${out}")
  message("${label}: the import's standard error in ${WORK}/steps${suffix}.log, its report in "
          "${WORK}/report${suffix}.txt")
  if(NOT rc EQUAL 0)
    string(LENGTH "${err}" length)
    set(tail "${err}")
    if(length GREATER 4000)
      math(EXPR from "${length} - 4000")
      string(SUBSTRING "${err}" ${from} 4000 tail)
    endif()
    message(FATAL_ERROR "${label}: the import of ${design_id} failed (${rc}):\n${out}\n...${tail}")
  endif()
  set(${err_var} "${err}" PARENT_SCOPE)
  set(${out_var} "${out}" PARENT_SCOPE)
endfunction()

# The lines of `text` matching `pattern` (its semicolons made commas, which
# would split them as list items), each cut to 400 characters, at most
# `most` of them, as "\n  <prefix><line>" into `result`.
function(shown_lines result text pattern prefix most)
  string(REPLACE ";" "," flat "${text}")
  string(REGEX MATCHALL "${pattern}" lines "${flat}")
  set(shown "")
  set(count 0)
  foreach(l IN LISTS lines)
    if(count EQUAL most)
      string(APPEND shown "\n  ${prefix}(more in the log)")
      break()
    endif()
    string(SUBSTRING "${l}" 0 400 l)
    string(APPEND shown "\n  ${prefix}${l}")
    math(EXPR count "${count} + 1")
  endforeach()
  set(${result} "${shown}" PARENT_SCOPE)
endfunction()

# The report's row of timeline item `index` (cut to 600 characters).
function(item_row result out index)
  string(REGEX MATCH "\n +${index} [^\n]*" row "${out}")
  string(STRIP "${row}" row)
  string(SUBSTRING "${row}" 0 600 row)
  set(${result} "${row}" PARENT_SCOPE)
endfunction()

import_traced("" "" err out)
item_row(row "${out}" ${item})
item_row(row_before "${out}" 64)

# Fillet3's kernel builds (mitcad#6069): before port patch 6082 six failed at
# the default tolerances (the edges with their chains, those 0.1 % smaller,
# the selection alone, each in the sets' order and in the body's), and the
# selection alone in the sets' order is the same build as the first. None
# fails now (checked below); where all of them fail again, that one is to be
# left out.
set(repeated "")
string(REPLACE ";" "," flat "${err}")
string(REGEX MATCHALL "dressup-tries: +F42 rounding, defaults[^\n]*the kernel did not build it[^\n]*" made_builds "${flat}")
list(LENGTH made_builds made_count)
string(REGEX MATCHALL "dressup-tries: +F42 rounding, defaults[^\n]*the kernel's build left out[^\n]*" left_builds "${flat}")
list(LENGTH left_builds left_count)
string(REGEX MATCH "dressup-tries: F42 fillet, whole: [^\n]*" whole "${flat}")
message("${label}: Fillet3's kernel builds that failed: ${made_count}, left out as failed before: ${left_count}; ${whole}")
if(made_count GREATER 5)
  string(APPEND repeated "\n  Fillet3 (F42): a kernel build that failed before was made again (mitcad#6069): "
                         "${made_count} failed (at most 5 expected), ${left_count} left out")
endif()
foreach(suppressed IN ITEMS "Fillet1:F38" "Fillet3:F42")
  string(REPLACE ":" ";" suppressed "${suppressed}")
  list(GET suppressed 0 suppressed_name)
  list(GET suppressed 1 suppressed_feature)
  if(NOT out MATCHES "\n +[0-9]+ ${suppressed_name} [^\n]* parametric +-> ${suppressed_feature} in [^\n]*suppressed in the file")
    string(APPEND repeated "\n  ${suppressed_name} did not come in as the suppressed feature ${suppressed_feature} with its definition")
  endif()
endforeach()
if(NOT repeated STREQUAL "")
  shown_lines(tries "${err}" "dressup-tries: +F42[^\n]*" "" 40)
  message(FATAL_ERROR "${label}: FAIL${repeated}${tries}\n  the import's standard error: ${WORK}/steps.log")
endif()

# (The row: "65 Fillet15  FilletFeature  parametric -> F66 in Component1
# (verified): ...".)
# (mitcad#6082) The rims' rounding: parametric, and built by the kernel each
# time it was asked.
item_row(row_rims "${out}" 41)
string(REPLACE ";" "," flat "${err}")
string(REGEX MATCHALL "dressup-tries: +F42 rounding, [^\n]*" rims_builds "${flat}")
string(REGEX MATCHALL "dressup-tries: +F42 rounding, [^\n]*the kernel did not build it[^\n]*" rims_failed "${flat}")
list(LENGTH rims_builds rims_build_count)
list(LENGTH rims_failed rims_failed_count)
set(rims_wrong "")
if(NOT row_rims MATCHES "Fillet3" OR NOT row_rims MATCHES " parametric +-> F42 in ")
  string(APPEND rims_wrong "\n  Fillet3: ${row_rims}")
endif()
if(rims_build_count EQUAL 0)
  string(APPEND rims_wrong "\n  Fillet3: no kernel build of it in the trace")
elseif(rims_failed_count GREATER 0)
  string(APPEND rims_wrong "\n  Fillet3: ${rims_failed_count} of its ${rims_build_count} kernel builds failed")
endif()
if(NOT rims_wrong STREQUAL "")
  shown_lines(rims_tries "${err}" "(dressup-tries: +F42|Timing evaluate F42)[^\n]*" "" 40)
  message("${label}: FAIL (the three tubes' rims)${rims_wrong}${rims_tries}")
endif()
if(row MATCHES "${name}" AND row MATCHES " parametric +-> ${feature} in ")
  if(NOT rims_wrong STREQUAL "")
    message(FATAL_ERROR "${label}: ${name} is right, the three tubes' rims are not (above)")
  endif()
  message("${label}: ok (${row}; ${row_rims}; ${rims_build_count} kernel builds of it, none failed)")
  return()
endif()

# Why it failed: the face join of Fillet14's pieces, the failed corners'
# surroundings, the dumps, the rounding's tries and trace lines.
set(join_pattern
    "geometry: (a B-spline piece's u|the pieces of one face on B-spline|a joined B-spline face's edges)[^\n]*")
shown_lines(joins "${err}" "${join_pattern}" "join: " 20)
shown_lines(corners "${err}" "dressup-trace: corner at [^\n]*" "" 80)
shown_lines(dumps "${err}" "dressup-dump:[^\n]*" "" 30)
shown_lines(tries "${err}" "dressup-tries: +${feature}[^\n]*" "" 40)
shown_lines(traces "${err}" "dressup-trace: fillet ${feature}:[^\n]*" "" 40)

# The comparison without the join of pieces over other ranges of u.
import_traced("-same-u" "MITCAD_JOIN_SPLINE_PIECES_SAME_U=1" err_same out_same)
item_row(row_same "${out_same}" ${item})
item_row(row_before_same "${out_same}" 64)
shown_lines(joins_same "${err_same}" "${join_pattern}" "join: " 20)
shown_lines(corners_same "${err_same}" "dressup-trace: corner at [^\n]*" "" 40)

message(FATAL_ERROR
  "${label}: FAIL\n  ${name}: ${row}\n  before it: ${row_before}${joins}${corners}${tries}${traces}${dumps}"
  "\n  with the pieces over other ranges of u left apart (MITCAD_JOIN_SPLINE_PIECES_SAME_U=1, for the "
  "comparison only):\n  ${name}: ${row_same}\n  before it: ${row_before_same}${joins_same}${corners_same}"
  "\n  inputs: ${WORK}/dump, ${WORK}/steps.log, ${WORK}/dump-same-u, ${WORK}/steps-same-u.log")
