# SPDX-License-Identifier: MIT
# (The policies of 3.24: under an older CMake's defaults, CMP0054 OLD, the
# quoted "verified" below was read as the variable of that name, so Shell2's
# verified flag was never taken from the report.)
cmake_minimum_required(VERSION 3.24)
# A rounded inward shell whose inner faces the file stores as offsets with
# their approximations (mitcad#5236, after mitcad#5204): a design of
# MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS (never committed), found by its
# content id (the first 8 hex digits of its SHA-256). A cover of 15 items:
# Fillet6 (item 13) rounds a boss's end face, then Shell2 (item 14): 2 mm
# inside, rounded, one plane face removed.
#
# The stored wall's 139 faces include 34 inner faces stored as offsets of
# the body's faces by 2 mm, each with its approximation. 16 of these are
# 0.018 to 0.072 mm off (their fit tolerance), and two iso-parameter edges
# along them (approximated with their face's fit tolerance) ended 0.0165 mm
# from their vertices. So the wall was 0.30 % more volume than the exact
# 2 mm wall, and its state counted as not rebuilt. The reader now keeps each
# offset's definition beside its approximation. Where the approximation is
# farther off than the import's tolerance (0.01 mm) and lies at the offset's
# distance on one side, the converter makes the offset from its definition,
# and the edges along such a face lie on it: along offsets of B-splines
# (mitcad#5236), and along offsets of extrusions too, whose parameters in
# the file the converter now carries onto the extrusion it makes
# (mitcad#5259; before, those edges kept approximations up to 0.072 mm off
# their faces, and healing widened their tolerances to that).
#
# Fillet6 still falls back (mitcad#5055), so Shell2 runs on exactly the
# file's state after it and is now compared with the stored wall: the test
# expects Shell2 parametric, its inputs read and verified, and the final
# wall at its true volume (12 000 to 12 100 mm3), and the stored wall's
# edges on its offsets of extrusions within 0.01 mm of their faces (their
# largest tolerance after healing, from the stored bodies' build trace). It
# prints Shell2's outcome, inputs, change, faces' verdict, note, the stored
# wall's edge tolerances and the final bodies, on success too; on a failure
# also Shell2's lines of the import trace.
# Skipped when the design is not there.
#
# cmake -DCLI=<mitcad-cli> -P f3d-rounded-shell-offsets-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-rounded-shell-offsets-test.cmake needs -DCLI=...")
endif()

set(design_id "cb878d35")
set(bytes 630146)
set(label "f3d rounded shell offsets")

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

# The import trace (standard error) in a file of its own beside the test,
# read only where Shell2 is not as wanted; the report beside it as text
# (.txt) and as JSON (.json).
set(stem "${CMAKE_CURRENT_BINARY_DIR}/f3d-rounded-shell-offsets")
set(trace "${stem}.trace")
set(report_file "${stem}.json")
execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_IMPORT_TRACE=1 "${CLI}" import-f3d "${design}"
                        --report "${report_file}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_FILE "${trace}")
file(WRITE "${stem}.txt" "${out}")
if(NOT code EQUAL 0)
  file(SIZE "${trace}" trace_size)
  set(from 0)
  if(trace_size GREATER 4000)
    math(EXPR from "${trace_size} - 4000")
  endif()
  file(READ "${trace}" trace_end OFFSET ${from})
  message(FATAL_ERROR "${label}: mitcad-cli import-f3d exited with ${code}\n${out}\n  the trace's end:\n${trace_end}")
endif()
set(failed "")
if(NOT out MATCHES "15 timeline items: 13 parametric, 0 partial, 1 fallback, 1 skipped")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()

# Shell2 (item 14): its row, and from the JSON report whether it was
# verified, its inputs, its change against the file's, its faces' verdict
# and its note.
string(REGEX MATCH "\n +14 [^\n]*" row "${out}")
string(STRIP "${row}" row)
set(shell "")
set(verified "-")
file(READ "${report_file}" report)
string(JSON count ERROR_VARIABLE no_items LENGTH "${report}" designs 0 items)
if(no_items)
  set(count 0)
endif()
if(count GREATER 0)
  math(EXPR last "${count} - 1")
  foreach(i RANGE ${last})
    string(JSON name GET "${report}" designs 0 items ${i} name)
    if(NOT name STREQUAL "Shell2")
      continue()
    endif()
    string(JSON outcome GET "${report}" designs 0 items ${i} outcome)
    set(shell "outcome ${outcome}")
    foreach(key IN ITEMS verified input_provenance change_difference geometric_check geometric_deviation note)
      string(JSON value ERROR_VARIABLE missing GET "${report}" designs 0 items ${i} ${key})
      if(missing)
        set(value "-")
      endif()
      if(key STREQUAL "verified")
        set(verified "${value}")
      endif()
      string(APPEND shell ", ${key} ${value}")
    endforeach()
  endforeach()
