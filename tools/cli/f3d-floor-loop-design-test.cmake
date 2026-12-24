# SPDX-License-Identifier: MIT
# One import of one version of the floor-loop design, checked by the three
# tests that each imported it on their own (mitcad#5992): two versions of one
# design of MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS (never committed), found
# by their content ids (the first 8 hex digits of the file's SHA-256), each
# imported in about four minutes. Six ctests imported them: the floor loop
# roundings (mitcad#4960, the earlier version mitcad#5057), the mirror's
# features in timeline order (mitcad#4910, mitcad#4978, mitcad#5027) and
# the relationship sides read (mitcad#4985), each on both versions. Now
# each version is imported once, in one ctest of its own
# (cli.f3d_floor_loop_design.<content id>), and the three tests' checks run
# on that one import as its parts, each part the old test's script with its
# checks and its failure message:
#
#   f3d-floor-loop-roundings-test.cmake      cli.f3d_floor_loop_roundings
#   f3d-mirror-features-order-test.cmake     cli.f3d_mirror_features_order
#   f3d-relationship-sides-read-test.cmake   cli.f3d_relationship_sides_read
#
# A whole import takes four to five minutes, a third of it one rounding
# (Fillet44, item 191) and another third the 75 items before the first one
# the parts read. So the bundle checks import only what the parts read
# (`import-f3d --replay-items`, `replayed` below): each stretch of items
# starts at the sketch its first item needs, on the file's bodies before
# it, and the items between take the file's bodies. The documents the design
# refers to are left out too (--no-references: their items are none of the
# checked ones, and one version has them at hand and the other not), and the
# final bodies are not compared (--no-compare: no part reads it). With
# -DWHOLE=ON (cli.f3d_floor_loop_design_whole.<content id>, in the checks
# twice a day, tools/test-categories.tsv) the design is imported whole, with
# every check of the three tests. What only the whole import checks: the
# summary's counts of all 199 items, the first deviation at item 137 (that
# the items before it replay as the file's), Fillet44's outcome and its
# time, and the checked items on the replay's own bodies instead of the
# file's. The parts are told by WHOLE.
#
# The import runs with both traces the parts read
# (MITCAD_IMPORT_TRACE for the mirror's Extrude43 profile lines and its
# warning lines, MITCAD_TRACE_RELATIONSHIP_SIDES for the relationship
# sides): the import's report text (standard output) and its trace
# (standard error) go to files of their own, so the text the floor loop
# part reads is the report without the trace lines. The JSON report and
# the text (with the trace's warning lines) are kept beside the test as
# f3d-floor-loop-roundings-<content id>.json and .txt (the whole import's
# with -whole after the id), for the design's report table after a check.
# Every part runs even when an earlier one fails, and a failure names each
# failing part, its old test and its tickets. Skipped without the design.
#
# cmake -DCLI=<mitcad-cli> -DDESIGN=de7b8b9d|a9e82a9a [-DWHOLE=ON]
#       [-DWORK=<folder>] -P f3d-floor-loop-design-test.cmake
cmake_minimum_required(VERSION 3.24)

if(NOT DEFINED CLI OR NOT DEFINED DESIGN)
  message(FATAL_ERROR "f3d-floor-loop-design-test.cmake needs -DCLI=... -DDESIGN=...")
endif()
if(NOT DEFINED WORK)
  set(WORK "${CMAKE_CURRENT_BINARY_DIR}/f3d-floor-loop-design")
endif()

include("${CMAKE_CURRENT_LIST_DIR}/slow-steps.cmake")
if(NOT DEFINED WHOLE)
  set(WHOLE OFF)
endif()
if(WHOLE)
  set(label "f3d floor loop design, whole")
  set(variant "-whole")
  set(import_args "")
else()
  set(label "f3d floor loop design")
  set(variant "")
  # The items replayed: Extrude16 (79) with the extrusion and the chamfer
  # its sketch's edges come from; the tangent that does not hold (121), then
  # Extrude43 (125), Mirror3 (128) and Fillet34 (137) with the items
  # between; the first relationship (152) with the component it is in;
  # Extrude54 (169) with the split before it; the second relationship (196)
  # to the timeline's end.
  set(replayed "75-79,118-137,145-152,166-169,192-198")
  set(import_args --replay-items "${replayed}" --no-references --no-compare)
endif()
# Each version's size in bytes.
if(DESIGN STREQUAL "de7b8b9d")
  set(bytes 6695350)
elseif(DESIGN STREQUAL "a9e82a9a")
  set(bytes 6264862)
else()
  message(FATAL_ERROR "${label}: no design ${DESIGN} in this test (de7b8b9d or a9e82a9a)")
