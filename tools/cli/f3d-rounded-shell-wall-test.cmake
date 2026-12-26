# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# A rounded inward shell whose wall the file stores with a face the other
# way round (mitcad#5204, after mitcad#5056; port patch 5056): a design of
# MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS (never committed), found by its
# content id (the first 8 hex digits of its SHA-256). A cover of 15 items:
# a boss's end face rounded with 25 where the rounding's contact line folds
# over (Fillet6, item 13), then Shell2 (item 14): 2 mm inside, rounded, one
# plane face removed.
#
# Fillet6 still falls back (its three-sided piece lies 0.067 mm off the
# file's, mitcad#5055), so the replay goes on from the file's own state
# after it, and Shell2 runs on exactly the body the file shelled. Port patch
# 5056 builds that wall: valid, the file's 139 faces, 296 edges and 156
# vertices, every inner face 2 mm from the body, 12 055.20 mm3. The file's
# stored wall has a face stored the other way round from its neighbours, so
# its volume as built read 15 072.9 mm3 (its area 12 350.0 mm2 against the
# replay's 12 354.2) and the replay's wall could not pair with it. Its
# B-spline inner faces are themselves 1.99 to 2.06 mm from the body (the
# file's approximation of the offset, up to 0.06 mm off the replay's). The
# stored bodies are now healed again with the faces of each shell oriented
# alike where the check finds them so (geometry.brep_import_misoriented_face),
# and the wall is compared by its own volume.
#
# The final wall is measured as a solid (not 15 072.9 mm3 as its faces
# stood) and Shell2 is parametric with its inputs read. Since mitcad#5236 the
# stored wall's inner faces are the exact offsets and Shell2 is verified:
# f3d-rounded-shell-offsets-test.cmake checks that. It was the test
# cli.f3d_rounded_shell_offsets, which imported the design a second time;
# since mitcad#6053 it runs here as a child `cmake -P` on this import, also
# where this check failed.
#
# The design is imported as it was reported, with the document it inserts
# (mitcad#6179; from mitcad#6053 until the document's two suppressed
# roundings were fast, mitcad#6069 and mitcad#6082, without it), and every
# item's outcome is asked for: 13 of the 15 parametric, Fillet6 a fallback,
# the component insert (no geometry) skipped.
#
# Another 110 s went to the import trace's own cut of the final wall by the
# stored one: its 4 s limit did not stop the geometry kernel's boolean. Since
# mitcad#6181 a boolean is given up once it is to stop, but this cut always
# ran to the end of its time and then on beside the comparison, 15 to 20 s of
# a loaded check for no piece told. The import now measures the bodies first
# and cuts none that lie within 0.01 mm of each other, as these walls do
# (0.006 mm; mitcad#6589): the trace says so, and the final bodies' comparison
# ends within a minute. That a cut stops at its time is tested by
# cli.f3d_rounded_shell_wall_cut (the kernel's own cut of these walls),
# core.bridge (test_booleans_given_up) and mitcad-import-replay's
# trace_cut_tests.
# The two walls are written (MITCAD_IMPORT_DUMP_FINAL) for cli.f3d_rounded_shell_wall_cut,
# which runs that cut on them and prints the step it runs on in.
#
# The test prints the import's slow steps, Shell2's outcome, how its inputs
# were read, its change against the file's, what its faces said, its note and
# the final body's deviation from the file's, on success too; where Shell2 is
# otherwise, its lines of the import trace as well. Skipped when the design is
# not there.
#
# cmake -DCLI=<mitcad-cli> -P f3d-rounded-shell-wall-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-rounded-shell-wall-test.cmake needs -DCLI=...")
endif()
include("${CMAKE_CURRENT_LIST_DIR}/slow-steps.cmake")

set(design_id "cb878d35")
set(bytes 630146)
set(label "f3d rounded shell wall")
set(stem "${CMAKE_CURRENT_BINARY_DIR}/f3d-rounded-shell-wall")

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

