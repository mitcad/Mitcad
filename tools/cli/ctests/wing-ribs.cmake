# SPDX-License-Identifier: MIT
# The ribs of a Wing Structure (mitcad#7196; wing-ribs-test.py) with the real
# kernel. tests/wing_ribs.json, on a straight wing and on a swept, tapered,
# twisted and raised one: where the distributions put them, ribs left out,
# added and changed, leaning ribs, room for a skin, ribs that follow the wing
# across their thickness, and both halves, against
# tools/wing-structure-reference.py; then the ribs, a spar and the room for a
# skin in a panel with an elliptical chord.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME geometry.wing_ribs
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-ribs-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/wing-ribs")
  set_tests_properties(geometry.wing_ribs PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
