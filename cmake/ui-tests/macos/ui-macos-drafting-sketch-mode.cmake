# SPDX-License-Identifier: MIT
# Sketch Mode on the Model tab (mitcad#5926, mitcad#6203), the shared
# steps tools/ui-scripts/drafting-sketch-mode.mitcad-ui of
# tools/ui-drafting-sketch-mode-test.sh in the Floating and the Docked
# layout: the Sketch Mode tab and its icons, a line drawn, made horizontal
# and dimensioned, its value edited on the Drafting tab.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-sketch-mode
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-sketch-mode-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-sketch-mode")
  set_tests_properties(app.ui-macos-drafting-sketch-mode PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
