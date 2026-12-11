# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The rounding on a thickened, stitched extrude-and-sweep of GitHub #1283
# (mitcad#3711, mitcad#3986) on the reporter's design itself (never
# committed): its archive in `github-1283/` under MITCAD_MITCAD_REPORTED,
# found by its content id (the first 8 hex digits of its SHA-256), the
# design in it by its own, unpacked into WORK. The design: Extrude1 (an arc
# extruded as a surface), Sweep2 (a piece of the same circle swept along a
# two-point fitted spline leaving Extrude1's line tangentially), Stitch2 at
# 0.01 mm, Thicken2 4 mm and Fillet1 6 mm on the edge where the wall on
# Extrude1's free edge meets the wall on Sweep2's side. Reported: Fillet1
# succeeded with an edge whose 3D curve lay up to 0.469 mm off its curve on
# a face (port patch 3711 grows the faces at the rounding's end in
# curvature). Opened by mitcad-cli run with each script, in WORK:
#   fillet.json   Fillet1 as the design has it: its body written;
#   chamfer.json  Fillet1 suppressed: Thicken2's body written, then a
#                 chamfer of 6 mm on the same edge (the chamfer's end goes
#                 through the same growth of the faces as the rounding's,
#                 ChFi3d's intersection at the end): its body written.
# Each script is run twice, once with the timeline query and once with
# MitCad's check of the body (the check_geometry query, Inspect > Check
# Geometry) after it. Checked, every failure collected and all of them
# reported at the end, so that one run shows the whole state:
# - each body after Fillet1 and the chamfer, and Thicken2's: every edge's
#   3D curve within 0.01 mm (the design's stitch tolerance) of its curves
#   on its faces (test_probe_edge_curve_gaps, measured exactly), one solid;
#   each step's largest gap is printed, and the edges past the limit with
#   their place and faces;
# - Fillet1's and the chamfer's body valid by MitCad's check: a valid solid
#   with no invalid finding;
# - Fillet1 and the chamfer ok: no error and no warning (a warning's text
#   and places, the timeline's notices, are printed).
# Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DPROBE=<test_probe_edge_curve_gaps> -DWORK=<folder>
#       -P fillet-thickened-sweep-reported-test.cmake

foreach(var CLI PROBE WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "fillet-thickened-sweep-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "b37947b7") # the reporter's archive
set(design_id "44e32996") # the design in it
# The design's stitch tolerance (d13), which every edge's curves must keep.
set(limit 0.01)
# Fillet1's edge, as the design names it.
set(edge "E{F89:wall(F50:side(c2))#0|F89:wall(F62:side(c5))#2}")

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "fillet thickened sweep reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-1283/*.zip")
set(archive "")
foreach(candidate IN LISTS archives)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL archive_id)
    set(archive "${candidate}")
    break()
  endif()
endforeach()
if(archive STREQUAL "")
  message(STATUS "fillet thickened sweep reported: skipped (no archive ${archive_id} in ${reported}/github-1283)")
  return()
endif()

