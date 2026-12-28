# SPDX-License-Identifier: MIT
# A tutorial replaced or left while its page is being made (mitcad#5139,
# MitCad Cloud feedback report 1977): a tutorial started and, at once, a
# second one over it while the first one's browser is made and its page
# loads; the second one left with its page shown; the first one started
# again and left at once. Each closed tutorial page's private request
# context is let go once, CEF ends at the quit with no browser left open or
# being made, exit code 0, no fatal check of the browser component. One run
# of the application, stopped after 300 s (ui-tutorials-test.py's
# RUN_TIMEOUT). Linux and Windows; only where the web browser component is
# built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorials_reopen_ui_test "app.ui-${selection_ui_platform}-tutorials-reopen")
  selection_ui_command_prefix(513)
  add_test(NAME "${tutorials_reopen_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" reopen
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-reopen"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
  set_tests_properties("${tutorials_reopen_ui_test}" PROPERTIES TIMEOUT 360 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_reopen_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()
