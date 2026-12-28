# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Shells on reporters' designs (never committed): GitHub #466 (mitcad#2050),
# a plate with a cylinder on one rounded corner, its foot rounded, shelled
# 2 mm inside with the cylinder's top and the plate's bottom removed;
# GitHub #641 (mitcad#2384), a three-way pipe (a loft mirrored and joined,
# its crotch rounded): its mirrored half there (the kernel's union kept the
# loft alone, OCCT port patch 2384), the crotch rounded, and the pipe
# shelled 5 mm inside with its three ends removed, Rounded, and Sharp with
# and without the crotch's rounding (mitcad#2418, OCCT port patch 2418);
# GitHub #829 (mitcad#2850), two pipes of 1 inch along lines of one plane,
# the second ending on the first and joined, shelled 2 mm inside with the
# three ends open, Sharp and Rounded (OCCT port patches 2770, 2850); MitCad
# Cloud report #1496 (mitcad#4048), a profile swept along an arc tighter
# than it is deep (its top there a spindle torus built as a surface of
# revolution), cut flat, its timeline stopped before its later features:
# the flat bottom open, Sharp, 4 and 1 mm inside and 4 mm outside, and the
# whole design (a dome joined through the cut side, mirrored; mitcad#4307,
# OCCT port patch 4307) 4 mm inside Sharp, and Rounded (mitcad#4311, OCCT
# port patch 4311) inside and outside (mitcad#4316, OCCT port patch 4316;
# the whole mirrored design mitcad#4384, OCCT port patch 4384).
# Each
# report's archive is found in its folder under MITCAD_MITCAD_REPORTED by
# its content id (the first 8 hex digits of the SHA-256), the design in it
# by its own, unpacked into WORK so that nothing is written beside the
# reported files, and opened once by mitcad-cli run with its scripts
# (shell_reported*.json), each taken back before the next
# (join-scripts.cmake): the Shell builds into one solid with walls of the
# thickness given. Skipped when the folder or every archive is not there.
#
# The unpacked designs and the joined scripts go into the folder the test
# runner made for this test alone (TMPDIR, `mitcad-test-...`: on the machine
# it runs on, removed after it), without that runner into WORK. WORK is in
# the build folder, which a check node reaches over the network: with the
# file server busy the test took 28 s with its usual 18 s of processor time
# (mitcad#7551).
#
# cmake -DCLI=<mitcad-cli> -DSCRIPTS=<tools/cli/tests> -DWORK=<folder> -P shell-reported-test.cmake

foreach(var CLI SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "shell-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()
include("${CMAKE_CURRENT_LIST_DIR}/join-scripts.cmake")
file(TO_CMAKE_PATH "$ENV{TMPDIR}" own)
if(own MATCHES "/mitcad-test-[^/]*/?$" AND IS_DIRECTORY "${own}")
  string(REGEX REPLACE "/$" "" own "${own}")
  set(WORK "${own}/shell-reported")
endif()

# Each case: the report's folder, the reporter's archive, the design in it
# (content ids) and the scripts that open it, joined in one run.
set(cases
  # 2 mm inside, two faces open; the same without its roundings
  "github-466:53c6486f:b6232239:shell_reported466.json:shell_reported466_plain.json"
  "github-641:26657c01:92b2040d:shell_reported641.json" # the three-way pipe joined, 5 mm inside Rounded and Sharp
  "github-829:80e58de0:3993d4b3:shell_reported829.json" # two equal pipes joined, 2 mm inside Sharp and Rounded
  # a sweep past a tight arc's axis, its bottom open, Sharp; the whole design, its dome and mirror, 4 mm inside Sharp and Rounded, Rounded outside
  "cloud-1496:1747d5ef:32cfe70a:shell_reported1496.json:shell_reported1496_whole.json")

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}")
  message(STATUS "shell reported: skipped (MITCAD_MITCAD_REPORTED is not set)")
  return()
endif()
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
set(ran 0)
foreach(case IN LISTS cases)
  string(REPLACE ":" ";" fields "${case}")
  list(GET fields 0 folder)
  list(GET fields 1 archive_id)
  list(GET fields 2 design_id)
  list(SUBLIST fields 3 -1 scripts)
  list(JOIN scripts ", " names)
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
    message(STATUS "shell reported: no archive ${archive_id} in ${reported}/${folder}")
    continue()
  endif()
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
  list(TRANSFORM scripts PREPEND "${SCRIPTS}/")
  mitcad_join_scripts("${WORK}/${design_id}.json" where ${scripts})
  execute_process(COMMAND "${CLI}" run "${WORK}/${design_id}.json" --open "${design}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "${names} failed (${status}):\n${out}${err}\n${where}")
  endif()
  message(STATUS "ok   ${names}")
  math(EXPR ran "${ran} + 1")
endforeach()
if(ran EQUAL 0)
  message(STATUS "shell reported: skipped (no reported archive found)")
endif()
