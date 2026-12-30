# SPDX-License-Identifier: MIT
# MitCad's lessons of the example tutorials repository (mitcad#5930,
# mitcad#6104): Drafting, Drawing, Bottom up and Hybrid.
# tutorial-lessons: each started from its card in Help > Tutorials... in
# the Floating and the Docked layout, its page ready at its first part with
# its progress and its first guide step shown; the drafting lesson's pane
# kept beside its drawing, wide and narrow, and back in Design, and gone once
# the lesson is left (mitcad#7743); the drawing lesson's bracket
# opened and read by its page, then continued from its card at the part it
# was left at; a checkpoint's check answered in words. Two runs of the
# application.
# tutorial-lesson-<lesson>: that lesson followed to its last part in the
# Floating layout, its results checked. One run of the application.
# A run is stopped after 300 s (ui-tutorials-test.py's RUN_TIMEOUT). Linux
# and Windows; only where the web browser component is built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorial_lessons_ui_test "app.ui-${selection_ui_platform}-tutorial-lessons")
  selection_ui_command_prefix(517)
  add_test(NAME "${tutorial_lessons_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorial-lessons-test.py"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorial-lessons"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}"
            "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
  set_tests_properties("${tutorial_lessons_ui_test}" PROPERTIES TIMEOUT 660 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorial_lessons_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
  set(tutorial_lesson_display 521)
  foreach(lesson drafting-2d drawing-part assembly-bottom-up assembly-hybrid)
    set(tutorial_lesson_ui_test "app.ui-${selection_ui_platform}-tutorial-lesson-${lesson}")
    selection_ui_command_prefix(${tutorial_lesson_display})
    add_test(NAME "${tutorial_lesson_ui_test}"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-tutorial-lessons-test.py" walk ${lesson}
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorial-lesson-${lesson}"
              "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}"
              "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
    set_tests_properties("${tutorial_lesson_ui_test}" PROPERTIES TIMEOUT 360 ${selection_ui_alone}
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
    if(selection_ui_platform STREQUAL "linux")
      set_property(TEST "${tutorial_lesson_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
    endif()
    math(EXPR tutorial_lesson_display "${tutorial_lesson_display} + 4")
  endforeach()
endif()
