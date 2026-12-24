# SPDX-License-Identifier: MIT
# Edit Sketch of a component that only a joint after its sketch places
# (mitcad#6125): the shared steps of
# tools/ui-jointed-component-sketch-test.sh in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-jointed-component-sketch
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-jointed-component-sketch-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-jointed-component-sketch")
  set_tests_properties(app.ui-macos-jointed-component-sketch PROPERTIES
    TIMEOUT 240 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
