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
# of the bodies here) are printed.
#
# This script is a part of cli.f3d_floor_loop_design.<content id>
# (mitcad#5992): it no longer finds and imports the design itself (it was
# the ctests cli.f3d_relationship_sides_read_<content id>, one per
# version), f3d-floor-loop-design-test.cmake imports each version once with
# MITCAD_TRACE_RELATIONSHIP_SIDES (and MITCAD_IMPORT_TRACE) and runs it on
# that import: STDOUT is the import's standard output, TRACE its standard
# error, REPORT the JSON report. The design test skips without the design.
#
# cmake -DDESIGN=de7b8b9d|a9e82a9a -DSTDOUT=<output> -DTRACE=<trace>
#       -DREPORT=<JSON report> -P f3d-relationship-sides-read-test.cmake

if(NOT DEFINED DESIGN OR NOT DEFINED STDOUT OR NOT DEFINED TRACE OR NOT DEFINED REPORT)
  message(FATAL_ERROR
    "f3d-relationship-sides-read-test.cmake needs -DDESIGN=... -DSTDOUT=... -DTRACE=... -DREPORT=...")
endif()
set(label "f3d relationship sides read ${DESIGN}")
# The relationship items, by their place on the timeline.
set(wanted 152 196)

# The relationship-side trace's lines (on either stream), for a failure's
# message, each from where its trace's words begin.
set(trace "")
foreach(stream IN ITEMS "${STDOUT}" "${TRACE}")
  file(STRINGS "${stream}" lines REGEX "decode: relationship side|relationship side:")
  foreach(line IN LISTS lines)
    # (A ';' splits a line: its pieces after the first are passed over.)
    string(REGEX MATCH "(decode: relationship side|relationship side:).*" line "${line}")
    if(NOT line STREQUAL "")
      list(APPEND trace "${line}")
    endif()
  endforeach()
endforeach()
list(JOIN trace "\n  " trace)
string(SUBSTRING "${trace}" 0 8000 trace)
file(READ "${REPORT}" report)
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
