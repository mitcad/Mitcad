# SPDX-License-Identifier: MIT
# Mount Component's tools (mitcad#4374): the shared steps of
# tools/ui-build-mount-tools-test.sh in the Qt frontend (Source From
# Library..., Bring the Holes Along, Mount Setup), with a synthetic test
# library fetched from a local git repository.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-build-mount-tools
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-build-mount-tools-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-build-mount-tools")
  set_tests_properties(app.ui-macos-build-mount-tools PROPERTIES
    TIMEOUT 480 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
