# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Square pipes round a closed 3D spline on the reporter's design (never
# committed): GitHub #911 (mitcad#2863), a crown of seven waves drawn as one
# closed fit-point spline in a 3D sketch. The report's archive is found in
# github-911/ under MITCAD_MITCAD_REPORTED by its content id (the first 8
# hex digits of the SHA-256), the design in it by its own, unpacked into
# WORK so that nothing is written beside the reported files, and opened by
# mitcad-cli run with pipe_closed_square_reported911.json: a 2 mm and a
# 3 mm square, the 3 mm one hollow, and the circular control each close
# into one solid round the loop. Skipped when the folder or the archive is
# not there.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P pipe-closed-square-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "pipe-closed-square-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

# The report's folder, the reporter's archive, the design in it (content
# ids) and the script that opens it.
set(folder "github-911")
set(archive_id "608bca69")
set(design_id "6a89921b")
set(script "pipe_closed_square_reported911.json")

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "pipe closed square reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/${folder}/*.zip")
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
  message(STATUS "pipe closed square reported: skipped (no archive ${archive_id} in ${reported}/${folder})")
  return()
endif()
file(MAKE_DIRECTORY "${WORK}")
if(NOT IS_DIRECTORY "${WORK}/${archive_id}")
  file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/${archive_id}")
endif()
file(GLOB_RECURSE designs LIST_DIRECTORIES false "${WORK}/${archive_id}/*.mitcad")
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
execute_process(COMMAND "${CLI}" run "${SCRIPTS}/${script}" --open "${design}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "${script} failed (${status}):\n${out}${err}")
endif()
message(STATUS "ok   ${script}")
