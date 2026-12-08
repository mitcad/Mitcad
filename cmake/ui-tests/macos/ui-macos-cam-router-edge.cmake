# SPDX-License-Identifier: MIT
# Router Edge Milling (mitcad#2604, mitcad#3737): the shared steps of
# tools/ui-cam-router-edge-test.sh (tools/ui-scripts/cam-router-edge.mitcad-ui)
# in the Qt frontend, run by tools/ui-macos-wood-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cam-router-edge
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-wood-test.sh" cam-router-edge
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-cam-router-edge")
  set_tests_properties(app.ui-macos-cam-router-edge PROPERTIES
    TIMEOUT 720 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
