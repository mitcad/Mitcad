# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# A mirrored assembly and a profile centred on a wedge (mitcad#4256): a
# frame assembly of MITCAD_F3D_BACKUP (never committed), found by its
# content id (the first 8 hex digits of its SHA-256), with the five
# documents it inserts in the reference folder beside it
# (`<design> vN.refs/`). Its component mirror mirrors two occurrences of an
# inserted bearing assembly (a housing, and a bearing sub-assembly of six
# components) into a new component that is itself an assembly; one of its
# relationships centres a profile between two slanted faces of a part; two
# others pick faces of the mirrored components.
#
# Before, the mirror fell back to the stored bodies (its two occurrences
# were of two of the import's components, the copies made for occurrences
# arranged differently inside, and the new component held no bodies of its
# own), the centring was refused (its two faces are not parallel), and the
# two relationships had a side on fixed geometry (the mirrored faces a few
# micrometres from the file's frames): 20 parametric, 2 partial, 1
# fallback. Now the mirror comes in as a derive, a mirror and the copies
# taken out in each of the six new components with bodies, the centring as
# a center row on the plane that halves the faces' angle, the two sides on
# the mirrored faces. With the sets that move a part inside an inserted
# occurrence's copy (mitcad#4041), one of the two relationships on the
# mirrored bearings after a captured position also comes in.
#
# mitcad#4303: a captured position slides both bearing housings and the
# threaded rods in them 20.13 mm along their profiles (a direction every
# row on them leaves free); the next relationship puts a mirrored bearing
# on a moved rod, and the file's solve at the one after it has them all
# back where they were before the captured position. Before, one of the
# two relationships putting the mirrored bearings on the rods was left out
# (it moved its bearing 20.13 mm from where it ends) and the rods ended
# 20.13 mm from where the file has them; now that item comes in with a
# captured position putting the five occurrences back, and both
# relationships come in: 26 parametric, 24 skipped, 38 of 38 rows.
# Skipped when the design is not there.
#
# With WORK (mitcad#5920: 82 to 117 s in the bundle checks), the import's
# report and trace are written there and its items of 1 s or more, the
# trace's steps of 5 s or more and what the copies of the other documents
# evaluated and took are printed, where its time goes.
#
# cmake -DCLI=<mitcad-cli> [-DWORK=<folder>] -P f3d-mirrored-assembly-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-mirrored-assembly-test.cmake needs -DCLI=...")
endif()

set(design_id "d226acb2")
set(bytes 1694919)
set(label "f3d mirrored assembly")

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

set(report_arguments "")
if(DEFINED WORK)
  file(MAKE_DIRECTORY "${WORK}")
  set(report_arguments --report "${WORK}/report.json")
  set(ENV{MITCAD_IMPORT_TRACE} 1)
endif()
string(TIMESTAMP began "%s" UTC)
execute_process(COMMAND "${CLI}" import-f3d "${design}" ${report_arguments}
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE err)
string(TIMESTAMP ended "%s" UTC)
if(DEFINED WORK)
  unset(ENV{MITCAD_IMPORT_TRACE})
  math(EXPR wall "${ended} - ${began}")
  message("${label}: imported in ${wall} s of the wall clock")
  file(WRITE "${WORK}/trace.log" "${err}")
  include("${CMAKE_CURRENT_LIST_DIR}/slow-steps.cmake")
  if(EXISTS "${WORK}/report.json")
    file(READ "${WORK}/report.json" report)
    mitcad_slow_items("${label}" "${report}")
  endif()
  mitcad_slow_trace_steps("${label}" "${WORK}/trace.log")
endif()
if(NOT code EQUAL 0)
  message(FATAL_ERROR "${label}: the import of ${design_id} failed (${code}):\n${out}\n${err}")
endif()

set(failed "")
if(NOT out MATCHES "documents referred to: 5 linked from their files, 0 not")
  string(REGEX MATCH "documents referred to:[^\n]*" found "${out}")
  string(APPEND failed "\n  the documents: ${found}")
endif()
if(NOT out MATCHES "50 timeline items: 26 parametric, 0 partial, 0 fallback, 24 skipped")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" found "${out}")
  string(APPEND failed "\n  the summary: ${found}")
endif()
if(NOT out MATCHES "relationships: 18 constraint sets, 38 of 38 constraints as rows \\(0 sides on fixed geometry")
  string(REGEX MATCH "relationships:[^\n]*" found "${out}")
  string(APPEND failed "\n  the relationships: ${found}")
endif()
foreach(item MirrorComponent1 GeometricRelationship6 GeometricRelationship12
    GeometricRelationship13 GeometricRelationship15 GeometricRelationship16)
  if(NOT out MATCHES "${item} +[A-Za-z]+ +parametric")
    string(REGEX MATCH "[^\n]*${item} [^\n]*" found "${out}")
    string(APPEND failed "\n  ${item}: ${found}")
  endif()
endforeach()
# mitcad#4303: the file puts the two bearing housings, the two rods and
# the first mirrored bearing back where they were before the captured
# position at GeometricRelationship13.
if(NOT out MATCHES "GeometricRelationship13 +[A-Za-z]+ +parametric[^\n]*puts 5 occurrences back")
  string(REGEX MATCH "[^\n]*GeometricRelationship13 [^\n]*" found "${out}")
  string(APPEND failed "\n  the occurrences put back: ${found}")
endif()
# The mirror's three features in each of the six new components with
# bodies.
string(REGEX MATCHALL "MirrorComponent1 \\(mirror\\): ok" mirrors "${out}")
list(LENGTH mirrors count)
if(NOT count EQUAL 6)
  string(APPEND failed "\n  the mirror features: ${count} of 6")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: ${design_id}:${failed}")
endif()
message("${label}: ${design_id}: the mirrored assembly, the centring on the wedge and the sides on mirrored faces in")
