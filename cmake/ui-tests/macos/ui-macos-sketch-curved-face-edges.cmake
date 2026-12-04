# SPDX-License-Identifier: MIT
# The face's own edges in sketches on a cylinder's and a cone's side
# (mitcad#3324): the steps tools/ui-scripts/sketch-curved-face-edges.mitcad-ui
# shares with tools/ui-sketch-curved-face-edges-test.sh, in the Qt frontend,
# and the saved design checked by mitcad-cli.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-curved-face-edges
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-curved-face-edges-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-curved-face-edges")
  set_tests_properties(app.ui-macos-sketch-curved-face-edges PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
