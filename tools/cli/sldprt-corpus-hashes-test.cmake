# SPDX-License-Identifier: MIT
# What sldprt-corpus.cmake keeps from one run to the next. The hashes
# (mitcad#7417): two files of the same bytes are one part and its copy, also
# with the hashes of the run before, and once one of them has other bytes of
# the same length they are two parts. And the work folder, which a check node
# reaches over the network (mitcad#7568): the parts' own files go into the
# test's temporary folder, so it holds a few files however many parts there
# are, their reports in one archive. The files are no real parts and CLI is
# cmake itself, so no import writes a report and each run fails; what counts
# is how many parts it says it imports, and what it leaves.
#
#   cmake -DWORK=<dir> -P sldprt-corpus-hashes-test.cmake
cmake_minimum_required(VERSION 3.24)

file(REMOVE_RECURSE "${WORK}")
file(WRITE "${WORK}/corpus/a.sldprt" "the first part")
file(WRITE "${WORK}/corpus/b.sldprt" "the first part")
# (As the test runner makes and names the folder of a test.)
set(temporary "${WORK}/mitcad-test-1-1")
file(MAKE_DIRECTORY "${temporary}")

# run(<imported> <copies>): a run counts so many.
function(run imported copies)
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env "MITCAD_SLDPRT_CORPUS=${WORK}/corpus" MITCAD_CORPUS_JOBS=1
            "TMPDIR=${temporary}"
            "${CMAKE_COMMAND}" "-DCLI=${CMAKE_COMMAND}" "-DWORK=${WORK}/run"
            -P "${CMAKE_CURRENT_LIST_DIR}/sldprt-corpus.cmake"
    OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(NOT out MATCHES "\\(${imported} imported, ${copies} copies")
    message(FATAL_ERROR "not ${imported} imported and ${copies} copies:\n${out}")
  endif()
endfunction()

run(1 1)
file(STRINGS "${WORK}/run/hashes.txt" kept)
list(LENGTH kept count)
if(NOT count EQUAL 2)
  message(FATAL_ERROR "${count} hashes kept, not 2")
endif()
run(1 1)
# (The times are kept in whole seconds.)
execute_process(COMMAND "${CMAKE_COMMAND}" -E sleep 2)
file(WRITE "${WORK}/corpus/b.sldprt" "another part..")
run(2 0)

file(GLOB left RELATIVE "${WORK}/run" "${WORK}/run/*")
list(SORT left)
if(NOT left STREQUAL "hashes.txt;listed-census.txt;reports.tar")
  message(FATAL_ERROR "the work folder holds other files than the shared ones: ${left}")
endif()
execute_process(COMMAND "${CMAKE_COMMAND}" -E tar tf "${WORK}/run/reports.tar" OUTPUT_VARIABLE reports)
string(REGEX MATCHALL "[0-9a-f]+\\.json" reports "${reports}")
list(LENGTH reports count)
if(NOT count EQUAL 2)
  message(FATAL_ERROR "${count} reports in the archive, not 2")
endif()
message("the kept hashes: copies counted, a changed file read again; the parts' files not in the work folder")
