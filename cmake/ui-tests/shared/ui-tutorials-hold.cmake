# SPDX-License-Identifier: MIT
# A tutorial step with hold (mitcad#2368): done while the rectangle tool is
# open, the page hears it once; clicks in the view add no geometry and a
# command is refused during the hold; the page's next step releases it and
# its rectangle is drawn; Leave Tutorial during the hold frees all input.
# One run of the application, stopped after 300 s (ui-tutorials-test.py's
# RUN_TIMEOUT). Linux and Windows; only where the web browser component is
# built. Labelled node-only (mitcad#7279, mitcad#5268): on the machine of the
# check runs, which compiles the next bundle meanwhile (a load of 0.96 to
# 0.98), it took 23 to 56 s with the same CPU time as on a cluster node (18 s),
# where it took 14 to 24 s. In a run with cluster nodes it waits for a node.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorials_hold_ui_test "app.ui-${selection_ui_platform}-tutorials-hold")
  selection_ui_command_prefix(480)
  add_test(NAME "${tutorials_hold_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" hold
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-hold"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
  set_tests_properties("${tutorials_hold_ui_test}" PROPERTIES TIMEOUT 360 ${selection_ui_alone}
    LABELS node-only ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_hold_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()
