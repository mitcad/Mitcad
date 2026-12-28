# SPDX-License-Identifier: MIT
# Place Component's Mount Frame on Automatic takes the end that fits
# (mitcad#7310): the shared steps of tools/ui-mount-frame-choice-test.sh in
# the Qt frontend, with a synthetic library fetched from a local git
# repository.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-mount-frame-choice
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-mount-frame-choice-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-mount-frame-choice")
  set_tests_properties(app.ui-macos-mount-frame-choice PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
