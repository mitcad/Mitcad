# SPDX-License-Identifier: MIT
# V-Carve's text and whole sketches (mitcad#5836): the shared steps of
# tools/ui-cam-v-carve-test.sh (tools/ui-scripts/cam-v-carve.mitcad-ui) in
# the Qt frontend, run by tools/ui-macos-wood-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cam-v-carve
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-wood-test.sh" cam-v-carve
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-cam-v-carve")
  set_tests_properties(app.ui-macos-cam-v-carve PROPERTIES
    TIMEOUT 720 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
