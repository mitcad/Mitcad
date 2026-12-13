# SPDX-License-Identifier: MIT
# Mount Component of a component without its mount setup (mitcad#4533):
# the steps of the Windows test app.ui-windows-build-mount-setup in the Qt
# frontend, with a synthetic profile library fetched from a local git
# repository.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-build-mount-setup
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-build-mount-setup-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-build-mount-setup")
  set_tests_properties(app.ui-macos-build-mount-setup PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
