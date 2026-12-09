# SPDX-License-Identifier: MIT
# A local section's depth picked on a view across it, on the real kernel
# (mitcad#3930, follow-up of mitcad#3854; drawing-local-section-depth-test.py):
# through mitcad-cli mcp, a stepped block with two holes along X, its front
# view and the view projected to its right; a local section of the front
# view within a rectangle, its depth picked by a click at a hole's centre on
# the side view: cut through the hole's axis (its band unhatched, the other
# hole's hatched), hatched inside the rectangle only; the hole moved, the
# cut follows it; the depth picked again on the step's riser, the step made
# deeper, the cut follows the riser; the depth value changed, the pick kept;
# the step suppressed and the side view deleted: said on the view in words,
# cut at the depth value; each undone.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.drawing_local_section_depth
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-local-section-depth-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/drawing-local-section-depth")
  set_tests_properties(cli.drawing_local_section_depth PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
