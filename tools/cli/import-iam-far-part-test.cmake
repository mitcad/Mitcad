# SPDX-License-Identifier: MIT
# An .iam assembly with a part 26 000 km from the rest (mitcad#7093;
# cli.import_iam_far_part): mitcad_ipt::testassembly::far_assembly, three
# 10 mm cubes near each other and one at x = 2.6e10 mm, without the
# transforms the file displays them with. The import warns of it in words,
# once, and in its report and its notices names the occurrence; it says that
# the placements could not be compared; and the far one stays where the file
# has it, in the saved design too.
#
# cmake -DCLI=<mitcad-cli> -DASSEMBLY=<far.iam> -DWORK=<dir> -P import-iam-far-part-test.cmake
cmake_minimum_required(VERSION 3.25)
file(MAKE_DIRECTORY "${WORK}")

function(expect what text regex)
  if(NOT text MATCHES "${regex}")
    message(FATAL_ERROR "${what}: no '${regex}' in:\n${text}")
  endif()
  message("ok   ${what}")
endfunction()

execute_process(
  COMMAND "${CLI}" import-iam "${ASSEMBLY}" --report "${WORK}/far.json" --save "${WORK}/far.mitcad"
  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "import-iam ended with ${status}:\n${out}${err}")
endif()
expect("four occurrences placed" "${out}" "Imported assembly far\\.iam: 4 occurrences placed")
expect("the warning in words" "${out}"
  "warning: 1 component is placed very far from the rest of the assembly, as the file places it\\. Fit leaves it out of the view\\.\n")
string(REGEX MATCHALL "very far from the rest" warned "${out}")
list(LENGTH warned count)
if(NOT count EQUAL 1)
  message(FATAL_ERROR "the warning is given ${count} times:\n${out}")
endif()
expect("the placements not compared" "${out}"
  "check: the placements could not be compared: the file does not keep where it displayed them\n")
if(out MATCHES "0 of 0 placements")
  message(FATAL_ERROR "the report says 0 of 0 placements agree:\n${out}")
endif()
expect("the bodies' boxes compared" "${out}" "check: 4 of 4 parts. bodies lie within their stored range boxes")
expect("the log names it" "${err}" "1 components far from the rest: cube:4 \\(O4\\) 25999999990\\.000 mm")

# The JSON report: how many, which, how far.
file(READ "${WORK}/far.json" report)
function(expect_json wanted)
  string(JSON value GET "${report}" ${ARGN})
  if(NOT value STREQUAL wanted)
    message(FATAL_ERROR "the report's ${ARGN} is '${value}', not '${wanted}'")
  endif()
  message("ok   the report's ${ARGN}: ${value}")
endfunction()
expect_json(1 far_components count)
expect_json(O4 far_components components 0 occurrence)
expect_json(1 far_components components 0 bodies)
expect_json(0 display compared)
# Its notice has the occurrence as its place, and no name in its words.
string(JSON notices LENGTH "${report}" notices)
set(placed FALSE)
math(EXPR last "${notices} - 1")
foreach(i RANGE ${last})
  string(JSON message GET "${report}" notices ${i} message)
  if(message MATCHES "very far from the rest")
    expect_json(warning notices ${i} level)
    expect_json(occurrence notices ${i} places 0 kind)
    expect_json(O4 notices ${i} places 0 path)
    set(placed TRUE)
  endif()
endforeach()
if(NOT placed)
  message(FATAL_ERROR "no notice of the far component")
endif()

# Where the file places it, and the near ones too.
execute_process(COMMAND "${CLI}" info "${WORK}/far.mitcad" RESULT_VARIABLE status OUTPUT_VARIABLE info ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "info ended with ${status}:\n${info}${err}")
endif()
expect("the far placement kept" "${info}"
  "bounding box \\[26000000000\\.000, 0\\.000, 0\\.000\\] - \\[26000000010\\.000, 10\\.000, 10\\.000\\]")
expect("a near placement kept" "${info}"
  "bounding box \\[-17\\.000, 20\\.000, -20\\.000\\] - \\[-7\\.000, 30\\.000, -10\\.000\\]")
