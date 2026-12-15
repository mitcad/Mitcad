# SPDX-License-Identifier: MIT
# A mirror of a join and a cut that goes through the cut (mitcad#4910,
# mitcad#4978): two versions of one design, one in MITCAD_F3D_BACKUP and one
# in MITCAD_F3D_CORPUS (never committed), each found by its content id (the
# first 8 hex digits of its SHA-256). Mirror3 (item 128) mirrors Extrude43,
# a join, and Extrude44, a cut through what Extrude43 adds, with their
# extents computed again. The mirror made its copies in the order the
# features were picked, so the cut's copy came first, reached nothing, and
# the result was 84 mm3 larger than the file's state after the item (what
# Extrude44 removes): the import took a joined mirror of the body instead,
# a guess with its inputs not decoded, 0.041 mm off the file's body, and
# a base feature brought the file's bodies in after it. A pattern's or
# mirror's copies of features now go in timeline order
# (core/model/src/features/pattern.rs).
#
# Imported with mitcad-cli import-f3d: Mirror3 parametric and verified from
# the features' mirror (no "inputs not decoded" guess), without a retry on
# the file's exact state, and no warning that a base feature brings the
# bodies that differ to the file's state after it or at it. The items
# after it that still fall back (Fillet34, item 137, and Fillet44, item
# 191: mitcad#4960) are not asked here. Each design is skipped when it is
# not there.
#
# cmake -DCLI=<mitcad-cli> [-DDESIGN=<content id>] -P f3d-mirror-features-order-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-mirror-features-order-test.cmake needs -DCLI=...")
endif()

set(label "f3d mirror features order")
# Each design: its content id and its size in bytes.
set(designs "de7b8b9d:6695350" "a9e82a9a:6264862")
# With DESIGN only that one: each design is a test of its own,
# cli.f3d_mirror_features_order.<id>, as each import takes minutes.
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
  execute_process(COMMAND "${CLI}" import-f3d "${design}"
    RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(NOT code EQUAL 0)
    string(APPEND failed "\n  ${design_id}: mitcad-cli import-f3d exited with ${code}")
    continue()
  endif()
  # A ';' in a row (a reason's text) would split it as a list below.
  string(REPLACE ";" "," out "${out}")
  # Mirror3's row and the line after it (a retry on the file's state is
  # written there).
  string(REGEX MATCH "\n +128 [^\n]*(\n[^\n]*)?" rows "${out}")
  string(REGEX MATCH "^\n +128 [^\n]*" row "${rows}")
  string(STRIP "${row}" row)
  if(NOT row MATCHES "^128 Mirror3 "
     OR NOT row MATCHES " parametric +-> F[0-9]+[^\n]*\\(verified\\)"
     OR row MATCHES "inputs not decoded")
    string(SUBSTRING "${row}" 0 400 row)
    string(APPEND failed "\n  ${design_id} Mirror3: ${row}")
  endif()
  if(rows MATCHES "\n +retry on state [^\n]*")
    string(APPEND failed "\n  ${design_id} Mirror3 retried on the file's state: ${CMAKE_MATCH_0}")
  endif()
  # No base feature brings the file's bodies in after Mirror3.
  string(REGEX MATCH "\n +warning: [^\n]*brings the bodies that differ to the file's state (after|at) Mirror3[^\n]*"
    brought "${out}")
  if(NOT brought STREQUAL "")
    string(STRIP "${brought}" brought)
    string(SUBSTRING "${brought}" 0 400 brought)
    string(APPEND failed "\n  ${design_id} the file's bodies brought in: ${brought}")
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
