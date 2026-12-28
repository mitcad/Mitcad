# SPDX-License-Identifier: MIT
# The same text-based formula editor and limits acceptance on every platform.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform)
  set(formula_ui_test "app.ui-${selection_ui_platform}-formula-builder")
  selection_ui_command_prefix(220)
  add_test(NAME "${formula_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-formula-builder-test.py"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-formula-builder"
            "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties("${formula_ui_test}" PROPERTIES TIMEOUT 420 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${formula_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()
