# SPDX-License-Identifier: MIT
# A Wing Structure's detachable joints (mitcad#7785; wing-joiners-test.py)
# with the real kernel: a straight tube at the root, an angled rod between two
# panels, their sockets, the outer panel taken off, sleeves, shells, and
# joiners that do not fit.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME geometry.wing_joiners
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-joiners-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/wing-joiners")
  set_tests_properties(geometry.wing_joiners PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
