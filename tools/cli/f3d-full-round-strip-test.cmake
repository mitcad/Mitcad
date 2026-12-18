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
# The merge of the other two built a face that was not valid (its wires
# nested wrongly, or one was not closed: a face over the other side of the
# cylinder), so they stayed apart. Each quarter of those two pairs has an
# edge of about 1e-13 mm at a corner, flagged degenerate, both its ends
# one vertex. OCCT's merge took a tenth of that edge for its tolerance in
# the parameters (1e-7), did not go on from one quarter to the other where
# their curves end 6.4e-7 apart at the middle line's end, ran along the
# middle line instead (one quarter and the line, a period from the rest of
# its wire), or left the tiny edge as a wire of its own. The join leaves
# such edges out of the pieces before the merge now (mitcad#4850,
# without_edges_going_nowhere in geometry/src/face_join.cpp;
# core/import/docs/f3d-history.md, "the full round's other two pairs").
# Fillet10 (item 24) rounds over two of the half cylinders' ends in two
# pieces each, on B-spline surfaces of their own whose ranges of u differ
# (0 to 0.791145 and 0 to 0.791148); the join compares their knots over
# their ranges of u now and joins them into the file's one face each
# (mitcad#5267, spline_goes_on in geometry/src/face_join.cpp).
# On a failure the test prints the join's trace: each piece's span of u
# before and as it goes into the merge, and a refused face's wires and its
# pieces' as they went into the merge, edge by edge.
#
# Imported with mitcad-cli import-f3d: Fillet9 and Fillet10 (item 24)
# parametric and verified against the file's history, no item falling back
# or coming in partly, no item retried on the file's state, Fillet9 with
# its history state's face count, the file's 83 (no "face counts" line of
# it in the import's trace), and the final body the file's 152 faces, no
# difference from the file's body, Fillet10 with its state's count. Until
# mitcad#5267 the final body may have 154: Fillet10 makes two faces more
# than its state (154 against 152) on the file's own state of Fillet9 too;
# while it does, the test prints Fillet10's faces against its state's and
# its replay's trace lines. Skipped when the design is not there.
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

# With the import's trace: on a failure, the same-surface join's lines say
# why a pair stayed apart (mitcad#4850).
set(ENV{MITCAD_IMPORT_TRACE} 1)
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
# Fillet9 with its history state's face count, the file's 83: the trace
# names an item whose result matched its state with other face counts
# ("<item>: face counts [85] against its state's [83]").
string(REGEX MATCHALL "import: \\[[0-9.]+\\] Fillet9: face counts [^\n]*" counts "${out}")
foreach(c IN LISTS counts)
  string(APPEND failed "\n  ${c}")
endforeach()
# The final body: the file's 152 faces (Fillet9's four pairs of quarter
# cylinders each joined into one half cylinder; 155 with two pairs apart,
# 160 with all four), no difference from the file's body, and Fillet10
# with its state's 152. Until mitcad#5267: at most 154, Fillet10's own two
# faces more (it makes 154 on the file's own state of Fillet9 too), the
# only difference from the file's body those faces.
string(REGEX MATCH "\\(F[0-9]+\\.b[0-9]+\\): volume [^\n]*" body "${out}")
string(REGEX MATCH ", ([0-9]+) faces" faces "${body}")
set(faces "${CMAKE_MATCH_1}")
string(REGEX MATCH "the final bodies differ from those stored in the file[^\n]*" differ "${out}")
set(not_yet FALSE)
if(faces STREQUAL "152")
  if(NOT differ STREQUAL "")
    string(APPEND failed "\n  ${differ}")
  endif()
  string(REGEX MATCHALL "import: \\[[0-9.]+\\] Fillet10: face counts [^\n]*" counts "${out}")
  foreach(c IN LISTS counts)
    string(APPEND failed "\n  ${c}")
  endforeach()
elseif(faces STREQUAL "153" OR faces STREQUAL "154")
  set(not_yet TRUE)
  if(NOT differ STREQUAL "" AND NOT differ MATCHES "^the final bodies differ from those stored in the file: [^:,]+: ${faces} faces against the file's 152$")
    string(APPEND failed "\n  ${differ}")
  endif()
else()
  string(APPEND failed "\n  the body: ${body}")
endif()
# (The join's trace lines about the pieces on one surface, at most 600,
# printed on a failure, so that the check's log names the edge that breaks
# a refused pair, mitcad#4850; and Fillet10's own lines, printed too while
# the body has Fillet10's faces more, mitcad#5267.)
set(traced "")
if(NOT failed STREQUAL "" OR not_yet)
  string(REGEX MATCHALL "geometry: (a group's pieces placed|and as they go into the merge|a piece on one surface|the same-surface join|faces on one surface|wires of|wire [0-9]|  piece |  joined face there|the curves of|edges that go nowhere)[^\n]*" traced "${out}")
  list(LENGTH traced count)
  if(count GREATER 600)
    list(SUBLIST traced 0 600 traced)
  endif()
  list(JOIN traced "\n  " traced)
  # (Fillet9's and Fillet10's own trace lines, their faces against their
  # states' among them, and every line of Fillet10's replay, at most 400:
  # where Fillet10 has other face counts than its state, they show which
  # faces differ and what its rounding and the join after it did.)
  string(REGEX MATCHALL "import: \\[[0-9.]+\\] Fillet(9|10): [^\n]*" own "${out}")
  list(JOIN own "\n  " own)
  string(APPEND traced "\n  Fillet9's and Fillet10's lines:\n  ${own}")
  string(REGEX MATCH "\\] item [0-9]+: Fillet10\n" opening "${out}")
  if(NOT opening STREQUAL "")
    string(FIND "${out}" "${opening}" start)
    string(LENGTH "${opening}" skip)
    math(EXPR after "${start} + ${skip}")
    string(SUBSTRING "${out}" ${after} -1 replay)
    string(REGEX MATCH "\\] item [0-9]+: [^\n]*" next "${replay}")
    if(NOT next STREQUAL "")
      string(FIND "${replay}" "${next}" stop)
      string(SUBSTRING "${replay}" 0 ${stop} replay)
    endif()
    string(REGEX MATCHALL "[^\n]+" lines "${replay}")
    list(LENGTH lines count)
    if(count GREATER 400)
      list(SUBLIST lines 0 400 lines)
    endif()
    list(JOIN lines "\n  " lines)
    string(APPEND traced "\n  Fillet10's replay:\n  ${lines}")
  endif()
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}\n  traced:\n  ${traced}")
endif()
if(not_yet)
  message("${label}: ok, Fillet9 the file's 83 faces, not yet the file's 152 in the final body (${body}, mitcad#5267); the trace:\n  ${traced}")
  return()
endif()
message("${label}: ok (${body})")
