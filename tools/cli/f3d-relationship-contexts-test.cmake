# SPDX-License-Identifier: MIT
# Occurrences of other documents that relationships move (mitcad#3994): a
# design of MITCAD_F3D_BACKUP (never committed), found by its content id
# (the first 8 hex digits of its SHA-256), with the five documents it
# inserts in the reference folder beside it (`<design> vN.refs/`). Its
# relationships move an inserted housing and an inserted assembly, and the
# file keeps no placement of either but its insert's; the placements its
# later relationships' picked faces keep of the occurrences they were
# picked in (`_f3d.context`) tell where they went. Before, both stayed
# where their inserts put them (145.1 mm and 347 mm off along x), so
# row 3 of two relationships did not hold, and neither did the three
# relationships that moved them: 7 of the 15 rows came in.
#
# The design is imported with mitcad-cli import-f3d: its documents are
# linked from the reference folder, every relationship row comes in, no
# item is partial or falls back. Skipped when the design is not there.
#
# cmake -DCLI=<mitcad-cli> -P f3d-relationship-contexts-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-relationship-contexts-test.cmake needs -DCLI=...")
endif()

set(design_id "6de035fa")
set(bytes 263905)
set(label "f3d relationship contexts")

# The design under the folders of MITCAD_F3D_BACKUP (one folder or several
# separated by ':' or ';').
set(design "")
string(REPLACE ";" ":" folders "$ENV{MITCAD_F3D_BACKUP}")
string(REPLACE ":" ";" folders "${folders}")
foreach(folder IN LISTS folders)
  if(NOT IS_DIRECTORY "${folder}" OR NOT design STREQUAL "")
    continue()
  endif()
  file(GLOB_RECURSE files LIST_DIRECTORIES false "${folder}/*.f3d")
  list(SORT files)
  foreach(f IN LISTS files)
    # (A name with a ';' is split by the list and a broken link has no
    # file: such entries are passed over, not sized; mitcad#5201.)
    if(NOT EXISTS "${f}" OR IS_DIRECTORY "${f}")
      continue()
    endif()
    # (Only files of the design's size are hashed.)
    file(SIZE "${f}" size)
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
  message("${label}: skipped (no design ${design_id} in MITCAD_F3D_BACKUP)")
  return()
endif()

execute_process(COMMAND "${CLI}" import-f3d "${design}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT code EQUAL 0)
  message(FATAL_ERROR "${label}: the import of ${design_id} failed (${code}):\n${out}\n${err}")
endif()

set(failed "")
if(NOT out MATCHES "documents referred to: 5 linked from their files, 0 not")
  string(REGEX MATCH "documents referred to:[^\n]*" found "${out}")
  string(APPEND failed "\n  the documents: ${found}")
endif()
if(NOT out MATCHES "14 timeline items: 6 parametric, 0 partial, 0 fallback, 8 skipped; replay matches")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" found "${out}")
  string(APPEND failed "\n  the summary: ${found}")
endif()
if(NOT out MATCHES "relationships: 6 constraint sets, 15 of 15 constraints as rows")
  string(REGEX MATCH "relationships:[^\n]*" found "${out}")
  string(APPEND failed "\n  the relationships: ${found}")
endif()
foreach(n 1 2 3 4 5 6)
  if(NOT out MATCHES "GeometricRelationship${n} +GeometricRelationship +parametric")
    string(REGEX MATCH "[^\n]*GeometricRelationship${n} [^\n]*" found "${out}")
    string(APPEND failed "\n  GeometricRelationship${n}: ${found}")
  endif()
endforeach()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: ${design_id}:${failed}")
endif()
message("${label}: ${design_id}: every relationship row in, every relationship parametric")
