# SPDX-License-Identifier: MIT
# The dealing of the .sldprt corpus (mitcad#6059): sldprt-corpus.cmake on
# planted parts, a times file of its own and a stand-in for mitcad-cli that
# notes each part it is given. Over two shares and two slow ones every
# content is imported once, the two parts of 30 s or more by the slow
# shares and no other, and a copy is counted with its content; a listed
# part that is not there and one listed with another size are no error.
# Then the real times: the slow parts, when there are any, two a share at
# most, the others' shares even, and the slow tests' lines in the
# categories there only with a slow part (mitcad#6195).
#
#   cmake -DSCRIPT=<sldprt-corpus.cmake> -DTIMES=<sldprt-corpus-times.txt>
#         -DCATEGORIES=<test-categories.tsv> -DWORK=<dir>
#         -P sldprt-corpus-deal-test.cmake

cmake_minimum_required(VERSION 3.24)

foreach(var SCRIPT TIMES CATEGORIES WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "sldprt-corpus-deal-test.cmake needs -D${var}=...")
  endif()
endforeach()

# Nine contents: p1 to p4 of one size, p5 to p9 each of its own; a copy of
# p3 in another folder.
set(corpus "${WORK}/corpus")
file(MAKE_DIRECTORY "${corpus}/copies" "${WORK}/work")
set(filler "")
foreach(i RANGE 1 9)
  if(i GREATER 4)
    string(APPEND filler "x")
  endif()
  file(WRITE "${corpus}/p${i}.sldprt" "planted part ${i}${filler}\n")
  file(SHA256 "${corpus}/p${i}.sldprt" hash)
  string(SUBSTRING "${hash}" 0 8 id_${i})
  file(SIZE "${corpus}/p${i}.sldprt" bytes_${i})
endforeach()
file(WRITE "${corpus}/copies/p3-again.sldprt" "planted part 3\n")

# p1 and p6 are slow; p2 and p7 are listed; p8 is listed with another size
# (a file of that size is not there: it counts as not listed); the last
# line's part is not there.
math(EXPR other_bytes "${bytes_8} + 1000")
file(WRITE "${WORK}/times.txt" "# planted\n${id_1} ${bytes_1} 90\n${id_6} ${bytes_6} 30\n${id_2} ${bytes_2} 29\n${id_7} ${bytes_7} 25\n${id_8} ${other_bytes} 20\n00000000 5 10\n")

set(cli "${WORK}/fake-cli.sh")
file(WRITE "${cli}" "#!/bin/sh\necho \"$(basename \"\$2\" .sldprt)\" >> \"${WORK}/imported.txt\"\necho '{\"pass\": true, \"checks\": [], \"seconds\": 2.5}' > \"\$5\"\n")
file(CHMOD "${cli}" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE)

set(all "")
set(slow_all "")
set(files 0)
foreach(share "1;OFF" "2;OFF" "1;ON" "2;ON")
  list(GET share 0 k)
  list(GET share 1 slow)
  file(WRITE "${WORK}/imported.txt" "")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env "MITCAD_SLDPRT_CORPUS=${corpus}" MITCAD_CORPUS_JOBS=1
            MITCAD_SLDPRT_MIN_PASS=1
            "${CMAKE_COMMAND}" "-DCLI=${cli}" "-DWORK=${WORK}/work" "-DSHARD=${k}" -DSHARDS=2
            "-DTIMES=${WORK}/times.txt" "-DSLOW=${slow}" -P "${SCRIPT}"
    OUTPUT_VARIABLE out ERROR_VARIABLE err RESULT_VARIABLE status)
  set(log "${out}${err}")
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "share ${k} (slow ${slow}) failed (${status}):\n${log}")
  endif()
  if(NOT log MATCHES "sldprt corpus: part ${k} of 2[^:]*: ([0-9]+) parts")
    message(FATAL_ERROR "share ${k} (slow ${slow}) does not say its parts:\n${log}")
  endif()
  math(EXPR files "${files} + ${CMAKE_MATCH_1}")
  if(NOT log MATCHES "sldprt corpus: step times: dealt in [0-9]+ s, imported in [0-9]+ s \\([0-9]+ s of imports\\), counted in [0-9]+ s")
    message(FATAL_ERROR "share ${k} (slow ${slow}) does not print its step times:\n${log}")
  endif()
  file(STRINGS "${WORK}/imported.txt" imported)
  list(APPEND all ${imported})
  if(slow)
    list(LENGTH imported count)
    if(NOT count EQUAL 1)
      message(FATAL_ERROR "the slow share ${k} imported ${imported}, not one part")
    endif()
    list(APPEND slow_all ${imported})
  endif()