# The import trace (standard error) in a file of its own beside the test
# (its working directory); the report beside it as text (.txt) and as JSON
# (.json), for the whole item table after a bundle check.
set(trace "${stem}.trace")
set(report_file "${stem}.json")
mitcad_slow_steps_env(traced_run IMPORT)
execute_process(COMMAND ${traced_run} "MITCAD_IMPORT_DUMP_FINAL=${stem}-final"
                        "${CLI}" import-f3d "${design}" --report "${report_file}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_FILE "${trace}")
file(WRITE "${stem}.txt" "${out}")
if(NOT code EQUAL 0)
  # The end of the trace, where the import stopped.
  file(SIZE "${trace}" trace_size)
  set(from 0)
  if(trace_size GREATER 4000)
    math(EXPR from "${trace_size} - 4000")
  endif()
  file(READ "${trace}" trace_end OFFSET ${from})
  message(FATAL_ERROR "${label}: mitcad-cli import-f3d exited with ${code}\n${out}\n  the trace's end:\n${trace_end}")
endif()
mitcad_slow_steps("${label}" "${trace}")

# The offsets' check of the same import.
execute_process(COMMAND "${CMAKE_COMMAND}" "-DTEXT=${stem}.txt" "-DREPORT=${report_file}" "-DTRACE=${trace}"
                        -P "${CMAKE_CURRENT_LIST_DIR}/f3d-rounded-shell-offsets-test.cmake"
  RESULT_VARIABLE offsets_code OUTPUT_VARIABLE offsets_out ERROR_VARIABLE offsets_out)
string(STRIP "${offsets_out}" offsets_out)
message("${offsets_out}")

set(failed "")
if(NOT offsets_code EQUAL 0)
  string(APPEND failed "\n  the stored offsets (formerly cli.f3d_rounded_shell_offsets; mitcad#5236, mitcad#5259): the lines above")
endif()
if(NOT out MATCHES "15 timeline items: 13 parametric, 0 partial, 1 fallback, 1 skipped")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()

# Fillet6 (item 13) falls back (mitcad#5055): Shell2 then runs on the file's
# own state after it.
string(REGEX MATCH "\n +13 [^\n]*" fillet "${out}")
string(STRIP "${fillet}" fillet)
if(NOT fillet MATCHES "Fillet6" OR NOT fillet MATCHES " fallback ")
  string(SUBSTRING "${fillet}" 0 400 fillet)
  string(APPEND failed "\n  Fillet6 (expected a fallback until mitcad#5055): ${fillet}")
endif()

# The trace's cut of the final wall by the stored one: not made, as the two
# were measured to lie within 0.01 mm of each other, in the trace's words
# (mitcad#6589), and the comparison of the design's final bodies (the last one
# of the trace) within a minute on the trace's clock (mitcad#6181). It took
# 115 s when the cut ran on.
file(STRINGS "${trace}" cuts ENCODING UTF-8 REGEX "^import: F[0-9]+[.]b[0-9]+: material only in ")
string(REPLACE ";" "," cuts "${cuts}")
string(FIND "${cuts}" "import: F" last_cut REVERSE)
if(last_cut EQUAL -1)
  string(APPEND failed "\n  the trace does not say whether it cut the final wall by the stored one")
else()
  string(SUBSTRING "${cuts}" ${last_cut} 600 cut)
  message("${label}: ${cut}")
  if(NOT cut MATCHES "not known: the bodies' surfaces lie within 0\\.00[0-9]+ mm of each other")
    string(APPEND failed "\n  the final wall was not measured to lie within 0.01 mm of the stored one (mitcad#6589): ${cut}")
  endif()
endif()
file(STRINGS "${trace}" compared ENCODING UTF-8
  REGEX "^import: \\[[0-9.]+\\] (comparing the final bodies|the final bodies' rows made)")
string(REGEX REPLACE ".*\\[([0-9]+)[.0-9]*\\] comparing the final bodies.*" "\\1" compare_from "${compared}")
string(REGEX REPLACE ".*\\[([0-9]+)[.0-9]*\\] the final bodies' rows made.*" "\\1" compare_to "${compared}")
if(NOT compare_from MATCHES "^[0-9]+$" OR NOT compare_to MATCHES "^[0-9]+$")
  string(APPEND failed "\n  the trace does not tell when the final bodies were compared: ${compared}")
else()
  math(EXPR compare_seconds "${compare_to} - ${compare_from}")
  message("${label}: the final bodies compared in ${compare_seconds} s")
  # (On a slower machine MITCAD_TEST_TIME_SCALE, a whole number, lengthens it.)
  set(compare_limit 60)
  if("$ENV{MITCAD_TEST_TIME_SCALE}" MATCHES "^[1-9][0-9]*$")
    math(EXPR compare_limit "${compare_limit} * $ENV{MITCAD_TEST_TIME_SCALE}")
  endif()
  if(compare_seconds GREATER compare_limit)
    string(APPEND failed "\n  the final bodies' comparison took ${compare_seconds} s (at most ${compare_limit})")
  endif()
endif()

# Shell2 (item 14): its row, and from the JSON report its inputs, its
# change against the file's, its faces' verdict and its note.
string(REGEX MATCH "\n +14 [^\n]*" row "${out}")
string(STRIP "${row}" row)
set(shell "")
file(READ "${report_file}" report)
mitcad_slow_items("${label}" "${report}")
string(JSON count ERROR_VARIABLE no_items LENGTH "${report}" designs 0 items)
if(no_items)
  set(count 0)
endif()
if(count GREATER 0)
  math(EXPR last "${count} - 1")
  foreach(i RANGE ${last})
    string(JSON name GET "${report}" designs 0 items ${i} name)
    string(JSON outcome GET "${report}" designs 0 items ${i} outcome)
    # Every item's outcome: the insert (the first) builds nothing, Fillet6
    # falls back (mitcad#5055), the rest are parametric.
    set(expected parametric)
    if(i EQUAL 0)
      set(expected skipped)
    elseif(name STREQUAL "Fillet6")
      set(expected fallback)
    endif()
    if(NOT outcome STREQUAL expected)
      string(APPEND failed "\n  ${name}: ${outcome}, expected ${expected}")
    endif()
    if(NOT name STREQUAL "Shell2")
      continue()
    endif()
    set(shell "outcome ${outcome}")
    foreach(key IN ITEMS verified input_provenance change_difference geometric_check geometric_deviation note)
      string(JSON value ERROR_VARIABLE missing GET "${report}" designs 0 items ${i} ${key})
      if(missing)
        set(value "-")
      endif()
      string(APPEND shell ", ${key} ${value}")
    endforeach()
    string(JSON deviation ERROR_VARIABLE no_deviation GET "${report}" designs 0 items ${i} deviation)
    if(NOT no_deviation)
      string(APPEND shell ", deviating result ${deviation}")
    endif()
  endforeach()
endif()
if(shell STREQUAL "")
  set(shell "not in the import report")
endif()
# The final body against the file's (its volume and surface deviation).
string(REGEX MATCHALL "\n  body [^\n]*" bodies "${out}")
string(REPLACE "\n  " "\n    " bodies "${bodies}")

# Shell2 is parametric with its inputs read. Whether it is verified is the
# offsets' check: since mitcad#5236 it is (the stored wall rebuilt, its
# inner faces the exact offsets). This check prints it.
set(shell_ok TRUE)
if(NOT row MATCHES "Shell2" OR NOT row MATCHES "ShellFeature +parametric +-> F[0-9]+")
  set(shell_ok FALSE)
endif()
if(NOT shell MATCHES "input_provenance read")
  set(shell_ok FALSE)
endif()
# The final wall measured as a solid (about 12 050 to 12 090 mm3), not as
# its faces stood in the file (15 073 mm³, one face the other way round).
if(NOT bodies MATCHES " 120[0-9][0-9]\\.[0-9]+ mm3")
  string(APPEND failed "\n  the final wall's volume (expected 12 000 to 12 100 mm3):${bodies}")
endif()
if(NOT shell_ok)
  string(SUBSTRING "${row}" 0 400 row)
  string(APPEND failed "\n  Shell2: ${row}\n  Shell2 in the report: ${shell}")
  file(STRINGS "${trace}" traced ENCODING UTF-8 REGEX "^import: \\[[0-9.]+\\] Shell2[:;, ]" LIMIT_COUNT 60)
  # (Joined by line breaks as written; a ';' inside a line breaks it too.)
  string(REPLACE ";" "\n    " traced "${traced}")
  string(SUBSTRING "${traced}" 0 8000 traced)
  string(APPEND failed "\n  Shell2 in the import trace:\n    ${traced}")
endif()
if(NOT failed STREQUAL "")
  # What explains it: the items that are not parametric (the insert aside,
  # which builds nothing), the replay's words and the final bodies.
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
  string(APPEND failed "${replay}\n  ${inputs}\n  the final bodies:${bodies}")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (${row})\n  Shell2 in the report: ${shell}\n  the final bodies:${bodies}")
