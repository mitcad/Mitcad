# SPDX-License-Identifier: MIT
# Revolve of a body face that reaches past the revolve axis on the reported
# design of MitCad Cloud report #2269 (mitcad#5888), in cloud-2269/ under
# MITCAD_MITCAD_REPORTED (revolve-face-across-axis-reported-test.py): the
# split channel's turned piece's face, whose outline leans 0.64 mm past the
# edge it turns about, turned up to the other piece's facing end and by the
# angle, Join, previews and commits one valid bend of the expected volume
# and follows Move1's angle from -23 to -30 degrees (skipped without the
# design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.revolve_face_across_axis_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/revolve-face-across-axis-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/revolve-face-across-axis-reported")
  set_tests_properties(cli.revolve_face_across_axis_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "revolve face across axis reported: skipped")
endif()
