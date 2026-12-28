# SPDX-License-Identifier: MIT
# The Text tool's settings panel (mitcad#6990): the shared steps of
# tools/ui-sketch-text-panel-test.sh in the Qt frontend, texts added with
# the panel's settings and a frame turned by the text's Angle.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-text-panel
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-text-panel-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-sketch-text-panel")
  set_tests_properties(app.ui-macos-sketch-text-panel PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
