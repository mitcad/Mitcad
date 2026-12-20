# SPDX-License-Identifier: MIT
# The .sldprt corpus test's lines per part (mitcad#5581), on two planted
# parts: sldprt-corpus.cmake runs with a stand-in for mitcad-cli (a shell
# script that copies each part's planted report) and must print each part's
# parametric sketches of those read (`-` where its history was not
# replayed) and the sketch that did not come in parametric, by its place in
# the history, with the replay's notes of it, the part's stem replaced; and
# the extrusions whose file lists their regions, counted by what the replay
# made of the list, the one not taken with why (mitcad#5733). A second
# run whose stand-in crashes on one part must fail naming that part, not
# taking its report of the first run for this run's, with the count of
# the imports in its message.
#
#   cmake -DSCRIPT=<sldprt-corpus.cmake> -DWORK=<dir> -P sldprt-corpus-sketch-lines-test.cmake

cmake_minimum_required(VERSION 3.24)

foreach(var SCRIPT WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "sldprt-corpus-sketch-lines-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(corpus "${WORK}/corpus")
set(reports "${WORK}/reports")
file(MAKE_DIRECTORY "${corpus}" "${reports}" "${WORK}/work")

# Two parts of their own contents.
file(WRITE "${corpus}/alpha.sldprt" "the first planted part\n")
file(WRITE "${corpus}/beta.sldprt" "the second planted part\n")
file(SHA256 "${corpus}/alpha.sldprt" hash)
string(SUBSTRING "${hash}" 0 8 alpha)
file(SHA256 "${corpus}/beta.sldprt" hash)
string(SUBSTRING "${hash}" 0 8 beta)

# Their reports: the first replayed, one of its two sketches partial (its
# notes name the part's stem and hold a semicolon); the second not replayed.
file(WRITE "${corpus}/alpha.json" [=[
{"pass": true, "checks": [], "seconds": 1.0,
 "history": {"replayed": true,
  "counts": {"sketch": {"read": 2, "translated": 2}},
  "by_kind": {"sketch": {"parametric": 1, "partial": 1}},
  "replay": {"replay_result": "matching",
   "items": [{"index": 0, "name": "Sketch1", "type": "Sketch", "outcome": "parametric"},
             {"index": 1, "name": "Sketch2", "type": "Sketch", "outcome": "partial"}],
   "text": "alpha: 4 timeline items\n     0 Sketch1   Sketch   parametric -> F1\n     1 Sketch2   Sketch   partial    -> F2: left out: an offset of alpha; one more note\n     2 Boss1   ExtrudeFeature   parametric -> F3: the profiles as decoded; the regions the file lists\n     3 Cut1   ExtrudeFeature   parametric -> F4: the profiles as decoded; the regions the file lists are not taken: a region of 12.5 mm2 it lists keeps its material in the stored bodies at 9 of its 10 points with material before it\n"}}}
]=])
file(WRITE "${corpus}/beta.json" [=[
{"pass": false, "checks": [{"name": "bodies stored", "pass": false}], "seconds": 0.5,
 "history": {"replayed": false,
  "counts": {"sketch": {"read": 1, "translated": 1}},
  "replay": {"replay_result": "differs"}}}
]=])

# The stand-in: import-sldprt <part> --check --report <report>.
set(cli "${WORK}/fake-cli.sh")
file(WRITE "${cli}" "#!/bin/sh\ncp \"\${2%.sldprt}.json\" \"\$5\"\n")
file(CHMOD "${cli}" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE)

execute_process(
  COMMAND "${CMAKE_COMMAND}" -E env "MITCAD_SLDPRT_CORPUS=${corpus}" MITCAD_CORPUS_JOBS=1
          MITCAD_SLDPRT_MIN_PASS=0
          "${CMAKE_COMMAND}" "-DCLI=${cli}" "-DWORK=${WORK}/work" -P "${SCRIPT}"
  OUTPUT_VARIABLE out ERROR_VARIABLE err RESULT_VARIABLE status)
set(log "${out}${err}")
if(NOT status EQUAL 0)
  message(FATAL_ERROR "sldprt-corpus.cmake failed (${status}):\n${log}")
endif()

foreach(expected
    "sldprt corpus: 1 of 2 parts replayed with their feature history"
    "sldprt corpus: sketches by part (parametric/read): ${alpha} 1/2, ${beta} -/1\n"
    "sldprt corpus: part ${alpha}: sketch #1 partial: F2: left out: an offset of <part>, one more note\n"
    "sldprt corpus: extrusions whose file lists their regions, checked against the stored bodies: 2: 1 take the regions the file lists, 0 those and the regions the stored bodies show they emptied, 1 are chosen by the stored bodies (the list not taken)\n"
    "sldprt corpus: part ${alpha}: item #3: the regions the file lists are not taken: a region of 12.5 mm2 it lists keeps its material in the stored bodies at 9 of its 10 points with material before it\n")
  string(FIND "${log}" "${expected}" at)
  if(at LESS 0)
    message(FATAL_ERROR "missing \"${expected}\" in:\n${log}")
  endif()
endforeach()
foreach(unexpected "Sketch2" "sketch #0" "part ${beta}: sketch")
  string(FIND "${log}" "${unexpected}" at)
  if(NOT at LESS 0)
    message(FATAL_ERROR "unexpected \"${unexpected}\" in:\n${log}")
  endif()
endforeach()

# A second run whose stand-in writes no report for the second part (a
# crash): its report of the first run, still in the work folder, is not
# taken for this run's; the run fails naming the part, with the imports'
# count (not a feature count of the census).
set(crash_cli "${WORK}/fake-cli-crash.sh")
file(WRITE "${crash_cli}" "#!/bin/sh\ncase \"\$2\" in\n  *beta.sldprt) echo \"stand-in crash of \$2\" >&2; exit 3 ;;\nesac\ncp \"\${2%.sldprt}.json\" \"\$5\"\n")
file(CHMOD "${crash_cli}" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE)
execute_process(
  COMMAND "${CMAKE_COMMAND}" -E env "MITCAD_SLDPRT_CORPUS=${corpus}" MITCAD_CORPUS_JOBS=1
          MITCAD_SLDPRT_MIN_PASS=0
          "${CMAKE_COMMAND}" "-DCLI=${crash_cli}" "-DWORK=${WORK}/work" -P "${SCRIPT}"
  OUTPUT_VARIABLE out ERROR_VARIABLE err RESULT_VARIABLE status)
set(log "${out}${err}")
if(status EQUAL 0)
  message(FATAL_ERROR "sldprt-corpus.cmake passed with a part without a report:\n${log}")
endif()
foreach(expected
    "sldprt corpus: 1 no report\n"
    "sldprt corpus: part ${beta} ended without a report: the import ended with 3, no report written; its errors' end: stand-in crash of "
    "sldprt corpus: 1 of 2 imports ended without a report (1 of 2 parts)")
  string(FIND "${log}" "${expected}" at)
  if(at LESS 0)
    message(FATAL_ERROR "missing \"${expected}\" in:\n${log}")
  endif()
endforeach()
foreach(unexpected "beta.sldprt" "part ${alpha} ended without a report")
  string(FIND "${log}" "${unexpected}" at)
  if(NOT at LESS 0)
    message(FATAL_ERROR "unexpected \"${unexpected}\" in the second run:\n${log}")
  endif()
endforeach()
message("sldprt corpus sketch lines: ok")
