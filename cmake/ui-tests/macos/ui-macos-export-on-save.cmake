# SPDX-License-Identifier: MIT
# Export on Save (mitcad#7241): turned on in the Browser, which saves write
# their files, another folder, a write-protected one and its message, light;
# exports that take long and Exit with Skip, dark; the Linux test's shared
# input scripts in Qt.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-export-on-save
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-export-on-save-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-export-on-save")
  set_tests_properties(app.ui-macos-export-on-save PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
