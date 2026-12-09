# SPDX-License-Identifier: MIT
# Acknowledge Warning in the Sketch Palette (mitcad#3956): the shared steps
# of tools/ui-sketch-acknowledge-warning-test.sh in the Qt frontend, a
# sketch's warning acknowledged and shown again from the palette in Edit
# Sketch, with Undo, Redo and Cancel Sketch.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-acknowledge-warning
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-acknowledge-warning-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-sketch-acknowledge-warning")
  set_tests_properties(app.ui-macos-sketch-acknowledge-warning PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
