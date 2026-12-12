# SPDX-License-Identifier: MIT
# Blend Curve from a sketch arc's end to a Helix Curve's start on the reported
# design of MitCad Cloud report #1644 (mitcad#4332), in cloud-1644/ under
# MITCAD_MITCAD_REPORTED (blend-curve-helix-reported-test.py): the blend
# joins the pigtail's arc to HelixCurve1's start, a Composite Curve of the
# arc, the blend and the helix is one path a Pipe makes one valid solid of,
# and the same with the helix lifted by Move/Copy (skipped without the
# design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.blend_curve_helix_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/blend-curve-helix-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/blend-curve-helix-reported")
  set_tests_properties(cli.blend_curve_helix_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "blend curve helix reported: skipped")
endif()
