# SPDX-License-Identifier: MIT
# Wings of several sections (mitcad#7196) with the real kernel, against the
# sections' and the tips' own formulas (wing_shapes.py).
# wing-sections-test.py: tests/wing_sections.json (two panels with a kink, a
# panel split, both halves in one solid and a body for every panel), and the
# ticket's reference wing: shared stations, linked and mixed airfoils, splits,
# bodies, features that stay, elliptical chords. wing-tips-test.py:
# tests/wing_tips.json (each kind of wingtip sewn to its panel), and the six
# on the reference wing, changed, exported, and aligned to a line of the chord.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.wing_sections
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-sections-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/wing-sections")
  set_tests_properties(cli.wing_sections PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  add_test(NAME cli.wing_tips
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-tips-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/wing-tips")
  set_tests_properties(cli.wing_tips PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
