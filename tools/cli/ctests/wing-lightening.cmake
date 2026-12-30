# SPDX-License-Identifier: MIT
# The openings that make a Wing Structure's ribs lighter (mitcad#7785;
# wing-lightening-test.py) with the real kernel: every shape with the widths
# asked for, a spar moved into an opening, ribs left out, and openings without
# room.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME geometry.wing_lightening
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-lightening-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/wing-lightening")
  set_tests_properties(geometry.wing_lightening PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
