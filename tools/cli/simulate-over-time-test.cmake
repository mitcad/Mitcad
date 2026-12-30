# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# mitcad-cli simulate --time (mitcad#6152): the design of
# tests/simulation_thermal_over_time.json solved headless, its VTK file at a
# time (the comment names it, the temperatures are there) and its report with
# the whole time's part; a time past the end is refused before the solve.
#
# cmake -DCLI=<mitcad-cli> -DDESIGN=<file.mitcad> -DSTUDY=<name> -DWORK=<folder>
#       -P simulate-over-time-test.cmake

foreach(var CLI DESIGN STUDY WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "simulate-over-time-test.cmake needs -D${var}=...")
  endif()
endforeach()

file(MAKE_DIRECTORY "${WORK}")
set(vtk "${WORK}/at-a-time.vtu")
set(report "${WORK}/report.html")
file(WRITE "${vtk}" "")
file(WRITE "${report}" "")
execute_process(COMMAND "${CLI}" simulate "${DESIGN}" "${STUDY}" --vtk "${vtk}" --time 729.1666 --report "${report}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "simulate ${STUDY} failed (${status}):\n${out}${err}")
endif()
file(READ "${vtk}" text)
foreach(part "thermal analysis over time, at 729.1666 s" "Name=\"temperature\"")
  string(FIND "${text}" "${part}" at)
  if(at EQUAL -1)
    message(FATAL_ERROR "the VTK file lacks “${part}”")
  endif()
endforeach()
# The temperatures there, 68.5225 °C; the file writes its values with an
# exponent (6.85225e1).
if(NOT text MATCHES "Name=\"temperature\"[^<]*[ \n]6\\.85[0-9]*e1[ \n<]")
  message(FATAL_ERROR "the VTK file's temperatures are not 68.52 °C")
endif()
file(READ "${report}" html)
# A value and its unit stay on one line: a no-break space (U+00A0) between them.
string(ASCII 194 160 nbsp)
foreach(part "Thermal analysis over time." "<h3>Over time</h3>" "<td>End time</td><td>24.31${nbsp}min</td>"
        "Highest temperature of the whole time" "Heat brought in by Air" "<h3>Probes over time</h3>"
        "<th>Middle (°C)</th>")
  string(FIND "${html}" "${part}" at)
  if(at EQUAL -1)
    message(FATAL_ERROR "the report lacks “${part}”")
  endif()
endforeach()
execute_process(COMMAND "${CLI}" simulate "${DESIGN}" "${STUDY}" --vtk "${vtk}" --time 5000
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(status EQUAL 0)
  message(FATAL_ERROR "a time past the end was not refused:\n${out}")
endif()
string(FIND "${out}${err}" "the time must be from 0 to" at)
if(at EQUAL -1)
  message(FATAL_ERROR "the refusal does not say the times there are:\n${out}${err}")
endif()
