# SPDX-License-Identifier: MIT
# Mount Component with a round mount face (mitcad#4605): the steps of the
# Windows test app.ui-windows-build-mount-shaft in the Qt frontend, with a
# synthetic profile library fetched from a local git repository.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-build-mount-shaft
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-build-mount-shaft-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-build-mount-shaft")
  set_tests_properties(app.ui-macos-build-mount-shaft PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
