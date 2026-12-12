# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# A Through All extrude with a second distance (GitHub mitcad/Mitcad#1533,
# mitcad#4407) on the reported .sc design (never committed): `github-1533/`
# under MITCAD_MITCAD_REPORTED, the design found by its content id (the
# first 8 hex digits of its SHA-256), copied into WORK, imported by
# mitcad-cli import-solidcraft and opened by mitcad-cli run with
# solidcraft_through_all_two_sides_reported.json. A format-55 design: a
# revolved body with a thread, a symmetric cut through all (Extrude1), a
# cut through all along the normal with a second distance of 10 mm the
# other way (Extrude2) and its mirrored copy (Mirror1). Checked:
# - the import reads Extrude2 as two sides, the first through all and the
#   second its distance, the feature parametric;
# - Extrude2 removes 19.249 mm3 from the body and Mirror1 19.250, as the
#   file's own program measures them (one side alone removed 3.088 each),
#   within 0.01 mm3; every feature computes at the end.
# Skipped when the folder or the design is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P solidcraft-through-all-two-sides-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "solidcraft-through-all-two-sides-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(design_id "89961bed") # the reported .sc design

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-1533")
  message(STATUS "solidcraft through all two sides reported: skipped (MITCAD_MITCAD_REPORTED/github-1533 is not there)")
  return()
endif()
file(GLOB_RECURSE candidates LIST_DIRECTORIES false "${reported}/github-1533/*.sc")
set(found "")
foreach(candidate IN LISTS candidates)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL design_id)
    set(found "${candidate}")
    break()
  endif()
endforeach()
if(found STREQUAL "")
  message(STATUS "solidcraft through all two sides reported: skipped (no design ${design_id} in ${reported}/github-1533)")
  return()
endif()

# Copied into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(COPY_FILE "${found}" "${WORK}/design.sc")

execute_process(COMMAND "${CLI}" import-solidcraft "${WORK}/design.sc"
                        --save "${WORK}/design.mitcad" --report "${WORK}/report.json"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the import failed (${status}):\n${out}\n${err}")
endif()

# Extrude2 parametric, as two sides through all and a distance.
file(READ "${WORK}/report.json" report)
string(JSON count LENGTH "${report}" features)
set(outcome "")
math(EXPR last "${count} - 1")
foreach(i RANGE ${last})
  string(JSON name GET "${report}" features ${i} name)
  if(name STREQUAL "Extrude2")
    string(JSON outcome GET "${report}" features ${i} outcome)
  endif()
endforeach()
if(NOT outcome STREQUAL "parametric")
  message(FATAL_ERROR "Extrude2 came in as '${outcome}', expected parametric:\n${report}")
endif()

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/solidcraft_through_all_two_sides_reported.json"
                        --open "${WORK}/design.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "solidcraft_through_all_two_sides_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   Extrude2 cuts through all one way and 10 mm the other (19.249 mm3), Mirror1 as much again")
