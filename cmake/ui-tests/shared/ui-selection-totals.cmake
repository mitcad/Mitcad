# SPDX-License-Identifier: MIT
# The selection card's totals, Mass and Material (mitcad#4624, MitCad Cloud
# feedback report 1821): the reported pair of edges' Total length 5736 mm,
# totals past the card's eight blocks, faces, bodies and a component with
# its own body, then Mass and Material from saved settings (a body, a
# component of two materials, totals, a material changed and undone); in
# the Docked and the Floating layout, four runs of the application.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform)
  set(selection_totals_ui_test "app.ui-${selection_ui_platform}-selection-totals")
  selection_ui_command_prefix(509)
  add_test(NAME "${selection_totals_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-selection-totals-test.py"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-selection-totals"
            "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties("${selection_totals_ui_test}" PROPERTIES TIMEOUT 420 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${selection_totals_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()
