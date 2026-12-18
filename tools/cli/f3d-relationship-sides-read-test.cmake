# SPDX-License-Identifier: MIT
# Relationship sides read from the file's own references (mitcad#4985): two
# versions of one design of MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS (never
# committed), found by their content ids (the first 8 hex digits of the
# file's SHA-256). Each has two relationship items: item 152 makes a circle
# edge of an inserted component's body and a circle edge of the design's own
# body coaxial, item 196 puts the axes of two cylindrical faces at an angle.
# Both came in parametric before, but inferred: each side's face or edge was
# found by the row's frame alone, the nearest of those that give it to the
# point the file records. Now the decoder looks the sides' references up in
# the components' histories at the items' point of the timeline, and the
# import puts each side on the face or edge they name (a closed circle edge
# also where the replay's seam is elsewhere). Imported with mitcad-cli
# import-f3d, both items are parametric with their inputs read (the report's
# input_provenance). Item 196's side two came in inferred until mitcad#5238,
# its note saying the face was on a component of another document; but the
# decoder gives every reference a document GUID, and the side is on one of
# the design's own components (the copy under MITCAD_F3D_CORPUS, whose
# other documents are not at hand, said the same). Now a side is on another
# document only where its GUID is one of the documents the design places,
# and a side the histories linked to components lack is also looked for in
# the history of the component its occurrence names, among the blobs no
# component is linked to, and in the states after the item in that
# component's histories (the side's names are those of a later state of
# its component: the relationship was last solved after later items renamed
# the face). Its name fits two faces of that history at the item: the
# decoder keeps the geometry of each, and the import takes the one that
# gives the row's frame. On a failure the items' notes and the
# relationship-side traces (MITCAD_TRACE_RELATIONSHIP_SIDES: the decoder's
# reason for a side not found, the side's component and its states at the
# item in each history, the blobs whose newest states have its names; what
# the file gives of a side the import does not find and the nearest edges
# of the bodies here) are printed. Skipped without the design.
#
# cmake -DCLI=<mitcad-cli> -DVARIANT=de7b8b9d|a9e82a9a [-DWORK=<dir>] -P f3d-relationship-sides-read-test.cmake

if(NOT DEFINED CLI OR NOT DEFINED VARIANT)
  message(FATAL_ERROR "f3d-relationship-sides-read-test.cmake needs -DCLI=... -DVARIANT=...")
endif()
if(NOT DEFINED WORK)
  set(WORK "${CMAKE_CURRENT_BINARY_DIR}")
endif()

if(VARIANT STREQUAL "de7b8b9d")
  set(bytes 6695350)
elseif(VARIANT STREQUAL "a9e82a9a")
  set(bytes 6264862)
else()
  message(FATAL_ERROR "f3d-relationship-sides-read-test.cmake: VARIANT is de7b8b9d or a9e82a9a")
endif()
set(design_id "${VARIANT}")
set(label "f3d relationship sides read ${VARIANT}")
# The relationship items, by their place on the timeline.
set(wanted 152 196)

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
    # (A file name with ';' in it comes out of the glob in pieces that are
    # no paths: only existing files are looked at.)
    if(NOT EXISTS "${f}" OR IS_DIRECTORY "${f}")
      continue()
    endif()
    # (A name with a ';' is split by the list and a broken link has no
    # file: such entries are passed over, not sized; mitcad#5201.)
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

file(MAKE_DIRECTORY "${WORK}")
set(report_file "${WORK}/f3d-relationship-sides-read-${VARIANT}.json")
execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_TRACE_RELATIONSHIP_SIDES=1
  "${CLI}" import-f3d "${design}" --report "${report_file}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE out)
# The trace's lines, for a failure's message.
string(REGEX MATCHALL "(decode: relationship side|relationship side:)[^\n]*" trace "${out}")
list(JOIN trace "\n  " trace)
string(SUBSTRING "${trace}" 0 8000 trace)
if(NOT code EQUAL 0)
  message(FATAL_ERROR "${label}: mitcad-cli import-f3d exited with ${code}\n${out}")
endif()
file(READ "${report_file}" report)
string(JSON count LENGTH "${report}" designs 0 items)
math(EXPR last "${count} - 1")
set(failed "")
set(seen "")
set(summary "")
foreach(i RANGE ${last})
  string(JSON index GET "${report}" designs 0 items ${i} index)
  list(FIND wanted "${index}" at)
  if(at EQUAL -1)
    continue()
  endif()
  list(APPEND seen "${index}")
  string(JSON type GET "${report}" designs 0 items ${i} type)
  string(JSON outcome GET "${report}" designs 0 items ${i} outcome)
  string(JSON provenance ERROR_VARIABLE provenance_missing GET "${report}" designs 0 items ${i}
         input_provenance)
  if(provenance_missing)
    set(provenance "none")
  endif()
  string(JSON note ERROR_VARIABLE note_missing GET "${report}" designs 0 items ${i} note)
  if(note_missing)
    set(note "")
  endif()
  string(APPEND summary " #${index} ${outcome} ${provenance};")
  if(NOT type STREQUAL "GeometricRelationship")
    string(APPEND failed "\n  #${index}: a ${type}, not a relationship")
  elseif(NOT outcome STREQUAL "parametric" OR NOT provenance STREQUAL "read")
    string(SUBSTRING "${note}" 0 1500 note)
    string(APPEND failed "\n  #${index}: ${outcome}, its inputs ${provenance}, not read: ${note}")
  endif()
endforeach()
foreach(index IN LISTS wanted)
  list(FIND seen "${index}" at)
  if(at EQUAL -1)
    string(APPEND failed "\n  no item #${index} in the report")
  endif()
endforeach()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}\n  trace:\n  ${trace}")
endif()
message("${label}: ok (${summary} )")