endif()

# The design under the folders of MITCAD_F3D_BACKUP and MITCAD_F3D_CORPUS
# (each one folder or several separated by ':' or ';').
string(REPLACE ";" ":" folders "$ENV{MITCAD_F3D_BACKUP}:$ENV{MITCAD_F3D_CORPUS}")
string(REPLACE ":" ";" folders "${folders}")
set(design "")
foreach(folder IN LISTS folders)
  if(NOT IS_DIRECTORY "${folder}" OR NOT design STREQUAL "")
    continue()
  endif()
  file(GLOB_RECURSE files LIST_DIRECTORIES false "${folder}/*.f3d")
  list(SORT files)
  foreach(f IN LISTS files)
    # (A name with a ';' is split by the list and a broken link has no
    # file: such entries are passed over, not sized.)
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
    if(id STREQUAL DESIGN)
      set(design "${f}")
      break()
    endif()
  endforeach()
endforeach()
if(design STREQUAL "")
  message("${label}: skipped (no ${DESIGN} in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS)")
  return()
endif()

set(work "${WORK}/${DESIGN}${variant}")
file(MAKE_DIRECTORY "${work}")
set(kept "${CMAKE_CURRENT_BINARY_DIR}/f3d-floor-loop-roundings-${DESIGN}${variant}")
set(stdout_file "${work}/out.txt")
set(trace_file "${work}/trace.txt")
execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_IMPORT_TRACE=1
                        MITCAD_TRACE_RELATIONSHIP_SIDES=1
                        "${CLI}" import-f3d "${design}" ${import_args} --report "${kept}.json"
  RESULT_VARIABLE code OUTPUT_FILE "${stdout_file}" ERROR_FILE "${trace_file}")

# The kept text: the report and the trace's warning lines after it (a ';'
# in a line splits it in two).
file(READ "${stdout_file}" out)
file(STRINGS "${trace_file}" warnings REGEX "warning: ")
string(REPLACE ";" "\n" warnings "${warnings}")
file(WRITE "${kept}.txt" "${out}\n${warnings}\n")
if(NOT code EQUAL 0)
  string(LENGTH "${out}" length)
  if(length GREATER 6000)
    math(EXPR from "${length} - 6000")
    string(SUBSTRING "${out}" ${from} -1 out)
  endif()
  message(FATAL_ERROR "${label}: mitcad-cli import-f3d of ${DESIGN} exited with ${code}\n${out}\n"
    "  the trace's warning lines:\n${warnings}\n  (the trace: ${trace_file})")
endif()

# Where the import's time went, in every run's output (the items of 1 s or
# more).
if(EXISTS "${kept}.json")
  file(READ "${kept}.json" report)
  mitcad_slow_items("${label}" "${report}")
endif()

# The parts: each check script, the ctest it was, and its tickets.
set(parts
  "f3d-floor-loop-roundings-test.cmake|cli.f3d_floor_loop_roundings|mitcad#4960, mitcad#5057"
  "f3d-mirror-features-order-test.cmake|cli.f3d_mirror_features_order|mitcad#4910, mitcad#4978, mitcad#5027"
  "f3d-relationship-sides-read-test.cmake|cli.f3d_relationship_sides_read|mitcad#4985")
set(failed "")
set(passed "")
foreach(part IN LISTS parts)
  string(REPLACE "|" ";" part "${part}")
  list(GET part 0 script)
  list(GET part 1 test)
  list(GET part 2 tickets)
  execute_process(COMMAND "${CMAKE_COMMAND}" "-DDESIGN=${DESIGN}" "-DTEXT=${kept}.txt"
                          "-DSTDOUT=${stdout_file}" "-DTRACE=${trace_file}"
                          "-DREPORT=${kept}.json" "-DWORK=${work}" "-DWHOLE=${WHOLE}"
                          -P "${CMAKE_CURRENT_LIST_DIR}/${script}"
    RESULT_VARIABLE part_code OUTPUT_VARIABLE part_out ERROR_VARIABLE part_out)
  string(STRIP "${part_out}" part_out)
  if(part_code EQUAL 0)
    message("${test} (${tickets}): ${part_out}")
    list(APPEND passed "${test}")
  else()
    string(APPEND failed "\n\n${test} (${tickets}) failed on ${DESIGN}:\n${part_out}")
  endif()
endforeach()
if(NOT failed STREQUAL "")
  if(passed STREQUAL "")
    set(passed "none")
  endif()
  list(JOIN passed ", " passed)
  message(FATAL_ERROR "${label}: FAIL (${DESIGN}; passed: ${passed})${failed}")
endif()
message("${label}: ok (${DESIGN}: the three parts on one import)")
