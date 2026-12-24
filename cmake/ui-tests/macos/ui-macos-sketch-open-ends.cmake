# SPDX-License-Identifier: MIT
# The Sketch Palette's Show Open Ends (mitcad#5753, mitcad#5875): the marks
# and the count through edits, Undo and Redo, the steps
# tools/ui-scripts/sketch-open-ends.mitcad-ui shares with the Linux test and
# app.ui-windows-sketch-open-ends, in the Qt frontend; then its row whole in
# a 1024 x 768 window. In the Floating and the Docked layout.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-open-ends
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-open-ends-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-open-ends")
  set_tests_properties(app.ui-macos-sketch-open-ends PROPERTIES
    TIMEOUT 1260 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
