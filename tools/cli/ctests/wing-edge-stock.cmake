# SPDX-License-Identifier: MIT
# A Wing Structure's leading and trailing edge stock (mitcad#7785;
# wing-edge-stock-test.py) with the real kernel: the members' volumes, their
# fit with the ribs, setbacks given by hand, a wider strip, bars, and what
# does not fit.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME geometry.wing_edge_stock
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-edge-stock-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/wing-edge-stock")
  set_tests_properties(geometry.wing_edge_stock PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
