# SPDX-License-Identifier: MIT
# The same visible Qt selection-card assertions on every desktop platform.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform)
  set(selection_ui_test "app.ui-${selection_ui_platform}-selection-owners")
  selection_ui_command_prefix(200)
  add_test(NAME "${selection_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-selection-owners-test.py"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-selection-owners"
            "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties("${selection_ui_test}" PROPERTIES TIMEOUT 240 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${selection_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()
