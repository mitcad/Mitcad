# SPDX-License-Identifier: MIT
# Portable timeline inspection also runs on Linux and the Windows Mesa VM.
# macOS uses its platform wrapper in MacUiTests.cmake.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND NOT APPLE)
  set(timeline_ui_test "app.ui-${selection_ui_platform}-timeline-inspection")
  selection_ui_command_prefix(260)
  add_test(NAME "${timeline_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-timeline-inspection-test.py"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-timeline-inspection"
            "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties("${timeline_ui_test}" PROPERTIES TIMEOUT 360 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${timeline_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()
