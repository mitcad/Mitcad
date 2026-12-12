# SPDX-License-Identifier: MIT
# The row files of f3d.corpus_designs (mitcad#4252; f3d-design-rows.cmake),
# with no corpus:
#
# - every row file in tools/cli/f3d-designs/ reads, each a row of seven
#   fields under its own id;
# - in a folder of good and broken row files, the good rows read exactly
#   and each broken file is one problem naming it, the others unaffected;
#   one design's row alone reads as in the whole folder;
# - f3d-designs.cmake with such a folder (ROWS) and a corpus folder holding
#   one design checks that design (its import is tried, with a mitcad-cli
#   that is not there) and fails with the broken files named; with none of
#   the designs found it fails too (a broken row is not hidden by a skip),
#   and without the corpus variables it skips as before. (Not on Windows,
#   whose corpus variables the script does not read with drive letters.)
#
#   cmake -DWORK=<dir> -P f3d-design-rows-test.cmake

cmake_minimum_required(VERSION 3.24)
include("${CMAKE_CURRENT_LIST_DIR}/f3d-design-rows.cmake")

set(failures "")

# The repository's rows.
f3d_design_rows_read("${CMAKE_CURRENT_LIST_DIR}/f3d-designs")
if(f3d_row_problems)
  string(REPLACE ";" "\n    " shown "${f3d_row_problems}")
  list(APPEND failures "the repository's row files do not all read:\n    ${shown}")
endif()
list(LENGTH f3d_designs count)
list(LENGTH f3d_out_of_test out_count)
if(count EQUAL 0)
  list(APPEND failures "no design read from the repository's row files")
endif()
foreach(row IN LISTS f3d_designs)
  string(REPLACE "|" ";" fields "${row}")
  list(LENGTH fields field_count)
  list(GET fields 0 id)
  if(NOT field_count EQUAL 7 OR NOT EXISTS "${CMAKE_CURRENT_LIST_DIR}/f3d-designs/${id}.txt")
    list(APPEND failures "the row ${row} is not seven fields under its own row file")
  endif()
endforeach()
message("f3d design rows: ${count} designs in the repository's row files, ${out_count} out of the test")

# Good and broken row files.
file(REMOVE_RECURSE "${WORK}")
set(rows "${WORK}/rows")
file(MAKE_DIRECTORY "${rows}")
file(WRITE "${rows}/0000000a.txt"
     "# SPDX-License-Identifier: MIT\n"
     "# A good row with every key.\n"
     "parametric: #0,#1,Extrude2\n"
     "inferred: #1\n"
     "time limit: 60\n"
     "volume tolerance: 1e-6\n"
     "retried: #2\n"
     "replay matches: yes\n"
     "reference folder: yes\n")
file(WRITE "${rows}/0000000b.txt"
     "# A broken time limit.\n"
     "parametric: #0\n"
     "time limit: soon\n")
file(WRITE "${rows}/0000000c.txt"
     "# Out of the test.\n"
     "parametric: #0,#1\n"
     "out of the test: two items fall back\n")
file(WRITE "${rows}/0000000d.txt"
     "parametric: #0\n"
     "parametrc: #1\n")
file(WRITE "${rows}/0000000e.txt"
     "# No parametric line.\n"
     "inferred: #1\n")
file(WRITE "${rows}/0000000f.txt"
     "# A comment with a semicolon; [brackets] and a backslash \\\n"
     "parametric: #3\r\n")
file(WRITE "${rows}/00000010.txt"
     "parametric: #0, #1\n")
file(WRITE "${rows}/00000011.txt"
     "# Replay matches is yes or left out.\n"
     "parametric: #0\n"
     "replay matches: no\n")
file(WRITE "${rows}/notarow.cmake" "parametric: #0\n")

f3d_design_rows_read("${rows}")
set(expected_designs "0000000a|#0,#1,Extrude2|#1|60|1e-6|#2|yes" "0000000f|#3|||||")
if(NOT f3d_designs STREQUAL expected_designs)
  list(APPEND failures "the good rows read as \"${f3d_designs}\", not \"${expected_designs}\"")
endif()
if(NOT f3d_in_reference_folder STREQUAL "0000000a")
  list(APPEND failures "the reference folder's designs read as \"${f3d_in_reference_folder}\", not 0000000a")
endif()
if(NOT f3d_out_of_test STREQUAL "0000000c")
  list(APPEND failures "the designs out of the test read as \"${f3d_out_of_test}\", not 0000000c")
endif()
list(LENGTH f3d_row_problems problem_count)
if(NOT problem_count EQUAL 6)
  list(APPEND failures "${problem_count} problems, not 6 (one per broken file): ${f3d_row_problems}")
endif()
foreach(broken IN ITEMS "0000000b.txt line 3" "0000000d.txt line 2" 0000000e.txt "00000010.txt line 1" "00000011.txt line 3"
                        notarow.cmake)
  set(named FALSE)
  foreach(problem IN LISTS f3d_row_problems)
    if(problem MATCHES "^rows/${broken}: ")
      set(named TRUE)
    endif()
  endforeach()
  if(NOT named)
    list(APPEND failures "no problem names rows/${broken}: ${f3d_row_problems}")
  endif()
