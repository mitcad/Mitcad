# SPDX-License-Identifier: MIT
# Assistant setup uses private config homes and a compiled stub on each platform.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND TARGET test_assistant_client
   AND Python3_Interpreter_FOUND AND selection_ui_platform)
  set(assistant_ui_test "app.ui-${selection_ui_platform}-assistant-setup")
  selection_ui_command_prefix(240)
  add_test(NAME "${assistant_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-assistant-setup-test.py"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "$<TARGET_FILE:test_assistant_client>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-assistant-setup"
            "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties("${assistant_ui_test}" PROPERTIES TIMEOUT 600 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "windows")
    # Its copy buttons write the system clipboard and the driver reads it
    # back. On Windows every test of one ssh logon shares that clipboard,
    # so the tests that write it do not run at once (MesaRuntime.cmake);
    # a Linux test has its X server's own.
    set_property(TEST "${assistant_ui_test}" PROPERTY RESOURCE_LOCK system_clipboard)
  endif()
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${assistant_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()
