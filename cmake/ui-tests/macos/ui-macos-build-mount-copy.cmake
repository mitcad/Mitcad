# SPDX-License-Identifier: MIT
# A reopened Mount Component copied to another profile with Shift + click
# on Mount (mitcad#7314): the shared steps of
# tools/ui-scripts/build-mount-copy.mitcad-ui in the Qt frontend, in the
# Docked and the Floating layout, with a synthetic profile and screw.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-build-mount-copy
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-build-mount-copy-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-build-mount-copy")
  set_tests_properties(app.ui-macos-build-mount-copy PROPERTIES
    TIMEOUT 660 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
