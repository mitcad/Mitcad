# SPDX-License-Identifier: MIT
# A shaded isometric view paints the nearest face at each point on the
# reporter's design of MitCad Cloud report #1984 (mitcad#5141), found by
# its content id in cloud-1984/ under MITCAD_MITCAD_REPORTED, with the real
# kernel (drawing-shaded-order-reported-test.py): drawing_shading_check of
# view 5 finds no hidden face painted over a nearer one, with Edges on and
# off, and the sheet, the SVG and the PDF paint those faces (skipped
# without the design; the mock kernel's case is in core/model-tests/drawing's
# shaded_order_5141_tests).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.drawing_shaded_order_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-shaded-order-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/drawing-shaded-order-reported")
  set_tests_properties(cli.drawing_shaded_order_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "drawing shaded order reported: skipped")
  if(WIN32)
    set_property(TEST cli.drawing_shaded_order_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
