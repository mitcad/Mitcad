# SPDX-License-Identifier: MIT
# A part of f3d.corpus_designs that runs out of its time ends itself before
# its ctest TIMEOUT and names its design (mitcad#5073; f3d-designs.cmake,
# mitcad_run_parallel --deadline), with no corpus: one stand-in design in a
# corpus folder of its own, its row giving a check time of 5 s, and a
# stand-in import that sleeps for 40 s and then leaves a mark. With a
# TIMEOUT of 20 s the part
#
# - fails well before the import would end, the design named as still
#   running at the part's deadline with its check time, and the part as out
#   of its time;
# - leaves no import running: the runner ends each design's child with the
#   processes it started (its process group), so no mark appears after the
#   import's 40 s.
#
#   cmake -DWORK=<dir> -DRUNNER=<mitcad_run_parallel> -P f3d-design-part-deadline-test.cmake
#
# POSIX only (a shell script stands in for mitcad-cli).

cmake_minimum_required(VERSION 3.24)

if(NOT DEFINED WORK OR NOT DEFINED RUNNER)
  message(FATAL_ERROR "f3d design part deadline: give -DWORK=<dir> and -DRUNNER=<mitcad_run_parallel>")
endif()

set(failures "")
file(MAKE_DIRECTORY "${WORK}")

# The stand-in design: any content; its id the first 8 hex digits of its
# SHA-256, as the test finds designs. A run of its own each time (the time
# in the content), so that no state of an earlier run is read.
string(TIMESTAMP stamp "%s")
set(corpus "${WORK}/corpus-${stamp}")
file(MAKE_DIRECTORY "${corpus}")
file(WRITE "${corpus}/stand-in.f3d" "not a design, mitcad#5073 ${stamp}\n")
file(SHA256 "${corpus}/stand-in.f3d" sum)
string(SUBSTRING "${sum}" 0 8 id)
set(rows "${WORK}/rows-${stamp}")
file(MAKE_DIRECTORY "${rows}")
file(WRITE "${rows}/${id}.txt" "# The stand-in design (mitcad#5073).\nparametric: #0\ncheck time: 5\n")

# The stand-in import: sleeps, then leaves its mark.
set(mark "${WORK}/late-${stamp}.txt")
set(cli "${WORK}/stand-in-cli-${stamp}.sh")
file(WRITE "${cli}" "#!/bin/sh\nsleep 40\necho late > '${mark}'\n")
file(CHMOD "${cli}" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE)

string(TIMESTAMP started "%s")
execute_process(
  COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
          --unset=MITCAD_CORPUS_JOBS --unset=MITCAD_CORPUS_FILES --unset=MITCAD_CORPUS_RECORD
          --unset=MITCAD_CORPUS_RESERVE "MITCAD_F3D_CORPUS=${corpus}"
          "${CMAKE_COMMAND}" "-DCLI=${cli}" "-DWORK=${WORK}/run-${stamp}" "-DROWS=${rows}" "-DRUNNER=${RUNNER}"
          -DPART=1 -DPARTS=1 -DTIMEOUT=20 -P "${CMAKE_CURRENT_LIST_DIR}/f3d-designs.cmake"
  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
string(TIMESTAMP ended "%s")
math(EXPR took "${ended} - ${started}")

if(status EQUAL 0)
  list(APPEND failures "the part passed although its design ran past its deadline:\n${out}")
endif()
# Its deadline is 15 s from its start (20 s less 5 s), the import 40 s.
if(took GREATER 30)
  list(APPEND failures "the part took ${took} s: it did not end at its own deadline:\n${out}")
endif()
if(NOT out MATCHES "${id}: still running at the part's deadline, after [0-9]+ s \\(its check time 5 s\\)")
  list(APPEND failures "the part's failure does not name its design as still running at its deadline:\n${out}")
endif()
if(NOT out MATCHES "ran out of its time: stopped after [0-9]+ s at its own deadline, 5 s before its TIMEOUT of 20 s")
  list(APPEND failures "the part's failure does not say it ran out of its time:\n${out}")
endif()
if(NOT out MATCHES "FAILED ${id}: the child process was ended at the run's deadline")
  list(APPEND failures "the runner did not name the design it ended at the deadline:\n${out}")
endif()

# The import ended with its design's child: no mark once its 40 s are past.
math(EXPR wait "45 - ${took}")
if(wait GREATER 0)
  execute_process(COMMAND "${CMAKE_COMMAND}" -E sleep "${wait}")
endif()
if(EXISTS "${mark}")
  list(APPEND failures "the stand-in import ran on after the part ended its design (its mark ${mark} is there)")
endif()

if(failures)
  string(REPLACE ";" "\n" shown "${failures}")
  message(FATAL_ERROR "f3d design part deadline:\n${shown}")
endif()
message("f3d design part deadline: ok (the part ended itself after ${took} s and named its design)")
