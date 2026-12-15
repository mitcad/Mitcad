# SPDX-License-Identifier: MIT
# A mount copied with an array from the UI (mitcad#4606): the shared steps
# of tools/ui-scripts/build-mount-array.mitcad-ui in the Qt frontend, on the
# Mount Component test's design and synthetic profile library.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-build-mount-array
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-build-mount-array-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-build-mount-array")
  set_tests_properties(app.ui-macos-build-mount-array PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
