# SPDX-License-Identifier: MIT
# A click on a dimension of the edited sketch puts its parameter's name into
# the value field of a sketch command's panel that has the keyboard
# (mitcad#5999): the steps tools/ui-scripts/sketch-dimension-insert.mitcad-ui
# shares with the Linux test and app.ui-windows-sketch-dimension-insert, in
# the Qt frontend, Floating and Docked.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-dimension-insert
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-dimension-insert-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-dimension-insert")
  set_tests_properties(app.ui-macos-sketch-dimension-insert PROPERTIES
    TIMEOUT 660 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