endforeach()
list(LENGTH all count)
list(SORT all)
set(once "${all}")
list(REMOVE_DUPLICATES once)
# (p3 or its copy, whichever is first in the sorted list.)
list(TRANSFORM once REPLACE "^p3-again$" "p3")
list(SORT once)
if(NOT count EQUAL 9 OR NOT once STREQUAL "p1;p2;p3;p4;p5;p6;p7;p8;p9")
  message(FATAL_ERROR "not every content once: ${all}")
endif()
list(SORT slow_all)
if(NOT slow_all STREQUAL "p1;p6")
  message(FATAL_ERROR "the slow shares imported ${slow_all}, not p1 and p6")
endif()
if(NOT files EQUAL 10)
  message(FATAL_ERROR "${files} files counted over the shares, not the 10 with the copy")
endif()

# The real times, dealt as the tests' registration deals them.
get_filename_component(folder "${SCRIPT}" DIRECTORY)
include("${folder}/sldprt-corpus-deal.cmake")
sldprt_corpus_times_read("${TIMES}")
sldprt_corpus_slow_tests(slow_tests ${sldprt_timed_slow})
if(slow_tests GREATER 0)
  sldprt_corpus_deal(${slow_tests} ${sldprt_timed_slow})
  foreach(k RANGE 1 ${slow_tests})
    list(LENGTH sldprt_dealt_${k} count)
    if(count LESS 1 OR count GREATER 2)
      message(FATAL_ERROR "sldprt.corpus_slow.${k} has ${count} parts, not one or two")
    endif()
  endforeach()
endif()
sldprt_corpus_deal(${SLDPRT_CORPUS_TESTS} ${sldprt_timed_other})
foreach(k RANGE 1 ${SLDPRT_CORPUS_TESTS})
  if(sldprt_dealt_${k}_seconds GREATER 30)
    message(FATAL_ERROR "sldprt.corpus.${k} has ${sldprt_dealt_${k}_seconds} s of listed parts beside its short ones, more than 30 s: more tests (SLDPRT_CORPUS_TESTS)")
  endif()
endforeach()

# The number of slow tests: none without a slow part, else two parts each
# at most.
foreach(case "0" "1;a" "1;a;b" "2;a;b;c" "6;a;b;c;d;e;f;g;h;i;j;k;l")
  list(POP_FRONT case expected)
  sldprt_corpus_slow_tests(tests ${case})
  if(NOT tests EQUAL expected)
    message(FATAL_ERROR "${tests} slow tests for the parts \"${case}\", not ${expected}")
  endif()
endforeach()

# The slow tests' lines in the categories: their family and twice-daily
# while there is a slow part, none without one.
file(STRINGS "${CATEGORIES}" lines REGEX "^sldprt\\.corpus_slow\\.")
set(kinds "")
foreach(line IN LISTS lines)
  if(line MATCHES "^sldprt\\.corpus_slow\\.\\*\t([a-z-]+)\t")
    list(APPEND kinds "${CMAKE_MATCH_1}")
  else()
    list(APPEND kinds "another line")
  endif()
endforeach()
if(kinds)
  list(SORT kinds)
endif()
set(expected "")
if(slow_tests GREATER 0)
  set(expected "family;twice-daily")
endif()
if(NOT "${kinds}" STREQUAL "${expected}")
  message(FATAL_ERROR "tools/test-categories.tsv has \"${kinds}\" for sldprt.corpus_slow.*, not \"${expected}\" as ${slow_tests} slow tests need")
endif()
message("sldprt corpus deal: ok")
