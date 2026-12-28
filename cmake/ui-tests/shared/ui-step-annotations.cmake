# SPDX-License-Identifier: MIT
# The annotations of STEP AP242 files (mitcad#7236): the Export dialog's
# option by the file's schema, an export, an import with its question and
# its report, in the light and the dark theme.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform)
  set(step_annotations_ui_test "app.ui-${selection_ui_platform}-step-annotations")
  if(APPLE)
    add_test(NAME "${step_annotations_ui_test}"
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-step-annotations-test.sh"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-macos-step-annotations")
  else()
    selection_ui_command_prefix(620)
    add_test(NAME "${step_annotations_ui_test}"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-step-annotations-test.py"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-step-annotations"
              "$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
  set_tests_properties("${step_annotations_ui_test}" PROPERTIES TIMEOUT 240 SKIP_RETURN_CODE 77
    ${selection_ui_alone} ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${step_annotations_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()
