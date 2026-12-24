# SPDX-License-Identifier: MIT
# Sketch Mode's circle, arc, radius and angle on the Model tab
# (mitcad#6203), the shared steps
# tools/ui-scripts/drafting-sketch-mode-curves.mitcad-ui of
# tools/ui-drafting-sketch-mode-curves-test.sh: Equal, a radius and an
# angle, Esc in the middle of a tool, Undo and Redo, saved, opened again
# and the radius edited.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-sketch-mode-curves
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-sketch-mode-curves-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-sketch-mode-curves")
  set_tests_properties(app.ui-macos-drafting-sketch-mode-curves PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
