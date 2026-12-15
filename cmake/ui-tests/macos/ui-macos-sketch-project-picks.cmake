# SPDX-License-Identifier: MIT
# Project applies each pick at once, and Projection Link (mitcad#3836,
# mitcad#3929): the shared steps of tools/ui-sketch-project-picks-test.sh in
# the Qt frontend with the Settings window, Floating and Docked.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-project-picks
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-project-picks-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-sketch-project-picks")
  set_tests_properties(app.ui-macos-sketch-project-picks PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
