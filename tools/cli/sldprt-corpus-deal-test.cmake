# SPDX-License-Identifier: MIT
# The dealing of the .sldprt corpus (mitcad#6059): sldprt-corpus.cmake on
# planted parts, a times file of its own and a stand-in for mitcad-cli that
# notes each part it is given. Over two shares and two slow ones every
# content is imported once, the two parts of 30 s or more by the slow
# shares and no other, and a copy is counted with its content; a listed
# part that is not there and one listed with another size are no error.
# Then the parts with expected outcomes (mitcad#2930), on a table of its
# own: met ones pass, each checked by one share or slow share, one that is
# not in the corpus is reported by the first share alone; a missed one fails
# the share that imports it, naming the id, with the second import's trace;
# and the real table is read. Then the real times: the slow parts, when
# there are any, two a share at most, the others' shares even, and the slow
# tests' lines in the categories there only with a slow part (mitcad#6195).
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

# The parts with expected outcomes. The stand-in prints a planted import,
# writes its report and, asked for it, its design; with the second import's
# trace variable it writes a line of the trace instead.
file(WRITE "${WORK}/planted-output.txt" [=[
  feature history: extrude 1/1, sketch 2/2; replayed, its result is the stored bodies
  planted: 3 timeline items: 3 parametric, 0 partial, 0 fallback, 0 skipped
       0 Sketch1   Sketch   parametric -> F1
       1 Sketch2   Sketch   parametric -> F2
       2 Boss1   ExtrudeFeature   parametric -> F3: the profiles as decoded; one [note]
pass
]=])
file(WRITE "${WORK}/planted-report.json" [=[
{"pass": true, "checks": [], "seconds": 2.5,
 "history": {"replayed": true, "replay": {"replay_result": "matching"}}}
]=])
file(WRITE "${WORK}/planted-design.json" [=[
{"features": [
  {"uid": "F1", "type": "sketch", "offsets": [{"id": "k1", "derived": true}, {"id": "k2"}]},
  {"uid": "F2", "type": "sketch", "offsets": [{"id": "k1"}]},
  {"uid": "F3", "type": "extrude"}]}
]=])
set(planted_cli "${WORK}/fake-cli-planted.sh")
file(WRITE "${planted_cli}" "#!/bin/sh\necho \"Imported \$(basename \"\$2\")\"\ncat \"${WORK}/planted-output.txt\"\nif [ -n \"\$MITCAD_IMPORT_TRACE_LACK\" ]; then echo 'import: [0.10] listed check: planted' >&2; fi\nif [ -n \"\$5\" ]; then cp \"${WORK}/planted-report.json\" \"\$5\"; fi\nif [ \"\$6\" = --save ]; then cp \"${WORK}/planted-design.json\" \"\$7\"; fi\n")
file(CHMOD "${planted_cli}" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE)
function(run_expected table k slow status_out log_out)
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env "MITCAD_SLDPRT_CORPUS=${corpus}" MITCAD_CORPUS_JOBS=1
            MITCAD_SLDPRT_MIN_PASS=1
            "${CMAKE_COMMAND}" "-DCLI=${planted_cli}" "-DWORK=${WORK}/work" "-DSHARD=${k}" -DSHARDS=2
            "-DTIMES=${WORK}/times.txt" "-DEXPECTED=${table}" "-DSLOW=${slow}" -P "${SCRIPT}"
    OUTPUT_VARIABLE out ERROR_VARIABLE err RESULT_VARIABLE status)
  set(${status_out} "${status}" PARENT_SCOPE)
  set(${log_out} "${out}${err}" PARENT_SCOPE)
endfunction()

# All met: a slow part, one with a copy, one the times list with another
# size; the last is not in the corpus.
file(WRITE "${WORK}/expected-met.txt" "# planted\n${id_1} ${bytes_1}\n  counts extrude 1/1, sketch 2/2\n  replayed\n\n${id_3} ${bytes_3}\n  row Boss1 +ExtrudeFeature +parametric -> F3: the profiles as decoded, one .note.$\n  none  Sketch +partial\n  seconds 60\n  derived F1\n${id_8} ${bytes_8}\n  derived any\n00000001 5\n  replayed\n")
set(checked "")
set(logs "")
foreach(share "1;OFF" "2;OFF" "1;ON" "2;ON")
  list(GET share 0 k)
  list(GET share 1 slow)
  run_expected("${WORK}/expected-met.txt" ${k} ${slow} status log)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "share ${k} (slow ${slow}) failed with every expected outcome met (${status}):\n${log}")
  endif()
  string(APPEND logs "${log}")
  if(log MATCHES "sldprt corpus: ([0-9]+) of ([0-9]+) listed parts came in as expected \\(listed here: ([^)]*)\\)")
    if(NOT CMAKE_MATCH_1 EQUAL CMAKE_MATCH_2)
      message(FATAL_ERROR "share ${k} (slow ${slow}) passed with a missed part:\n${log}")
    endif()
    string(REPLACE ", " ";" here "${CMAKE_MATCH_3}")
    list(APPEND checked ${here})
  endif()
  set(reports FALSE)
  if(log MATCHES "sldprt corpus: not found 00000001 ")
    set(reports TRUE)
  endif()
  set(first FALSE)
  if(k EQUAL 1 AND NOT slow)
    set(first TRUE)
  endif()
  if(NOT reports STREQUAL first)
    message(FATAL_ERROR "share ${k} (slow ${slow}): the listed part that is not there is to be reported by the first share alone:\n${log}")
  endif()
