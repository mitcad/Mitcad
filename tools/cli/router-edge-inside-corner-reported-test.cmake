# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The reporter's design of GitHub mitcad/Mitcad#1647 (mitcad#4949; never
# committed): in `github-1647/` under MITCAD_MITCAD_REPORTED, found by its
# content id (the first 8 hex digits of its SHA-256) whatever its file is
# named, copied into WORK as a .mitcad and opened by mitcad-cli run with
# router_edge_inside_corner_reported.json: Router Edge along the top edges
# of an L with an inside corner, as saved and with all six top edges, every
# edge picked carrying the profile and the bit's turn at the inside corner
# in the cut. Skipped when the folder or the design is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P router-edge-inside-corner-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "router-edge-inside-corner-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(design_id "25643c33") # the reporter's design

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-1647")
  message(STATUS "router edge inside corner reported: skipped (MITCAD_MITCAD_REPORTED/github-1647 is not there)")
  return()
endif()
file(GLOB_RECURSE candidates LIST_DIRECTORIES false "${reported}/github-1647/*")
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
  message(STATUS "router edge inside corner reported: skipped (no design ${design_id} in ${reported}/github-1647)")
  return()
endif()

# Copied into WORK under a design's name, so that nothing is written beside
# the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
set(design "${WORK}/design.mitcad")
file(COPY_FILE "${found}" "${design}")

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/router_edge_inside_corner_reported.json" --open "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "router_edge_inside_corner_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   every edge picked carries the profile and the bit's turn at the inside corner is cut")
