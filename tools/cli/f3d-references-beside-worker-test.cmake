# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)

# An assembly with the documents it refers to side by side in one ordinary
# folder (mitcad#3539): the app's import worker lists the documents before
# the import (the preflight that asks for the missing ones) and finds both
# beside the assembly; the import then takes the same files, links both
# documents and places their bodies at the occurrences.
file(MAKE_DIRECTORY "${WORK}")
set(listing "${WORK}/listing.json")
set(design "${WORK}/import.mitcad")
set(result "${WORK}/result.json")
file(REMOVE "${listing}" "${design}" "${result}")

execute_process(
  COMMAND "${APP}" --import-worker "${ASSEMBLY}" --list-references --result "${listing}"
  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status STREQUAL "0")
  message(FATAL_ERROR "Listing the references exited with ${status}\n${out}${err}")
endif()
file(READ "${listing}" listed)
string(JSON documents LENGTH "${listed}" documents)
if(NOT documents EQUAL 2)
  message(FATAL_ERROR "Expected two documents listed\n${listed}")
endif()

execute_process(
  COMMAND "${APP}" --import-worker "${ASSEMBLY}" --output "${design}" --result "${result}"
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

# Each document listed is found beside the assembly, and the import takes
# the same file for it.
foreach(index RANGE 0 1)
  string(JSON urn GET "${listed}" documents ${index} document)
  string(JSON found GET "${listed}" documents ${index} found)
  string(JSON file GET "${listed}" documents ${index} file)
  if(NOT found STREQUAL "beside the design")
    message(FATAL_ERROR "Expected ${urn} to be found beside the assembly\n${listed}")
  endif()
  set(matched FALSE)
  foreach(other RANGE 0 1)
    string(JSON document GET "${report}" report designs 0 references ${other} document)
    if(document STREQUAL urn)
      string(JSON status GET "${report}" report designs 0 references ${other} status)
      string(JSON imported GET "${report}" report designs 0 references ${other} file)
      if(NOT status STREQUAL "linked" OR NOT imported STREQUAL file)
        message(FATAL_ERROR "Expected ${urn} linked from ${file}\n${report}")
      endif()
      set(matched TRUE)
    endif()
  endforeach()
  if(NOT matched)
    message(FATAL_ERROR "The import does not report ${urn}\n${report}")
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
