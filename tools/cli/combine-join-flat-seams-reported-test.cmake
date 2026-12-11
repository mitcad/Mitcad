# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The flat faces of GitHub #1333's folding stand after Combine Join
# (mitcad#3825; never committed): the design in `github-1333/` under
# MITCAD_MITCAD_REPORTED, found by its content id (the first 8 hex digits
# of its SHA-256), as the file itself or in the reporter's archive (found by
# its own), copied into WORK and opened by mitcad-cli run with
# combine_join_flat_seams_reported.json: every feature built again, the two
# lines the report marks across the yellow body's flat faces (Mirror1's join
# with its image at y = 0 and Combine3's join with the extension at
# x = 40) are not on its bottom, one face holding the names of all three,
# nor on the top of either body (mitcad#3880: the offset before the joins
# makes the edge where the top and a moved knuckle end face come apart, in
# place of a vertex of 0.225 mm tolerance), the bodies' material and the
# hinge clearance as designed. Skipped when the folder or the design is not
# there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P combine-join-flat-seams-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "combine-join-flat-seams-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "edb298ca") # the reporter's archive
set(design_id "96f58ffc") # the design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-1333")
  message(STATUS "combine join flat seams reported: skipped (MITCAD_MITCAD_REPORTED/github-1333 is not there)")
  return()
endif()

# Copied or unpacked into WORK, so that nothing is written beside the
# reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")

set(design "")
file(GLOB_RECURSE stored LIST_DIRECTORIES false "${reported}/github-1333/*.mitcad")
foreach(candidate IN LISTS stored)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL design_id)
    file(COPY "${candidate}" DESTINATION "${WORK}/design")
    get_filename_component(name "${candidate}" NAME)
    set(design "${WORK}/design/${name}")
    break()
  endif()
endforeach()
if(design STREQUAL "")
  file(GLOB archives LIST_DIRECTORIES false "${reported}/github-1333/*.zip")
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
endif()
if(design STREQUAL "")
  message(STATUS "combine join flat seams reported: skipped (no design ${design_id} or archive ${archive_id} in ${reported}/github-1333)")
  return()
endif()

execute_process(COMMAND "${CLI}" run "${SCRIPTS}/combine_join_flat_seams_reported.json" --open "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "combine_join_flat_seams_reported failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   the reported stand's bottom and tops are one face each, without the lines across them")
