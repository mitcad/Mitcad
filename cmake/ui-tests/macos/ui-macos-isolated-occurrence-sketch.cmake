# SPDX-License-Identifier: MIT
# Sketches of a component placed several times, made on an isolated
# occurrence (mitcad#4455, mitcad#4478): the shared steps of
# tools/ui-isolated-occurrence-sketch-test.sh in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-isolated-occurrence-sketch
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-isolated-occurrence-sketch-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-isolated-occurrence-sketch")
  set_tests_properties(app.ui-macos-isolated-occurrence-sketch PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
