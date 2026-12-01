# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)

# The app's import worker writes a design containing the bodies from both
# referenced documents. Check its report and reopen the design to count
# the bodies at their occurrences (mitcad#2703).
file(MAKE_DIRECTORY "${WORK}")
set(design "${WORK}/import.mitcad")
set(result "${WORK}/result.json")
file(REMOVE "${design}" "${result}")
execute_process(
  COMMAND "${APP}" --import-worker "${PACKAGE}" --output "${design}" --result "${result}"
          --hand-off-store "${WORK}/results"
  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status STREQUAL "0")
  message(FATAL_ERROR "Import worker exited with ${status}\n${out}${err}")
endif()

file(READ "${result}" report)
string(JSON references LENGTH "${report}" report designs 0 references)
string(JSON filled GET "${report}" report designs 0 components linked)
if(NOT references EQUAL 2 OR NOT filled EQUAL 3)
  message(FATAL_ERROR "Expected two referenced documents and three filled occurrences\n${report}")
endif()
foreach(index RANGE 0 1)
  string(JSON status GET "${report}" report designs 0 references ${index} status)
  string(JSON found GET "${report}" report designs 0 references ${index} found)
  if(NOT status STREQUAL "linked" OR NOT found STREQUAL "package")
    message(FATAL_ERROR "Expected both documents to be linked from the package\n${report}")
  endif()
endforeach()

execute_process(
  COMMAND "${CLI}" info "${design}" --json --properties
  RESULT_VARIABLE status OUTPUT_VARIABLE info ERROR_VARIABLE err)
if(NOT status STREQUAL "0")
  message(FATAL_ERROR "Could not reopen the imported design (exit ${status})\n${info}${err}")
endif()

string(JSON bodies LENGTH "${info}" properties bodies)
if(NOT bodies EQUAL 3)
  message(FATAL_ERROR "Expected three placed bodies in the reopened design, found ${bodies}\n${info}")
endif()
foreach(index RANGE 0 2)
  string(JSON occurrence GET "${info}" properties bodies ${index} occurrence)
  if(occurrence STREQUAL "")
    message(FATAL_ERROR "Every imported body must be placed in an occurrence\n${info}")
  endif()
endforeach()
