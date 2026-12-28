# SPDX-License-Identifier: MIT
# The example tutorial opened over the Start page (mitcad#2168): at
# launch, after the last design closed and over a modified design, in the
# Floating and the Docked layout; each time the page's Tutorials button
# shows its card and its Start starts it (mitcad#2346) in an empty design
# of its own, its card In progress (Done over the modified design), and it
# is done to its end. Six
# runs of the application, each stopped after
# 300 s (ui-tutorials-test.py's RUN_TIMEOUT, the macOS wrapper's
# UI_TIMEOUT): the test's TIMEOUT leaves room for all six at that length
# and the example's preparation, so that a run that hangs is reported with
# its log before CTest kills the test (mitcad#2311).
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser)
  set(tutorials_start_ui_test "app.ui-${selection_ui_platform}-tutorials-start-page")
  if(APPLE)
    add_test(NAME "${tutorials_start_ui_test}"
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-tutorials-start-page-test.sh"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-macos-tutorials-start-page" "${selection_ui_web_browser}"
              "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
  else()
    selection_ui_command_prefix(450)
    add_test(NAME "${tutorials_start_ui_test}"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" start-page
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-start-page"
              "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}"
              "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
  endif()
  set_tests_properties("${tutorials_start_ui_test}" PROPERTIES TIMEOUT 1860 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_start_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()
