# SPDX-License-Identifier: MIT
# A relationship that slides a part inside a copy through an earlier
# relationship (mitcad#4511): a design of MITCAD_F3D_BACKUP (never
# committed), found by its content id (the first 8 hex digits of its
# SHA-256), with the documents it inserts in the reference folder beside it
# (`<design> vN.refs/`). One of its relationships puts a nut block flush
# with a second one, whose axis an earlier relationship holds on a threaded
# rod inside an inserted frame; the file slides the rod 15.28 mm inside the
# frame, which stays. Before, the set's solve moved the whole frame
# (1.684 mm, the rest of it far off) and the row was left out, the item
# partial.
#
# The design is imported with mitcad-cli import-f3d: its documents are
# linked from the reference folder, every relationship row comes in, no
# item is partial or falls back, the replay's bodies are the file's.
# Skipped when the design is not there.
#
# cmake -DCLI=<mitcad-cli> -P f3d-relationship-slides-inside-copy-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-relationship-slides-inside-copy-test.cmake needs -DCLI=...")
endif()

set(design_id "65f86476")
set(bytes 577615)
set(label "f3d relationship slides inside copy")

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
if(NOT out MATCHES "documents referred to: 10 linked from their files, 0 not")
  string(REGEX MATCH "documents referred to:[^\n]*" found "${out}")
  string(APPEND failed "\n  the documents: ${found}")
endif()
if(NOT out MATCHES "62 timeline items: 32 parametric, 0 partial, 0 fallback, 30 skipped; replay matches")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" found "${out}")
  string(APPEND failed "\n  the summary: ${found}")
endif()
if(NOT out MATCHES "relationships: 19 constraint sets, 44 of 44 constraints as rows")
  string(REGEX MATCH "relationships:[^\n]*" found "${out}")
  string(APPEND failed "\n  the relationships: ${found}")
endif()
if(NOT out MATCHES "GeometricRelationship10 +GeometricRelationship +parametric")
  string(REGEX MATCH "[^\n]*GeometricRelationship10 [^\n]*" found "${out}")
  string(APPEND failed "\n  GeometricRelationship10: ${found}")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: ${design_id}:${failed}")
endif()
message("${label}: ${design_id}: every relationship row in, no item partial")
