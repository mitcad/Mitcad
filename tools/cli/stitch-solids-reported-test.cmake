# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Stitch of solids on the design of MitCad Cloud report #1612 (mitcad#4246;
# never committed): the reporter's archive in `cloud-1612/` under
# MITCAD_MITCAD_REPORTED, found by its content id (the first 8 hex digits
# of its SHA-256), the design in it by its own, unpacked into WORK and
# opened by mitcad-cli run --open with stitch_solids_reported1612.json: its
# first Stitch gathers four surface bodies that meet only at points (not
# refused, the features after it build as saved), the
# Stitch of three solids that share no open edge fails naming Combine and
# leaves the bodies as they were, Combine Join makes them one body whose
# loft meets the tube along real edges, and a 5 mm Fillet rounds that
# junction. Skipped when the folder or the design is not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P stitch-solids-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "stitch-solids-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "3fbc2906") # the reporter's archive
set(design_id "577768c2") # the design in it
set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/cloud-1612")
  message(STATUS "stitch solids reported: skipped (MITCAD_MITCAD_REPORTED/cloud-1612 is not there)")
  return()
endif()

# Unpacked into WORK, so that nothing is written beside the reported file.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
set(design "")
file(GLOB archives LIST_DIRECTORIES false "${reported}/cloud-1612/*.zip")
foreach(candidate IN LISTS archives)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL archive_id)
    file(ARCHIVE_EXTRACT INPUT "${candidate}" DESTINATION "${WORK}/unpacked")
    file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/unpacked/*.mitcad")
    foreach(unpacked IN LISTS designs)
      file(SHA256 "${unpacked}" sum)
      string(SUBSTRING "${sum}" 0 8 id)
      if(id STREQUAL design_id)
        set(design "${unpacked}")
        break()
      endif()
    endforeach()
    if(design STREQUAL "")
      message(FATAL_ERROR "the archive ${archive_id} holds no design ${design_id}")
    endif()
    break()
  endif()
endforeach()
if(design STREQUAL "")
  message(STATUS "stitch solids reported: skipped (no archive ${archive_id} in ${reported}/cloud-1612)")
  return()
endif()

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/stitch_solids_reported1612.json" --open "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "stitch_solids_reported1612 failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the reported solids are refused by Stitch, joined by Combine and their junction rounded")
