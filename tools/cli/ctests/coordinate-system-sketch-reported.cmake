# SPDX-License-Identifier: MIT
# Sketches on the reporter's Coordinate System of MitCad Cloud report 2115
# (mitcad#5469), found by the report zip's content id in cloud-2115/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (coordinate-system-sketch-reported-test.py): Create Sketch's and Change
# Sketch Plane's upright sketches on CoordinateSystem1 keep its X and Y, its
# YZ and XZ planes as the triad's X and Y lines store them, the reporter's
# Sketch1 keeps its stored frame, and the sketches follow the coordinate
# system when its points move (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.coordinate_system_sketch_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/coordinate-system-sketch-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/coordinate-system-sketch-reported")
  set_tests_properties(cli.coordinate_system_sketch_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "coordinate system sketch reported: skipped")
endif()