endif()
if(shell STREQUAL "")
  set(shell "not in the import report")
endif()
string(REGEX MATCHALL "\n  body [^\n]*" bodies "${out}")
string(REPLACE "\n  " "\n    " bodies "${bodies}")

# Shell2 parametric with its inputs read, and verified against the file's
# wall (its state now rebuilt, the inner faces the exact offsets).
set(shell_ok TRUE)
if(NOT row MATCHES "Shell2" OR NOT row MATCHES "ShellFeature +parametric +-> F[0-9]+")
  set(shell_ok FALSE)
endif()
if(NOT shell MATCHES "input_provenance read")
  set(shell_ok FALSE)
endif()
if(NOT verified MATCHES "^(ON|TRUE|true)$")
  set(shell_ok FALSE)
endif()
# The final wall measured as a solid (about 12 050 mm3).
if(NOT bodies MATCHES " 120[0-9][0-9]\\.[0-9]+ mm3")
  string(APPEND failed "\n  the final wall's volume (expected 12 000 to 12 100 mm3):${bodies}")
endif()
# The stored wall's edges on its offsets of extrusions (mitcad#5259): the
# largest tolerance healing left them, from the stored bodies' build trace
# ("largest edge tolerance A mm, on N offsets of extrusions B mm"). With the
# file's parameters carried onto the extrusions, the iso-parameter edges lie
# on their exact faces, so within the import's 0.01 mm (up to 0.072 mm while
# they kept the file's approximations). (The trace's notes are separated by
# ';', which splits a line into the list's items.)
file(STRINGS "${trace}" built ENCODING UTF-8 REGEX "^brep build trace: .* offsets of extrusions ")
set(extrusion_edges "")
set(extrusion_tolerance "")
foreach(part IN LISTS built)
  if(part MATCHES "largest edge tolerance ([^ ]+) mm, on ([0-9]+) offsets of extrusions ([^ ]+) mm")
    set(all_edges "${CMAKE_MATCH_1}")
    set(extrusion_faces "${CMAKE_MATCH_2}")
    set(tolerance "${CMAKE_MATCH_3}")
    if(extrusion_tolerance STREQUAL "" OR tolerance GREATER extrusion_tolerance)
      set(extrusion_tolerance "${tolerance}")
      set(extrusion_edges "largest tolerance ${tolerance} mm on ${extrusion_faces} offsets of extrusions (${all_edges} mm of all its edges)")
    endif()
  endif()
endforeach()
if(extrusion_edges STREQUAL "")
  string(APPEND failed "\n  the stored wall's edges on offsets of extrusions: no such faces in the stored bodies' build trace")
elseif(extrusion_tolerance GREATER 0.01)
  string(APPEND failed "\n  the stored wall's edges on offsets of extrusions (expected within 0.01 mm): ${extrusion_edges}")
endif()
if(NOT shell_ok)
  string(SUBSTRING "${row}" 0 400 row)
  string(APPEND failed "\n  Shell2 (expected parametric, inputs read, verified): ${row}\n  Shell2 in the report: ${shell}")
  file(STRINGS "${trace}" traced ENCODING UTF-8 REGEX "^import: \\[[0-9.]+\\] Shell2[:;, ]" LIMIT_COUNT 60)
  # (Joined by line breaks as written; a ';' inside a line breaks it too.)
  string(REPLACE ";" "\n    " traced "${traced}")
  string(SUBSTRING "${traced}" 0 8000 traced)
  string(APPEND failed "\n  Shell2 in the import trace:\n    ${traced}")
endif()
if(NOT failed STREQUAL "")
  string(REGEX MATCHALL "\n +[0-9]+ [^\n]*(skipped|fallback|partial) [^\n]*" odd "${out}")
  foreach(r IN LISTS odd)
    string(STRIP "${r}" r)
    if(NOT r MATCHES "ComponentInsert")
      string(SUBSTRING "${r}" 0 400 r)
      string(APPEND failed "\n  not parametric: ${r}")
    endif()
  endforeach()
  string(REGEX MATCH "\n  replay: [^\n]*" replay "${out}")
  string(REGEX MATCH "modeling inputs: [^\n]*" inputs "${out}")
  string(APPEND failed "${replay}\n  ${inputs}\n  the stored wall's edges: ${extrusion_edges}\n  the final bodies:${bodies}")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (${row})\n  Shell2 in the report: ${shell}\n  the stored wall's edges: ${extrusion_edges}\n  the final bodies:${bodies}")
