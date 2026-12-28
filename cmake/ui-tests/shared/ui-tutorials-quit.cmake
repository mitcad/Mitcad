# SPDX-License-Identifier: MIT
# Quitting with a tutorial open (mitcad#2394): the example tutorial started
# from the Start page's card at launch, its page loaded with the bridge and
# its first step started, then MitCad quits with the tutorial pane open (in
# the Docked layout with the Start page shown again over it). CEF ends
# before the window goes; the run must end with exit code 0 and no fatal
# check of the browser component in its log. Two runs of the application,
# each stopped after 300 s (ui-tutorials-test.py's RUN_TIMEOUT). Linux and
# Windows; only where the web browser component is built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorials_quit_ui_test "app.ui-${selection_ui_platform}-tutorials-quit")
  selection_ui_command_prefix(470)
  add_test(NAME "${tutorials_quit_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" quit
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-quit"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}"
            "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
  set_tests_properties("${tutorials_quit_ui_test}" PROPERTIES TIMEOUT 660 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_quit_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()
