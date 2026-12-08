# SPDX-License-Identifier: MIT
# The reported row of slots along an arc (mitcad#3525, GitHub
# mitcad/Mitcad#1170, sketch-pattern-guide-reported-test.py) on the
# reporter's design under MITCAD_MITCAD_REPORTED in github-1174/: its
# Sketch5's slot in a Rectangular Pattern of five, 14 mm apart, the arc as
# Guide Curve and the lower cap center as Guided Point: the tops level, the
# lower cap centers on the arc, every slot closed and cut by Extrude5; the
# arc made smaller, the slots follow; saved and opened again, the same.
# Skipped without the folder or the archive.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sketch_pattern_guide_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sketch-pattern-guide-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sketch-pattern-guide-reported")
  set_tests_properties(cli.sketch_pattern_guide_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sketch pattern guide reported: skipped")
endif()
