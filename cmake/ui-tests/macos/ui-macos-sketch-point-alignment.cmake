# SPDX-License-Identifier: MIT
# Resting the pointer on a sketch point acquires it for its alignment guides
# (mitcad#4282, mitcad#5755, mitcad#5775): the steps
# tools/ui-scripts/sketch-point-alignment.mitcad-ui shares with the Linux
# test and app.ui-windows-sketch-point-alignment, in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-point-alignment
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-point-alignment-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-point-alignment")
  set_tests_properties(app.ui-macos-sketch-point-alignment PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