endforeach()
foreach(problem IN LISTS f3d_row_problems)
  if(problem MATCHES "0000000a|0000000c|0000000f")
    list(APPEND failures "a problem names a good row file: ${problem}")
  endif()
endforeach()

# One design's row alone, as a child of the parallel run reads it.
f3d_design_rows_read("${rows}" 0000000a)
if(NOT f3d_designs STREQUAL "0000000a|#0,#1,Extrude2|#1|60|1e-6|#2|yes" OR f3d_row_problems)
  list(APPEND failures "0000000a alone read as \"${f3d_designs}\" with \"${f3d_row_problems}\"")
endif()
f3d_design_rows_read("${rows}" 0000000b)
if(f3d_designs OR NOT f3d_row_problems MATCHES "^rows/0000000b.txt line 3: ")
  list(APPEND failures "0000000b alone read as \"${f3d_designs}\" with \"${f3d_row_problems}\"")
endif()
f3d_design_rows_read("${rows}" 00000099)
if(f3d_designs OR NOT f3d_row_problems MATCHES "^rows/00000099.txt: no such row file")
  list(APPEND failures "a design without a row file read as \"${f3d_designs}\" with \"${f3d_row_problems}\"")
endif()

# The row of a copy outside any reference folder (mitcad#4243): its own id,
# in the folder and alone; with `reference folder: yes` it is a problem.
set(outside "${WORK}/outside")
file(MAKE_DIRECTORY "${outside}")
file(WRITE "${outside}/0000000a.txt" "parametric: #0\nreference folder: yes\n")
file(WRITE "${outside}/0000000a-outside.txt" "# The copy outside the folder.\nparametric: #0\n")
file(WRITE "${outside}/0000000b-outside.txt" "parametric: #0\nreference folder: yes\n")
f3d_design_rows_read("${outside}")
if(NOT f3d_designs STREQUAL "0000000a-outside|#0|||||;0000000a|#0|||||"
   OR NOT f3d_in_reference_folder STREQUAL "0000000a"
   OR NOT f3d_row_problems MATCHES "^outside/0000000b-outside.txt: ")
  list(APPEND failures "the outside rows read as \"${f3d_designs}\" (reference folder \"${f3d_in_reference_folder}\") "
                       "with \"${f3d_row_problems}\"")
endif()
f3d_design_rows_read("${outside}" 0000000a-outside)
if(NOT f3d_designs STREQUAL "0000000a-outside|#0|||||" OR f3d_row_problems)
  list(APPEND failures "0000000a-outside alone read as \"${f3d_designs}\" with \"${f3d_row_problems}\"")
endif()

# The whole test with a broken row file beside a design it finds.
if(CMAKE_HOST_WIN32)
  message("f3d design rows: the run of f3d-designs.cmake left out on Windows")
else()
  set(corpus "${WORK}/corpus")
  file(MAKE_DIRECTORY "${corpus}")
  file(WRITE "${corpus}/design.f3d" "not a design, only its content id counts here\n")
  file(SHA256 "${corpus}/design.f3d" sum)
  string(SUBSTRING "${sum}" 0 8 good)
  set(run_rows "${WORK}/run-rows")
  file(MAKE_DIRECTORY "${run_rows}")
  file(WRITE "${run_rows}/${good}.txt" "# The design in the corpus folder.\nparametric: #0\n")
  file(WRITE "${run_rows}/0000000b.txt" "parametric: #0\ntime limit: soon\n")
  set(script "${CMAKE_CURRENT_LIST_DIR}/f3d-designs.cmake")
  set(no_cli "${WORK}/no-mitcad-cli")

  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run" "-DROWS=${run_rows}" -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(status EQUAL 0 OR out MATCHES "f3d designs: skipped")
    list(APPEND failures "with a broken row file the test passed or skipped (exit ${status}):\n${out}")
  endif()
  if(NOT out MATCHES "run-rows/0000000b.txt line 2: ")
    list(APPEND failures "the test's failure does not name the broken row file:\n${out}")
  endif()
  if(NOT out MATCHES "${good}: import-f3d failed")
    list(APPEND failures "the design beside the broken row file was not checked:\n${out}")
  endif()

  # None of the designs found: the broken row still fails the test.
  file(RENAME "${run_rows}/${good}.txt" "${run_rows}/0000000a.txt")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run-none" "-DROWS=${run_rows}" -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(status EQUAL 0 OR out MATCHES "f3d designs: skipped" OR NOT out MATCHES "run-rows/0000000b.txt line 2: ")
    list(APPEND failures "with none of the designs found, a broken row file did not fail the test (exit ${status}):\n${out}")
  endif()

  # Without the corpus variables (as on a machine without the designs): skipped as before.
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_CORPUS --unset=MITCAD_F3D_BACKUP
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run-skip" "-DROWS=${run_rows}" -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(NOT status EQUAL 0 OR NOT out MATCHES "f3d designs: skipped")
    list(APPEND failures "without the corpus variables the test did not skip (exit ${status}):\n${out}")
  endif()
endif()

if(failures)
  string(REPLACE ";" "\n  " shown "${failures}")
  message(FATAL_ERROR "f3d design rows:\n  ${shown}")
endif()
message("f3d design rows: ok")
