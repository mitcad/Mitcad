# SPDX-License-Identifier: MIT
# A tutorial page's demonstration on a command panel's input scrolled out of
# view (mitcad#3841, follow-up of mitcad#3801): the page's step on
# Extrude's Operation, below the panel's page in a low window, brings the
# field into view once and its demonstration plays on it; scrolled out of
# the page's view by the learner, the demonstration waits with no frame
# drawn and does not end; scrolled back, it plays on the field again. In the
# Floating and the Docked layout, two runs of the application, each stopped
# after 300 s (ui-tutorials-test.py's RUN_TIMEOUT). Linux and Windows; only
# where the web browser component is built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorials_input_hint_ui_test "app.ui-${selection_ui_platform}-tutorials-input-hint")
  selection_ui_command_prefix(501)
  add_test(NAME "${tutorials_input_hint_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" input-hint
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-input-hint"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
  set_tests_properties("${tutorials_input_hint_ui_test}" PROPERTIES TIMEOUT 660 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_input_hint_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()
