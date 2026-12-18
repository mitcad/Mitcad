# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The feature history of the reporter's part of GitHub mitcad/Mitcad#1529
# (mitcad#4551, mitcad#4797, mitcad#5234; never committed): a sheet metal
# bracket whose tree has Russian default names, in `github-1529/` under
# MITCAD_MITCAD_REPORTED, found by its content id (the first 8 hex digits
# of its SHA-256). Imported with mitcad-cli import-sldprt --check --report:
#
# - its "feature history:" line: its base flange of a contour with four
#   bends and its edge flange (sheet metal 2), its two fillets, its three
#   hole wizard holes and its two cuts translated (the second blind with
#   its depth linked to the sheet's thickness, see below), its sketches
#   each read with its plane; the history replayed, its result the stored
#   bodies;
# - its report: the same counts, read and translated, and the history
#   replayed.
#
# Prints whether it read the part (with its line) or skipped it; on a
# failure the import's whole output and its standard error, so that the
# line, the notes of the features not translated, the replay's row per item
# and (with the import's traces set) where the replay first lacks the
# stored body's material show. Skipped when the variable is not set or the folder
# holds no such part.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P sldprt-history-reported-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "sldprt-history-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(part_id "4a592255")

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "sldprt history reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB candidates LIST_DIRECTORIES false "${reported}/github-1529/*.sldprt" "${reported}/github-1529/*.SLDPRT")
set(part "")
foreach(candidate IN LISTS candidates)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL part_id)
    set(part "${candidate}")
    break()
  endif()
endforeach()
if(part STREQUAL "")
  message(STATUS "sldprt history reported: skipped (no part ${part_id} in ${reported}/github-1529)")
  return()
endif()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
set(report "${WORK}/report.json")
execute_process(COMMAND "${CLI}" import-sldprt "${part}" --check --report "${report}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
string(REGEX MATCH "feature history: [^\n]*" line "${out}")
message(STATUS "sldprt history reported: read the part ${part_id}: ${line}")
if(NOT status EQUAL 0)
  message(FATAL_ERROR "import-sldprt failed (${status}):\n${out}${err}")
endif()

# The line as the reader gives it now (mitcad#5234; mitcad#4797 gave
# "extrude 1/2, ...; not replayed: features that change the bodies are not
# translated yet"): every feature translated, the history replayed and its
# result the stored bodies. The edge flange stands on the top wall's side
# edge (its bend along the wall, bent from the end of the sheet's width)
# and is read; its profile sketch and its bend are its own. The second cut
# (a 40 mm square opening with 2 mm corner arcs through the 1.2 mm top
# wall, from its sketch on the wall's outer face) is blind and keeps no
# depth of its own: its depth is linked to the sheet's thickness, which
# its first side's dimension record keeps (`design::linked_depth`); before,
# "its depth was not read". Its third hole (4 mm, 155 deep) is drilled at
# six points of one side wall's outer face through the opposite wall too:
# the sheet's hole goes on through the parallel panels it passes
# (`sheet::folded::cut::hole_cut`); before, it cut the first wall only and
# the replay was 90.478 mm3 (six bores) over the stored body.
set(counts "feature history: extrude 2/2, fillet 2/2, hole 3/3, sheet metal 2/2, sketch 3/3; ")
set(expected "${counts}replayed, its result is the stored bodies")
if(NOT line STREQUAL expected)
  # The counts first: a feature not translated is the reader's. A replay
  # that differs at its end only (the part keeps no history state after
  # each feature) does not name its item in the output: the import's
  # standard error follows it, which with MITCAD_IMPORT_TRACE and
  # MITCAD_IMPORT_TRACE_LACK set gives, after each item, the stored body's
  # material the replay lacks, and the replayed body's volume, area and
  # faces where the stored one replaces it.
  string(FIND "${line}" "${counts}" at)
  if(NOT at EQUAL 0)
    message(FATAL_ERROR "expected the counts \"${counts}\", got \"${line}\":\n${out}${err}")
  endif()
  message(FATAL_ERROR "expected \"${expected}\", got \"${line}\":\n${out}${err}")
endif()
if(out MATCHES "its depth was not read")
  message(FATAL_ERROR "a feature's depth was not read:\n${out}")
endif()

# The report: the same counts (the Rust reader's), read and translated.
if(NOT EXISTS "${report}")
  message(FATAL_ERROR "the import wrote no report:\n${out}")
endif()
file(READ "${report}" json)
foreach(triple "extrude=2=2" "fillet=2=2" "hole=3=3" "sheet metal=2=2" "sketch=3=3")
  string(REPLACE "=" ";" triple "${triple}")
  list(GET triple 0 kind)
  list(GET triple 1 wanted_read)
  list(GET triple 2 wanted_translated)
  string(JSON read ERROR_VARIABLE json_error GET "${json}" history counts "${kind}" read)
  string(JSON translated ERROR_VARIABLE json_error GET "${json}" history counts "${kind}" translated)
  if(NOT read STREQUAL wanted_read OR NOT translated STREQUAL wanted_translated)
    message(FATAL_ERROR "the report's ${kind}: ${translated}/${read}, not ${wanted_translated}/${wanted_read}")
  endif()
endforeach()
string(JSON replayed ERROR_VARIABLE json_error GET "${json}" history replayed)
if(NOT replayed STREQUAL "ON" AND NOT replayed STREQUAL "true")
  message(FATAL_ERROR "the report's history is not replayed (${replayed}):\n${out}")
endif()
