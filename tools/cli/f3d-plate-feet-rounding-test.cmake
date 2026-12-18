# SPDX-License-Identifier: MIT
# A plate's underside rounded where it meets the conical feet of bosses, and
# a bracket's side rounded where it meets a bevel (mitcad#4481): a design of
# MITCAD_F3D_CORPUS, also in MITCAD_F3D_BACKUP as an earlier copy (never
# committed), each found by its content id (the first 8 hex digits of its
# SHA-256). The plate stands on four round bosses whose feet an earlier
# chamfer made conical; Fillet3 (item 33) rounds the underside with 10 along
# the four feet and the roundings of 3 round the plate's outline beside
# them. The replay's cones have their seams elsewhere than the file's, which
# splits one rounding of 3 at a seam (one face more than the file's), and at
# OCCT's default tolerances the walk between the underside and two of the
# cones took a step back onto itself and the contour was refused as a
# twisted surface: the item fell back. It is now built again with the walk
# ten times finer (kFinerWalk in geometry/src/dressup.cpp). In the hanger
# component, Fillet1 (item 54) rounds with 3 the edge between the bracket's
# side and its bevel of 1, which ends on the roundings of a slot's corners
# of the plate; at the default tolerances the corners at both ends of the
# edge found no curve of an edge on a face round them, and at OCCT's tight
# tolerances (kTight) they build, to the file's volume.
#
# Imported with mitcad-cli import-f3d: Fillet3 and Fillet1 parametric and
# verified against the file's history, without a retry on the file's state,
# and no item falls back or comes in partly but OffsetFaces1 (item 69): the
# file's offset moves the faces joined smoothly to the chosen ones and keeps
# the roundings beside them at their radius; Offset Face's carry_tangent does
# that (mitcad#4531), but the kernel's face removal refuses one rim rounding
# beside the moved faces (mitcad#4600). Thread1 (item 37), suppressed in the
# file through the cut that made its three tapped holes (suppressed too),
# comes in suppressed with its definition: no state of the file holds the
# holes, so its faces are found by their names, the cut's side faces, with
# the cut built again (mitcad#4532). Each design is skipped when it is not
# there.
#
# cmake -DCLI=<mitcad-cli> [-DDESIGN=<content id>] -P f3d-plate-feet-rounding-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-plate-feet-rounding-test.cmake needs -DCLI=...")
endif()

set(label "f3d plate feet rounding")
# Each design: its content id and its size in bytes.
set(designs "98a29231:1917851" "24523ade:1907940")
# With DESIGN only that one (mitcad#4838): each design is a test of its own,
# cli.f3d_plate_feet_rounding.<id>, as the two imports one after the other
# took 520 to 620 s in one test.
if(DEFINED DESIGN)
  set(chosen "")
  foreach(entry IN LISTS designs)
    if(entry MATCHES "^${DESIGN}:")
      list(APPEND chosen "${entry}")
    endif()
  endforeach()
  if(chosen STREQUAL "")
    message(FATAL_ERROR "${label}: no design ${DESIGN} in this test")
  endif()
  set(designs "${chosen}")
endif()

string(REPLACE ";" ":" folders "$ENV{MITCAD_F3D_BACKUP}:$ENV{MITCAD_F3D_CORPUS}")
string(REPLACE ":" ";" folders "${folders}")
set(files "")
foreach(folder IN LISTS folders)
  if(IS_DIRECTORY "${folder}")
    file(GLOB_RECURSE found LIST_DIRECTORIES false "${folder}/*.f3d")
    list(APPEND files ${found})
  endif()
endforeach()
list(SORT files)

