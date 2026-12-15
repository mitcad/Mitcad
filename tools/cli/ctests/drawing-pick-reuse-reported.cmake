# SPDX-License-Identifier: MIT
# An annotation tool's picks on a large exploded assembly view answer at
# once on the reporter's design of MitCad Cloud report #1907 (mitcad#4888),
# found by its content id in cloud-1907/ under MITCAD_MITCAD_REPORTED, with
# the real kernel (drawing-pick-reuse-reported-test.py): the sheet drawn and
# its picks prepared, the Balloon tool's hover and click and the Dimension
# tool's Auto at corners of the exploded view each answer, the same when
# asked again and then well under a second, and no pick projects the whole
# view again (skipped without the design; the mock kernel's case is in
# core/model-tests/drawing-views' pick_reuse_4888_tests).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.drawing_pick_reuse_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-pick-reuse-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/drawing-pick-reuse-reported")
  set_tests_properties(cli.drawing_pick_reuse_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "drawing pick reuse reported: skipped")
  if(WIN32)
    set_property(TEST cli.drawing_pick_reuse_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
