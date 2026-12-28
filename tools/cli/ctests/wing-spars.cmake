# SPDX-License-Identifier: MIT
# The spars of a Wing Structure (mitcad#7196; wing-spars-test.py) with the
# real kernel. tests/wing_spars.json: tubes, bars, caps with a web, their
# openings (a hole of just 12.3 mm for a tube of 12 mm, slots, one through a
# leaning rib) and their clearances, straight members that stay straight, one
# that follows the wing, and their materials, against
# tools/wing-structure-reference.py; then tubes with corners, recesses in both
# surfaces, a spar on a sketch's arc, thick conforming ribs with openings and
# with caps and bars let into them, and conforming ribs in which the members
# of two panels meet at an angle.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME geometry.wing_spars
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-spars-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/wing-spars")
  set_tests_properties(geometry.wing_spars PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
