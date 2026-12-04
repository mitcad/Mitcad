# SPDX-License-Identifier: MIT
# Preferences › Sketch › Apply Fit on sketch edit and Fit zoom
# (mitcad#3214): the steps tools/ui-scripts/sketch-fit-on-edit.mitcad-ui and
# sketch-fit-on-edit-restart.mitcad-ui share with the Linux test, in the Qt
# frontend with the Settings window, Floating then Docked.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-fit-on-edit
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-fit-on-edit-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-fit-on-edit")
  set_tests_properties(app.ui-macos-sketch-fit-on-edit PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
