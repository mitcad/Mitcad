# SPDX-License-Identifier: MIT
# The tutorials' hints (mitcad#2366, docs/tutorials.md "Demonstrations"): a
# tutorial of the test's own reads the learner's keys and navigation gestures
# (the run's settings choose Alt + left to orbit), the mouse's and the
# trackpad's each on its own, and again after the scheme and View Front's
# key changed while it runs (mitcad#2439); on a Browser-row step its
# page plays its demonstration (its own pictures of a mouse) over the row
# after a delay of its own, a click held back on the timeline reaches the
# page as `held` and starts the hint at once, the page stops it, and only
# the learner's own click on the row, through the playing demonstration,
# completes the step; an orbit step's demonstration shows the configured
# gesture with its modifier until Leave Tutorial ends it. One run of the
# application, stopped after 300 s (ui-tutorials-test.py's RUN_TIMEOUT).
# Linux and Windows; only where the web browser component is built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorials_hints_ui_test "app.ui-${selection_ui_platform}-tutorials-hints")
  selection_ui_command_prefix(493)
  add_test(NAME "${tutorials_hints_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" hints
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-hints"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
  set_tests_properties("${tutorials_hints_ui_test}" PROPERTIES TIMEOUT 420 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_hints_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()