# Unpacked into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/unpacked")
file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/unpacked/*.mitcad")
set(design "")
foreach(candidate IN LISTS designs)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL design_id)
    set(design "${candidate}")
    break()
  endif()
endforeach()
if(design STREQUAL "")
  message(FATAL_ERROR "the archive ${archive_id} holds no design ${design_id}")
endif()

# The scripts and the queries, written into WORK (their exports land there).
# The scripts expect nothing of Fillet1 and the chamfer: their statuses are
# read from the timeline after their bodies were measured.
file(WRITE "${WORK}/fillet.json"
     "[\n"
     "  {\"comment\": \"SPDX-License-Identifier: MIT. Fillet1 of the reported design (mitcad#3986).\"},\n"
     "  {\"expect\": {\"feature\": \"Thicken2\", \"status\": \"ok\"}},\n"
     "  {\"cmd\": \"export\", \"path\": \"fillet1.brep\", \"bodies\": [\"F89.b0\"]}\n"
     "]\n")
file(WRITE "${WORK}/chamfer.json"
     "[\n"
     "  {\"comment\": \"SPDX-License-Identifier: MIT. A chamfer on Fillet1's edge of the reported design (mitcad#3986).\"},\n"
     "  {\"cmd\": \"suppress_feature\", \"uid\": \"F92\"},\n"
     "  {\"expect\": {\"feature\": \"Thicken2\", \"status\": \"ok\"}},\n"
     "  {\"cmd\": \"export\", \"path\": \"thicken2.brep\", \"bodies\": [\"F89.b0\"]},\n"
     "  {\"cmd\": \"add_feature\", \"name\": \"Chamfer1\", \"def\": {\"type\": \"chamfer\", \"body\": \"F89.b0\",\n"
     "   \"edges\": [\"${edge}\"], \"size\": {\"type\": \"equal_distance\", \"distance\": 6}}},\n"
     "  {\"cmd\": \"export\", \"path\": \"chamfer1.brep\", \"bodies\": [\"F89.b0\"]}\n"
     "]\n")
file(WRITE "${WORK}/check_geometry.json"
     "{\"query\": \"check_geometry\", \"bodies\": [\"F89.b0\"], \"intersections\": true}\n")
file(WRITE "${WORK}/timeline.json" "{\"query\": \"timeline\"}\n")

# What failed, reported together at the end.
set(failures "")

# The design opened, the script <case>.json run on it and the query
# <query>.json asked after it, its answer written to <query>-<case>.json. A
# script that fails (Thicken2 not ok, a body not written) ends the test.
function(run_case case query)
  string(TIMESTAMP start "%s%f")
  execute_process(COMMAND "${CLI}" run "${WORK}/${case}.json" --open "${design}"
                          --query "${WORK}/${query}.json" "${WORK}/${query}-${case}.json"
                  WORKING_DIRECTORY "${WORK}" RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  string(TIMESTAMP end "%s%f")
  math(EXPR ms "(${end} - ${start}) / 1000")
  message(STATUS "${case} (${query}): opened, built and written in ${ms} ms")
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "${case} failed (${status}):\n${out}${err}")
  endif()
endfunction()

# The feature's status in the timeline after the script: ok, or a failure
# with its notices (text and places).
function(check_status case feature what)
  file(READ "${WORK}/timeline-${case}.json" answer)
  string(JSON count LENGTH "${answer}" features)
  set(status "")
  set(notices "")
  if(count GREATER 0)
    math(EXPR last "${count} - 1")
    foreach(i RANGE ${last})
      string(JSON name GET "${answer}" features ${i} name)
      if(name STREQUAL feature)
        string(JSON status GET "${answer}" features ${i} status)
        string(JSON notices ERROR_VARIABLE no_notices GET "${answer}" features ${i} notices)
        if(no_notices)
          set(notices "")
        endif()
        break()
      endif()
    endforeach()
  endif()
  message(STATUS "${what}: ${status}")
  if(NOT notices STREQUAL "")
    message(STATUS "${what}'s notices: ${notices}")
  endif()
  if(NOT status STREQUAL "ok")
    list(APPEND failures "${what} is not ok but '${status}': ${notices}")
    set(failures "${failures}" PARENT_SCOPE)
  endif()
endfunction()

# MitCad's own check of the body (check_geometry): a solid the kernel's
# checker passes, with no invalid finding.
function(check_valid case what)
  file(READ "${WORK}/check_geometry-${case}.json" answer)
  string(JSON kind GET "${answer}" bodies 0 kind)
  string(JSON valid GET "${answer}" bodies 0 valid)
  string(JSON findings LENGTH "${answer}" findings)
  set(invalid "")
  if(findings GREATER 0)
    math(EXPR last "${findings} - 1")
    foreach(i RANGE ${last})
      string(JSON severity GET "${answer}" findings ${i} severity)
      if(severity STREQUAL "invalid")
        string(JSON finding GET "${answer}" findings ${i} kind)
        list(APPEND invalid "${finding}")
      endif()
    endforeach()
  endif()
  if(NOT kind STREQUAL "solid" OR NOT valid OR NOT invalid STREQUAL "")
    message(STATUS "${what}: MitCad's check:\n${answer}")
    list(APPEND failures "${what}: not a valid solid by MitCad's check (kind ${kind}, valid ${valid}, invalid findings: ${invalid})")
    set(failures "${failures}" PARENT_SCOPE)
    return()
  endif()
  message(STATUS "ok   ${what}: a valid solid by MitCad's check")
endfunction()

# Every edge's curve gap of a written body within the limit, one solid.
function(check_gaps what brep)
  if(NOT EXISTS "${WORK}/${brep}")
    message(FATAL_ERROR "${what}: the body was not written to ${brep}")
  endif()
  execute_process(COMMAND "${PROBE}" "${WORK}/${brep}" --limit ${limit}
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "${what}: the probe failed (${status}):\n${out}${err}")
  endif()
  foreach(key solids valid edges largest_gap largest_tolerance over_limit)
    if(NOT out MATCHES "(^|\n)${key} ([^\n]+)")
      message(FATAL_ERROR "${what}: no ${key} in the probe's output:\n${out}${err}")
    endif()
    set(${key} "${CMAKE_MATCH_2}")
  endforeach()
  message(STATUS "${what}: ${edges} edges, the largest curve gap ${largest_gap} mm, "
                 "the largest edge tolerance ${largest_tolerance} mm")
  set(failed FALSE)
  if(NOT over_limit EQUAL 0)
    message(STATUS "${what}: the edges past ${limit} mm:\n${out}")
    list(APPEND failures "${what}: ${over_limit} edges lie more than ${limit} mm off their faces")
    set(failed TRUE)
  endif()
  if(NOT solids EQUAL 1 OR NOT valid EQUAL 1)
    list(APPEND failures "${what}: not one valid solid (solids ${solids}, valid ${valid})")
    set(failed TRUE)
  endif()
  if(failed)
    set(failures "${failures}" PARENT_SCOPE)
    return()
  endif()
  message(STATUS "ok   ${what}: every edge within ${limit} mm of its faces, one solid")
endfunction()

run_case(fillet timeline)
run_case(fillet check_geometry)
check_gaps("Fillet1" fillet1.brep)
check_valid(fillet "Fillet1")
check_status(fillet Fillet1 "Fillet1")

run_case(chamfer timeline)
run_case(chamfer check_geometry)
check_gaps("Thicken2" thicken2.brep)
check_gaps("a chamfer on Fillet1's edge" chamfer1.brep)
check_valid(chamfer "a chamfer on Fillet1's edge")
check_status(chamfer Chamfer1 "a chamfer on Fillet1's edge")

if(NOT failures STREQUAL "")
  list(JOIN failures "\n  " text)
  message(FATAL_ERROR "failed:\n  ${text}")
endif()
message(STATUS "ok   Fillet1 and a chamfer on its edge keep every edge on its faces")
