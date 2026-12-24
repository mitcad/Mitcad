# SPDX-License-Identifier: MIT
# File > Revert (mitcad#6256): Cancel keeps the unsaved changes, Revert shows
# the design as last saved with no undo and no autosave left, a file that
# cannot be read leaves the open design as it is. The shared steps of
# tools/ui-revert-test.sh in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-revert
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-revert-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-revert")
  set_tests_properties(app.ui-macos-revert PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
