# SPDX-License-Identifier: MIT
# Exposed sketch curves drawn solid in the core profile (mitcad#3035, GitHub
# mitcad/Mitcad#1043): the shared steps of tools/ui-sketch-solid-edges-test.sh
# in the Qt frontend, each edge of two fully constrained rectangles read from
# the view's pixels over its halo, in the 3D view, while edited and after
# Finish Sketch (OCCT port patch 1840's wide-line quads at the line's depth).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-solid-edges
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-solid-edges-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-sketch-solid-edges")
  set_tests_properties(app.ui-macos-sketch-solid-edges PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
