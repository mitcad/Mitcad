# SPDX-License-Identifier: MIT
# A standard view of mitcad-cli render frames the part, not its surfaces'
# control points (mitcad#4275; render-framing-test.py): the parts library
# generator's check of a rendered preview finds a speck in an empty picture
# and passes a compact and a long thin part; a body of faces on spline
# surfaces whose control points lie a metre apart
# (tests/render_far_control_points.json) rendered in the iso view spans
# the share of the picture a fitted view gives; sheets in the ground's
# plane are lit from above (mitcad#1738); an assembly with a part 26 000 km
# away (cli.iam_files' far.iam) shows its near parts (mitcad#7852). The
# render steps are skipped where no render worker renders.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.render_framing
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/render-framing-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --worker "$<TARGET_FILE:mitcad-render>"
            --libraries "${PROJECT_SOURCE_DIR}/tools/libraries"
            --script "${CMAKE_CURRENT_SOURCE_DIR}/tests/render_far_control_points.json"
            --far "${exchange}/iam/far.iam"
            --work "${CMAKE_CURRENT_BINARY_DIR}/render-framing")
  # Seconds normally; a hung GPU fails it in two minutes, as cli.render.
  set_tests_properties(cli.render_framing PROPERTIES TIMEOUT 120 FIXTURES_REQUIRED cli_iam
    SKIP_REGULAR_EXPRESSION "render framing: skipped"
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.render_framing APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
