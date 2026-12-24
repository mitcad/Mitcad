# SPDX-License-Identifier: MIT
# Asking before keeping a change that moves components off assembly
# constraints that hold now (mitcad#5818): the shared steps of
# tools/ui-constraint-question-test.sh in the Qt frontend, in the Floating
# and the Docked layout.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-constraint-question
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-constraint-question-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-constraint-question")
  set_tests_properties(app.ui-macos-constraint-question PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
