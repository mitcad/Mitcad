# SPDX-License-Identifier: MIT
# Project far from the origin with the real kernel (mitcad#3555, the reported
# case of mitcad#3422; project-far-origin-test.py): a DXF plate with a round
# hole inserted at its own coordinates 215 km from the origin and extruded,
# and the same native profile at the origin. The bore's face projected into
# a sketch on XZ is its rectangle (two rims, two silhouettes 16 mm apart) and
# again adds nothing with the warning that it is in the sketch already; the
# extrusion's side edges and far face's edges picked one at a time into
# sketches on XZ and XY each come in as their line, point or circle, a repeat
# of a line adding nothing; linked and unlinked.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.project_far_origin
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/project-far-origin-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/project-far-origin")
  set_tests_properties(cli.project_far_origin PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
