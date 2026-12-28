# SPDX-License-Identifier: MIT
# Manufacturing Check with the real kernel (mitcad#7292,
# manufacturing-check-test.py), a method a test: a part with every fault of
# the method once and the same part without them, the measured values within
# 0.01 mm and 0.1 degrees, the places on the part; the printed part's answers
# are design_review's. The tests that end in _holes check a part with 200
# holes, each with the same fault, and are to take under 10 s each.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(method IN ITEMS sheet milling printing molding)
    foreach(part IN ITEMS "" "_holes")
      set(more "")
      if(part)
        set(more --holes)
      endif()
      add_test(NAME cli.manufacturing_check_${method}${part}
        COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/manufacturing-check-test.py"
                --cli "$<TARGET_FILE:mitcad-cli>"
                --work "${CMAKE_CURRENT_BINARY_DIR}/manufacturing-check-${method}${part}"
                --method ${method} ${more})
      set_tests_properties(cli.manufacturing_check_${method}${part} PROPERTIES TIMEOUT 100
        ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
    endforeach()
  endforeach()
endif()
