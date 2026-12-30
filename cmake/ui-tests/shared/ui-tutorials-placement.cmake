# SPDX-License-Identifier: MIT
# The tutorial pane's places (mitcad#2367): a tutorial of the test's own
# whose page moves its pane with window.mitcad.place: centred for its
# introduction, at the left, at the right with a step whose Browser row is
# picked there, centred for the review, at the right for the next step; in
# the Floating and the Docked layout, animated, and in the Floating layout
# once more at once with reduced motion; at the right beside an open drawing
# (Floating), in a narrow window under the Drawings card (mitcad#7743). Leave Tutorial in sight in every
# place, the page never loaded again, the pane back at the left when the
# tutorial is left. Three runs of the application, each stopped after 300 s
# (ui-tutorials-test.py's RUN_TIMEOUT). Linux and Windows; only where the
# web browser component is built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorials_placement_ui_test "app.ui-${selection_ui_platform}-tutorials-placement")
  selection_ui_command_prefix(487)
  add_test(NAME "${tutorials_placement_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" placement
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-placement"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
  set_tests_properties("${tutorials_placement_ui_test}" PROPERTIES TIMEOUT 960 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_placement_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()