endforeach()
set(listed "${id_1}" "${id_3}" "${id_8}")
list(SORT listed)
list(SORT checked)
if(NOT "${checked}" STREQUAL "${listed}")
  message(FATAL_ERROR "the shares checked the listed parts ${checked}, not each of ${listed} once")
endif()
string(REGEX MATCHALL "sldprt corpus: not found [0-9a-f]+" not_found "${logs}")
if(NOT "${not_found}" STREQUAL "sldprt corpus: not found 00000001")
  message(FATAL_ERROR "not the one part reported as not found: ${not_found}")
endif()
string(FIND "${logs}" "sldprt corpus: part ${id_3}: sketches with derived offsets, and how many: F1 1\n" at)
if(at LESS 0)
  message(FATAL_ERROR "the derived offsets of ${id_3} are not printed:\n${logs}")
endif()

# Missed in every way but one: the share with the part fails, the other
# passes.
file(WRITE "${WORK}/expected-missed.txt" "${id_3} ${bytes_3}\n  counts extrude 2/2, sketch 2/2\n  replayed\n  row Boss9\n  none Boss1 +ExtrudeFeature\n  derived F2\n")
set(failed 0)
foreach(k 1 2)
  run_expected("${WORK}/expected-missed.txt" ${k} OFF status log)
  if(NOT status EQUAL 0)
    math(EXPR failed "${failed} + 1")
    foreach(expected
        "sldprt corpus: part ${id_3} did not come in as expected: expected the features \"extrude 2/2, sketch 2/2\", got \"feature history: extrude 1/1, sketch 2/2; replayed, its result is the stored bodies\"; no line \"Boss9\"; a line \"Boss1 +ExtrudeFeature\": \"2 Boss1 "
        "no derived offset in the sketch F2 (the sketches that hold one: \"F1 1\")"
        "import: (0.10) listed check: planted"
        "Imported <part>\n"
        "sldprt corpus: listed parts not as expected: ${id_3}")
      string(FIND "${log}" "${expected}" at)
      if(at LESS 0)
        message(FATAL_ERROR "missing \"${expected}\" in the failed share ${k}:\n${log}")
      endif()
    endforeach()
    foreach(unexpected "p3.sldprt" "p3-again" "its history was not replayed" "is not a full one")
      string(FIND "${log}" "${unexpected}" at)
      if(NOT at LESS 0)
        message(FATAL_ERROR "unexpected \"${unexpected}\" in the failed share ${k}:\n${log}")
      endif()
    endforeach()
  endif()
endforeach()
if(NOT failed EQUAL 1)
  message(FATAL_ERROR "${failed} shares failed on the one missed part, not one")
endif()

# The same part in a child of the parallel run.
file(WRITE "${WORK}/work/${id_3}.missed" "")
execute_process(
  COMMAND "${CMAKE_COMMAND}" "-DCLI=${planted_cli}" "-DWORK=${WORK}/work" -DLIMIT=60
          "-DPART=${corpus}/p3.sldprt" "-DID=${id_3}" "-DEXPECTED=${WORK}/expected-missed.txt" -P "${SCRIPT}"
  OUTPUT_VARIABLE out ERROR_VARIABLE err RESULT_VARIABLE status)
file(READ "${WORK}/work/${id_3}.missed" missed)
if(NOT status EQUAL 0 OR NOT missed MATCHES "^expected the features \"extrude 2/2, sketch 2/2\"")
  message(FATAL_ERROR "a child does not note its missed part (${status}): \"${missed}\"\n${out}${err}")
endif()

# A table with a check there is none of is refused.
file(WRITE "${WORK}/expected-wrong.txt" "${id_3} ${bytes_3}\n  rows Boss1\n")
run_expected("${WORK}/expected-wrong.txt" 1 OFF status log)
if(status EQUAL 0)
  message(FATAL_ERROR "a table with an unknown check was taken:\n${log}")
endif()

# The real times, dealt as the tests' registration deals them.
get_filename_component(folder "${SCRIPT}" DIRECTORY)
include("${folder}/sldprt-corpus-deal.cmake")
sldprt_corpus_times_read("${TIMES}")
# The real table, its parts' sizes those of the times.
include("${folder}/sldprt-corpus-expected.cmake")
sldprt_corpus_expected_read("${folder}/sldprt-corpus-expected.txt")
foreach(id IN LISTS sldprt_expected)
  if(DEFINED sldprt_bytes_${id} AND NOT "${sldprt_bytes_${id}}" STREQUAL "${sldprt_expected_bytes_${id}}")
    message(FATAL_ERROR "${id} has ${sldprt_expected_bytes_${id}} bytes in sldprt-corpus-expected.txt, ${sldprt_bytes_${id}} in the times")
  endif()
endforeach()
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
