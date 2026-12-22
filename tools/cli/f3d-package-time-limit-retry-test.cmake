# SPDX-License-Identifier: MIT
# A linked package run again after its time limit (mitcad#5892; registered
# in ctests/f3d-package-time-limit-retry.cmake, which says what it checks).
#
# cmake -DCLI=<mitcad-cli> -DPACKAGE=<Package.f3z> -DWORK=<folder>
#       -P f3d-package-time-limit-retry-test.cmake

foreach(var CLI PACKAGE WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "f3d-package-time-limit-retry-test.cmake needs -D${var}=...")
  endif()
endforeach()
file(MAKE_DIRECTORY "${WORK}")
set(retried "${WORK}/retried.mitcad")
set(plain "${WORK}/plain.mitcad")
set(report "${WORK}/retried.json")

# The import whose first try stalls, with a limit over before it runs again.
set(ENV{MITCAD_IMPORT_STALL} first)
set(ENV{MITCAD_IMPORT_TRACE} 1)
execute_process(COMMAND "${CLI}" import-f3d "${PACKAGE}" --save "${retried}" --report "${report}"
                        --hang-limit 0.5 --time-limit 0.001
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
unset(ENV{MITCAD_IMPORT_STALL})
unset(ENV{MITCAD_IMPORT_TRACE})
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the import run again after its time limit failed (${status}):\n${out}${err}")
endif()
foreach(pattern
    "documents referred to: 2 linked from their files, 0 not"
    "Placed bodies: 3"
    "center of mass \\[55\\.000, 5\\.000, 5\\.000\\]"
    "center of mass \\[5\\.000, 55\\.000, 25\\.000\\]"
    "center of mass \\[5\\.000, 105\\.000, 25\\.000\\]")
  if(NOT out MATCHES "${pattern}")
    message(FATAL_ERROR "no '${pattern}' in the output of the import run again:\n${out}${err}")
  endif()
endforeach()

# The report: the try given up before its first item, and the try run again
# with the deadline over (not a limit started again).
file(READ "${report}" json)
foreach(pattern
    "the geometry kernel did not return for 0\\.5 s on the import before its first item; it runs again with the time limit over"
    "the import's time limit of 0\\.001 s was over when it ran again")
  if(NOT json MATCHES "${pattern}")
    message(FATAL_ERROR "no '${pattern}' in the report of the import run again:\n${json}")
  endif()
endforeach()
if(json MATCHES "the stored bodies come in without the timeline")
  message(FATAL_ERROR "the import run again took the stored bodies alone:\n${json}")
endif()

# The trace: each phase with the memory, the tries, and the save.
foreach(pattern
    "Package\\.f3z: reading the file; memory "
    "Package\\.f3z: try 1 made no progress for 0\\.5 s at its start: given up"
    "Package\\.f3z: try 2 starts; memory [^\n]*, 0\\.0 s of the time limit left"
    "Package\\.f3z: try 2 ended"
    "import: the design saved in ")
  if(NOT err MATCHES "${pattern}")
    message(FATAL_ERROR "no '${pattern}' in the trace of the import run again:\n${err}")
  endif()
endforeach()

# The saved design reopens with the three bodies in their occurrences.
execute_process(COMMAND "${CLI}" info "${retried}" --json --properties
                RESULT_VARIABLE status OUTPUT_VARIABLE info ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the saved design does not reopen (${status}):\n${info}${err}")
endif()
string(JSON bodies LENGTH "${info}" properties bodies)
if(NOT bodies EQUAL 3)
  message(FATAL_ERROR "the reopened design has ${bodies} bodies, not 3:\n${info}")
endif()
foreach(index RANGE 0 2)
  string(JSON occurrence GET "${info}" properties bodies ${index} occurrence)
  if(occurrence STREQUAL "")
    message(FATAL_ERROR "a body of the reopened design is in no occurrence:\n${info}")
  endif()
endforeach()

# The same design as the package's import without a stall or a limit.
execute_process(COMMAND "${CLI}" import-f3d "${PACKAGE}" --save "${plain}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the package's plain import failed (${status}):\n${out}${err}")
endif()
execute_process(COMMAND "${CLI}" diff "${plain}" "${retried}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0 OR NOT out MATCHES "\nNo differences\n$")
  message(FATAL_ERROR "the import run again differs from the plain one (${status}):\n${out}${err}")
endif()
