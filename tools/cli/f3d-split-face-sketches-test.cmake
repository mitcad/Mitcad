# SPDX-License-Identifier: MIT
# Sketches on a face split in two and on another sketch's profile
# (mitcad#4081): a corpus design of MITCAD_F3D_CORPUS or MITCAD_F3D_BACKUP
# (never committed), found by its content id (the first 8 hex digits of its
# SHA-256). A knob in the root component with a ring groove in its top, which
# splits the top into a disc inside the groove and a rim outside it, and a
# seal in a component of its own. Its sketch #18 is drawn on the disc (the
# file's record of the face: its point inside the groove) and its sketch #20,
# the seal's, on a profile of #18. Before, both came in on fixed planes ("its
# face was not found"): the sketch's points lie on both halves of the top,
# and a sketch's plane on a profile was not read.
#
# The design is imported with mitcad-cli import-f3d and saved: both items
# parametric with no fixed-plane note, #18 on the knob's face through the
# seal component's occurrence link, the face the one through the file's face
# point, and #20 on the same face with the same link (the plane of the sketch
# whose profile it is drawn on). #18's note names the knob's component and no
# occurrence: the root component has none (mitcad#4228). Skipped without the
# design.
#
#   cmake -DCLI=<mitcad-cli> -DWORK=<dir> -P f3d-split-face-sketches-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "f3d-split-face-sketches-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(label "split face sketches")
set(design_id "de8a0396")
set(design_bytes 745545)
# The face of the knob's top that the file's face point lies on, as the
# replay names it.
set(disc_face "F2:end(r{c9[c14,c10],c10[c9,c11],c11[c10,c12],c12[c11,c13],c13[c12,c14],c14[c13,c9]})#0")

# The design under the folders of MITCAD_F3D_CORPUS and MITCAD_F3D_BACKUP
# (each one folder or several separated by ':' or ';'); only files of its
# size are hashed.
set(design "")
foreach(variable MITCAD_F3D_CORPUS MITCAD_F3D_BACKUP)
  string(REPLACE ";" ":" folders "$ENV{${variable}}")
  string(REPLACE ":" ";" folders "${folders}")
  foreach(folder IN LISTS folders)
    if(NOT IS_DIRECTORY "${folder}" OR NOT design STREQUAL "")
      continue()
    endif()
    file(GLOB_RECURSE files LIST_DIRECTORIES false "${folder}/*.f3d")
    list(SORT files)
    foreach(f IN LISTS files)
      # (A name with a semicolon falls apart in the list: not looked at.)
      if(NOT EXISTS "${f}" OR IS_DIRECTORY "${f}")
        continue()
      endif()
      file(SIZE "${f}" size)
      if(NOT size EQUAL design_bytes)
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
endforeach()
if(design STREQUAL "")
  message("${label}: skipped (no design ${design_id} in MITCAD_F3D_CORPUS or MITCAD_F3D_BACKUP)")
  return()
endif()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
execute_process(
  COMMAND "${CLI}" import-f3d "${design}" --report "${WORK}/report.json"
          --save "${WORK}/design.mitcad"
  RESULT_VARIABLE rc OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT rc EQUAL 0)
  message(FATAL_ERROR "${label}: the import of ${design_id} failed (${rc}):\n${out}\n${err}")
endif()
file(READ "${WORK}/report.json" report)
file(READ "${WORK}/design.mitcad" saved)

# The saved features by uid.
string(JSON feature_count LENGTH "${saved}" features)
math(EXPR last_feature "${feature_count} - 1")
set(uids "")
foreach(k RANGE ${last_feature})
  string(JSON uid GET "${saved}" features ${k} uid)
  list(APPEND uids "${uid}")
endforeach()

# Per item: "<index>|<the note it must carry>".
set(items
  "18|on a face of "
  "20|on the plane of the sketch whose profile it is drawn on")
string(JSON item_count LENGTH "${report}" designs 0 items)
math(EXPR last_item "${item_count} - 1")
set(failed "")
set(planes "")
foreach(expected IN LISTS items)
  string(REPLACE "|" ";" parts "${expected}")
  list(GET parts 0 index)
  list(GET parts 1 wanted)
  set(at -1)
  foreach(i RANGE ${last_item})
    string(JSON n GET "${report}" designs 0 items ${i} index)
    if(n EQUAL index)
      set(at ${i})
      break()
    endif()
  endforeach()
  if(at LESS 0)
    string(APPEND failed "\n  #${index}: not in the report")
    continue()
  endif()
  string(JSON outcome GET "${report}" designs 0 items ${at} outcome)
  string(JSON note ERROR_VARIABLE no_note GET "${report}" designs 0 items ${at} note)
  if(no_note)
    set(note "")
  endif()
  if(NOT outcome STREQUAL "parametric")
    string(APPEND failed "\n  #${index}: ${outcome}, not parametric (${note})")
  endif()
  if(note MATCHES "fixed plane")
    string(APPEND failed "\n  #${index}: on a fixed plane (${note})")
  endif()
  string(FIND "${note}" "${wanted}" found)
  if(found LESS 0)
    string(APPEND failed "\n  #${index}: no note \"${wanted}\" (${note})")
  endif()
  # The knob's face is the root component's, which has no occurrence: the
  # note names none (mitcad#4228; it read "(its occurrence )").
  if(index EQUAL 18 AND note MATCHES "on a face of [^;(]*\\(its occurrence")
    string(APPEND failed "\n  #${index}: the note names an occurrence of the root component (${note})")
  endif()
  # The sketch's plane in the saved design: a face with a link.
  string(JSON feature ERROR_VARIABLE none GET "${report}" designs 0 items ${at} features 0)
  list(FIND uids "${feature}" k)
  if(none OR k LESS 0)
    string(APPEND failed "\n  #${index}: no sketch saved")
    continue()
  endif()
  string(JSON face ERROR_VARIABLE no_face GET "${saved}" features ${k} plane face)
  string(JSON link ERROR_VARIABLE no_link GET "${saved}" features ${k} plane_link)
  if(no_face OR no_link)
    string(APPEND failed "\n  #${index}: not on a face of another component")
    continue()
  endif()
  if(NOT face STREQUAL disc_face)
    string(APPEND failed "\n  #${index}: on face ${face}, not the one through the file's face point (${disc_face})")
  endif()
  list(APPEND planes "${face} ${link}")
endforeach()
list(REMOVE_DUPLICATES planes)
list(LENGTH planes plane_count)
if(failed STREQUAL "" AND NOT plane_count EQUAL 1)
  string(APPEND failed "\n  #18 and #20 not on one plane: ${planes}")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (#18 on the knob's face through the file's face point, #20 on its plane)")
