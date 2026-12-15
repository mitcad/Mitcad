# SPDX-License-Identifier: MIT
# A strip 1 wide between two sides rounded with 0.5 along both its long
# edges, a full round, and the next rounding over it (mitcad#4762): a
# design of MITCAD_F3D_BACKUP (never committed), found by its content id
# (the first 8 hex digits of its SHA-256). Fillet9 (item 23) rounds the
# edges between Extrude7's end face and its sides in four places where the
# end face is a strip of 1; the kernel's fillet builds two quarter cylinders
# of one axis there, meeting along the strip's middle line, where the file
# has one half cylinder (87 faces against the file's 83). The join of faces
# on one surface after a fillet left them apart: the middle line ends where
# an earlier rounding's two tori meet, and the rule for a rounding's pieces
# whose contact changes face there (mitcad#4542) kept them apart. A line
# along the rounding is no such edge now (along_the_rounding in
# geometry/src/face_join.cpp): two of the four pairs are joined (85 faces).
# The merge of the other two builds a face that is not valid (its wires
# nest wrongly, or one is not closed: a face over the other side of the
# cylinder), so they stay apart; a follow-up of mitcad#4762 has them.
#
# Imported with mitcad-cli import-f3d: Fillet9 and Fillet10 (item 24)
# parametric and verified against the file's history, no item falling back
# or coming in partly, no item retried on the file's state, and the final
# body at most 155 faces against the file's 152 (160 with the four pairs
# apart). Skipped when the design is not there.
#
# cmake -DCLI=<mitcad-cli> -P f3d-full-round-strip-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-full-round-strip-test.cmake needs -DCLI=...")
endif()

set(label "f3d full round strip")
set(design_id "0974db2f")
set(bytes 327542)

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

set(design "")
foreach(f IN LISTS files)
  # (A name with a ';' is split by the list and a broken link has no file:
  # such entries are passed over, not sized.)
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
  message("${label}: skipped (${design_id} not in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS)")
  return()
endif()

execute_process(COMMAND "${CLI}" import-f3d "${design}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE out)
if(NOT code EQUAL 0)
  message(FATAL_ERROR "${label}: FAIL: mitcad-cli import-f3d exited with ${code}")
endif()
# A ';' in a row (a reason's text) would split it as a list below.
string(REPLACE ";" "," out "${out}")
set(failed "")
foreach(item IN ITEMS "23:Fillet9" "24:Fillet10")
  string(REPLACE ":" ";" item "${item}")
  list(GET item 0 index)
  list(GET item 1 name)
  string(REGEX MATCH "\n +${index} [^\n]*" row "${out}")
  string(STRIP "${row}" row)
  if(NOT row MATCHES "${name}" OR NOT row MATCHES " parametric +-> F[0-9]+[^\n]*\\(verified\\)")
    string(SUBSTRING "${row}" 0 400 row)
    string(APPEND failed "\n  ${name}: ${row}")
  endif()
endforeach()
string(REGEX MATCHALL "\n +[0-9]+ [^\n]*(fallback|partial) [^\n]*" odd "${out}")
foreach(r IN LISTS odd)
  string(STRIP "${r}" r)
  string(SUBSTRING "${r}" 0 400 r)
  string(APPEND failed "\n  not parametric: ${r}")
endforeach()
if(out MATCHES "\n +retry on state [0-9]+")
  string(REGEX MATCHALL "\n +[0-9]+ [^\n]*\n +retry on state [^\n]*" retried "${out}")
  string(APPEND failed "\n  retried:${retried}")
endif()
# The final body: at most 155 faces (two of Fillet9's four pairs joined;
# 160 with none), the file's 152 once all four are.
string(REGEX MATCH "the final bodies differ from those stored in the file[^\n]*" differ "${out}")
if(NOT differ STREQUAL "")
  if(differ MATCHES "Body1: ([0-9]+) faces against the file's 152")
    if(CMAKE_MATCH_1 GREATER 155)
      string(APPEND failed "\n  ${differ}")
    endif()
  else()
    string(APPEND failed "\n  ${differ}")
  endif()
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok")
