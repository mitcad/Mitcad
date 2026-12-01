# SPDX-License-Identifier: MIT
# Gear Drive (mitcad#2608): the shared steps of tools/ui-build-gear-drive-test.sh
# in the Qt frontend, one application per type, on a design of one shaft.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-build-gear-drive
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-build-gear-drive-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-build-gear-drive")
  set_tests_properties(app.ui-macos-build-gear-drive PROPERTIES
    TIMEOUT 1500 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
