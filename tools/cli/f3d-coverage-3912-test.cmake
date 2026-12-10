# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# A design that the import coverage run of 8.12.2026 found worse than on
# 6.12.2026 (mitcad#3912; never committed), found by its content id (the
# first 8 hex digits of the file's SHA-256) under MITCAD_F3D_MODELS (and
# MITCAD_F3D_BACKUP). It must come in fully parametric (no partial and no
# fallback item) with the replay's own bodies matching the file's ("replay
# matches", no stored bodies standing in):
#
# - 21881111: a surface loft between two circles with Tangent Edges Merge
#   (read from the file since mitcad#2195). The merged loft is one face
#   outside any shell, which the mass properties counted as a closed shell
#   (a volume and that volume's centre, 1.25 mm off the axis), so the end of
#   the import did not pair it with the file's surface by area and centre.
#
# Skipped when the design is not there.
#
# cmake -DCLI=<mitcad-cli> -P f3d-coverage-3912-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-coverage-3912-test.cmake needs -DCLI=...")
endif()

set(expected
  "21881111 surface loft of two circles merged"
)

set(wanted "")
foreach(line IN LISTS expected)
  string(SUBSTRING "${line}" 0 8 id)
  list(APPEND wanted "${id}")
endforeach()

# The designs under the folders of MITCAD_F3D_MODELS and MITCAD_F3D_BACKUP
# (each one folder or several separated by ':' or ';').
string(REPLACE ";" ":" folders "$ENV{MITCAD_F3D_MODELS}:$ENV{MITCAD_F3D_BACKUP}")
string(REPLACE ":" ";" folders "${folders}")
set(found 0)
list(LENGTH wanted needed)
foreach(folder IN LISTS folders)
  if(NOT IS_DIRECTORY "${folder}" OR found EQUAL needed)
    continue()
  endif()
  file(GLOB_RECURSE files LIST_DIRECTORIES false "${folder}/*.f3d")
  list(SORT files)
  foreach(f IN LISTS files)
    file(SHA256 "${f}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    if(id IN_LIST wanted AND NOT DEFINED path_${id})
      set(path_${id} "${f}")
      math(EXPR found "${found} + 1")
    endif()
  endforeach()
endforeach()

set(ran 0)
set(failed 0)
foreach(line IN LISTS expected)
  string(SUBSTRING "${line}" 0 8 id)
  string(SUBSTRING "${line}" 9 -1 what)
  if(NOT DEFINED path_${id})
    continue()
  endif()
  math(EXPR ran "${ran} + 1")
  execute_process(COMMAND "${CLI}" import-f3d "${path_${id}}"
    RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE err)
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  if(NOT code EQUAL 0)
    message("FAIL ${id} (${what}): mitcad-cli import-f3d exited with ${code}\n${err}")
    math(EXPR failed "${failed} + 1")
  elseif(NOT summary MATCHES "timeline items: [0-9]+ parametric, 0 partial, 0 fallback, [0-9]+ skipped; replay matches")
    string(REGEX MATCHALL "\n +[0-9]+ [^\n]*(partial|fallback) [^\n]*" rows "${out}")
    message("FAIL ${id} (${what}): ${summary}${rows}")
    math(EXPR failed "${failed} + 1")
  else()
    message("ok ${id} (${what}): ${summary}")
  endif()
endforeach()

if(ran EQUAL 0)
  message("f3d coverage 3912: skipped (no design of mitcad#3912 in MITCAD_F3D_MODELS or MITCAD_F3D_BACKUP)")
  return()
endif()
if(failed GREATER 0)
  message(FATAL_ERROR "f3d coverage 3912: ${failed} of ${ran} designs not as on 6.12.2026")
endif()
