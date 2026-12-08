# SPDX-License-Identifier: MIT
# Move/Copy's point picks in close-up (mitcad#3544, mitcad#3738): the
# shared steps of tools/ui-move-point-close-up-test.sh in the Qt frontend,
# Floating and Docked, and the cue and the close-up on a light and a dark
# view at the Mac's device pixel ratio, their pictures kept.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-move-point-close-up
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-move-point-close-up-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-move-point-close-up")
  set_tests_properties(app.ui-macos-move-point-close-up PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
