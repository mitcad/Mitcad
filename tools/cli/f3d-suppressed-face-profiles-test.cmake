# SPDX-License-Identifier: MIT
# Two extrusions suppressed in the file, each of a face of the lid that no
# state of the file holds (W-167): items #126 and #127 of a design of
# MITCAD_F3D_CORPUS or MITCAD_F3D_BACKUP (never committed), named by its
# content id. The file names two different faces, 2 of operation 510 and 24
# of operation 511, and both items came in on the same region of the last
# sketch before them, which neither names. Neither may: an item comes in on
# the face its name gives, its inputs read, or stays out and says why.
#
# Item #129, suppressed through an item it depends on, joins to what those two
# add. While one of them stays out it may touch no body and stay out for that
# reason alone; with both in it has to come in (W-194).
#
# It prints how each came in and the trace's lines on the two names: the
# item whose operation each is, and the replay's faces that are the one it
# made by that name (W-301), or the side faces it named where none is.
#
# This is the `check script:` of the design's row,
# tools/cli/f3d-designs/7b638e0c.txt (mitcad#6053): it reads the report and
# the trace of the one import f3d.slow_designs.7b638e0c makes of it.
#
# cmake -DREPORT=<the import's JSON report> -DTRACE=<its standard error>
#       -P f3d-suppressed-face-profiles-test.cmake

cmake_minimum_required(VERSION 3.21)

if(NOT DEFINED REPORT OR NOT DEFINED TRACE)
  message(FATAL_ERROR "f3d-suppressed-face-profiles-test.cmake needs -DREPORT=... -DTRACE=...")
endif()

set(label "f3d suppressed face profiles")
file(READ "${REPORT}" report)
set(failed "")
set(seen 0)
set(one_out FALSE)
string(JSON count LENGTH "${report}" designs 0 items)
math(EXPR last "${count} - 1")
foreach(i RANGE ${last})
  string(JSON index GET "${report}" designs 0 items ${i} index)
  if(NOT index MATCHES "^(126|127|129)$")
    continue()
  endif()
  math(EXPR seen "${seen} + 1")
  string(JSON outcome GET "${report}" designs 0 items ${i} outcome)
  string(JSON provenance ERROR_VARIABLE missing GET "${report}" designs 0 items ${i} input_provenance)
  if(missing)
    set(provenance "not given")
  endif()
  string(JSON note ERROR_VARIABLE missing GET "${report}" designs 0 items ${i} note)
  if(missing)
    set(note "none")
  endif()
  message("${label}: #${index}: ${outcome}, inputs ${provenance}; note: ${note}")
  if(index EQUAL 129)
    set(join_outcome "${outcome}")
    set(join_note "${note}")
    continue()
  endif()
  if(NOT outcome STREQUAL "parametric")
    set(one_out TRUE)
  endif()
  if(outcome STREQUAL "parametric")
    if(NOT provenance STREQUAL "read" OR note MATCHES "the sketch is the last one before it")
      string(APPEND failed "\n  #${index} is parametric, but not on the face the file names")
    endif()
  elseif(NOT note MATCHES "its definition did not come in: ")
    string(APPEND failed "\n  #${index} stays out and does not say why")
  endif()
endforeach()
if(NOT seen EQUAL 3)
  string(APPEND failed "\n  ${seen} of the items #126, #127 and #129 in the report")
elseif(NOT join_outcome STREQUAL "parametric")
  if(NOT one_out)
    string(APPEND failed "\n  #129 stays out with #126 and #127 in")
  elseif(NOT join_note MATCHES "its definition did not come in: the extrusion does not touch any participant body")
    string(APPEND failed "\n  #129 stays out for another reason than the bodies #126 and #127 leave out")
  endif()
endif()
file(STRINGS "${TRACE}" lines REGEX "face by its side face name (2 .510.|24 .511.)")
list(REMOVE_DUPLICATES lines)
foreach(line IN LISTS lines)
  message("${label}: ${line}")
endforeach()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}:${failed}")
endif()
