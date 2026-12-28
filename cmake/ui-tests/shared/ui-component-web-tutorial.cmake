# SPDX-License-Identifier: MIT
# A tutorial beside Insert > Component from Web (mitcad#1579), a run of its
# own of tools/ui-component-web-test.py, whose workflow is
# app.ui-*-component-web (ui-component-web.cmake); not on macOS, as before.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(web_tutorial_ui_test "app.ui-${selection_ui_platform}-component-web-tutorial")
  selection_ui_command_prefix(405)
  add_test(NAME "${web_tutorial_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-component-web-test.py" tutorial
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-component-web-tutorial"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
  set_tests_properties("${web_tutorial_ui_test}" PROPERTIES TIMEOUT 420 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${web_tutorial_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()
