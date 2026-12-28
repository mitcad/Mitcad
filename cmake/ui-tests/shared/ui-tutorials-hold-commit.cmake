# SPDX-License-Identifier: MIT
# A tutorial step that holds the panel's OK (mitcad#3862, GitHub
# mitcad/Mitcad#1316): the page reads Extrude's Distance, Extent and
# Operation (state().panel) before OK; OK and Enter with Join are held
# without a change to the design or its undo history, Esc clears the hold,
# the outline on OK and the callout stay apart after a resize, the page's
# release alone makes nothing and the next OK makes one cut through all. In
# the Floating and the Docked layout, two runs of the application, each
# stopped after 300 s (ui-tutorials-test.py's RUN_TIMEOUT). Linux and
# Windows; only where the web browser component is built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorials_hold_commit_ui_test "app.ui-${selection_ui_platform}-tutorials-hold-commit")
  selection_ui_command_prefix(505)
  add_test(NAME "${tutorials_hold_commit_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" hold-commit
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-hold-commit"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
  set_tests_properties("${tutorials_hold_commit_ui_test}" PROPERTIES TIMEOUT 660 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_hold_commit_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()
