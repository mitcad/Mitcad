# SPDX-License-Identifier: MIT
# A Tangent between two curves shows a symbol beside each of them
# (mitcad#5894, mitcad#6164): the steps tools/ui-scripts/
# sketch-tangent-pairs.mitcad-ui (shared with the Linux test and
# app.ui-windows-sketch-tangent-pairs) and sketch-tangent-pairs-view.mitcad-ui
# (shared with the Linux test) in the Qt frontend, in the Floating and the
# Docked layout: four runs of the application and one that reads the
# screen's pixel ratio.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-tangent-pairs
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-tangent-pairs-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-tangent-pairs")
  set_tests_properties(app.ui-macos-sketch-tangent-pairs PROPERTIES
    TIMEOUT 1200 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