set(checked 0)
set(failed "")
foreach(entry IN LISTS designs)
  string(REPLACE ":" ";" entry "${entry}")
  list(GET entry 0 design_id)
  list(GET entry 1 bytes)
  set(design "")
  foreach(f IN LISTS files)
    # (A name with a ';' is split by the list and a broken link has no
    # file: such entries are passed over, not sized.)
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
  if(design STREQUAL "")
    message("${label}: ${design_id} not found in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS")
    continue()
  endif()
  math(EXPR checked "${checked} + 1")
  # With the offset's trace on (mitcad#5018): the report's rows on standard
  # output, the trace on standard error, read apart.
  execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_IMPORT_TRACE=1
                          "${CLI}" import-f3d "${design}"
    RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT code EQUAL 0)
    string(APPEND failed "\n  ${design_id}: mitcad-cli import-f3d exited with ${code}")
    continue()
  endif()
  # A ';' in a row (a reason's text) would split it as a list below.
  string(REPLACE ";" "," out "${out}")
  foreach(item IN ITEMS "33:Fillet3" "54:Fillet1")
    string(REPLACE ":" ";" item "${item}")
    list(GET item 0 index)
    list(GET item 1 name)
    string(REGEX MATCH "\n +${index} [^\n]*" row "${out}")
    string(STRIP "${row}" row)
    if(NOT row MATCHES "${name}" OR NOT row MATCHES " parametric +-> F[0-9]+[^\n]*\\(verified\\)")
      string(SUBSTRING "${row}" 0 400 row)
      string(APPEND failed "\n  ${design_id} ${name}: ${row}")
    endif()
  endforeach()
  # Thread1 (item 37), suppressed in the file through the cut that made its
  # holes, with its definition: its faces found by their names (mitcad#4532).
  # (Its note's ';' is a ',' here, replaced above.)
  string(REGEX MATCH "\n +37 [^\n]*" row "${out}")
  string(STRIP "${row}" row)
  if(NOT row MATCHES "^37 Thread1 "
     OR NOT row MATCHES " parametric +-> F[0-9]+[^\n]*suppressed in the file, not checked")
    string(SUBSTRING "${row}" 0 400 row)
    string(APPEND failed "\n  ${design_id} Thread1: ${row}")
  endif()
  # The rows that fall back or come in partly, but OffsetFaces1's.
  string(REGEX MATCHALL "\n +[0-9]+ [^\n]*(fallback|partial) [^\n]*" odd "${out}")
  foreach(r IN LISTS odd)
    string(STRIP "${r}" r)
    if(NOT r MATCHES "^69 OffsetFaces1 ")
      string(SUBSTRING "${r}" 0 400 r)
      string(APPEND failed "\n  ${design_id} not parametric: ${r}")
    endif()
  endforeach()
  # No item retried on the file's exact state.
  if(out MATCHES "\n +retry on state [0-9]+")
    string(REGEX MATCHALL "\n +[0-9]+ [^\n]*\n +retry on state [^\n]*" retried "${out}")
    string(APPEND failed "\n  ${design_id} retried:${retried}")
  endif()
  # Each removal of the offset's roundings at its gap (mitcad#5018): the
  # volume it took and the largest tolerance of the vertices of the faces
  # beside the gap, printed on a pass too (the bundle's log is the measure).
  # The foot roundings along the side walls (F20 with F23 and F24, a group
  # traced under its last feature, F24, with the foot patches) make no
  # vertex above the geometric tolerance of 0.01 mm at the far walls' foot
  # corners, where their growth on the floor left vertices of 2.4 to 2.9 mm
  # before port patch 5018. They are removed before the far walls' group
  # (F18 with F22, traced as F22), which is printed with the volume it
  # takes where it comes away. On a failure here, the offset's steps
  # carrying the tangent chain.
  string(REPLACE ";" "," err "${err}")
  string(REGEX MATCHALL "the roundings of F[0-9]+ at their gap: [^\n]*" gaps "${err}")
  list(REMOVE_DUPLICATES gaps)
  set(foot "")
  foreach(g IN LISTS gaps)
    message("${label}: ${design_id} ${g}")
    if(g MATCHES "^the roundings of F24 at their gap: ")
      set(foot "${g}")
    endif()
  endforeach()
  set(foot_failed "")
  if(foot STREQUAL "")
    set(foot_failed "\n  ${design_id} foot corners: no removal of the foot roundings (the group F24) traced")
  elseif(NOT foot MATCHES "\\(0 of them made by the removal\\)$")
    set(foot_failed "\n  ${design_id} foot corners: ${foot}")
  endif()
  if(NOT foot_failed STREQUAL "")
    string(APPEND failed "${foot_failed}")
    string(REGEX MATCHALL "offset faces trace: carrying the tangent chain: [^\n]*" traced "${err}")
    list(REMOVE_DUPLICATES traced)
    foreach(t IN LISTS traced)
      string(SUBSTRING "${t}" 0 400 t)
      string(APPEND failed "\n  ${design_id} trace: ${t}")
    endforeach()
  endif()
endforeach()
if(checked EQUAL 0)
  message("${label}: skipped (no design in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS)")
  return()
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (${checked} designs)")
