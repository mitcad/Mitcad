# SPDX-License-Identifier: MIT
# NPT's sizes 14 OD and 24 OD, the smallest and the largest of the OD sizes
# (mitcad#6754; npt-od-threads-test.py): a hole and a shaft of each take the
# thread cosmetic and modeled, their volumes those of ASME B1.20.1's
# dimensions. A test a size, so that each stays short: a modeled thread this
# large is the time of it.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(size 14 24)
    add_test(NAME cli.npt_od_threads_${size}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/npt-od-threads-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/npt-od-threads-${size}"
              --size ${size})
    set_tests_properties(cli.npt_od_threads_${size} PROPERTIES TIMEOUT 400
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endforeach()
endif()
