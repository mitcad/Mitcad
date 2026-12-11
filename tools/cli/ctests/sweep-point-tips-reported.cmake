# SPDX-License-Identifier: MIT
# Points as a sweep's profiles (mitcad#4115) on the reporter's design of
# MitCad Cloud report #1479, found by its content id in cloud-1479/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (sweep-point-tips-reported-test.py): the sweep of the design's profile
# along its corner-to-corner curve with the curve's two end points as
# profiles, and the loft of point, profile and point along that curve, are
# each one valid solid reaching both ends within 0.01 mm; a point away from
# the ends is refused in words (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sweep_point_tips_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sweep-point-tips-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sweep-point-tips-reported")
  set_tests_properties(cli.sweep_point_tips_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sweep point tips reported: skipped")
endif()
