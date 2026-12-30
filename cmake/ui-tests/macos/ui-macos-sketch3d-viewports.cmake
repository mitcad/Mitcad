# SPDX-License-Identifier: MIT
# Multiple Viewports of a 3D sketch (mitcad#7663): the shared steps of
# tools/ui-sketch3d-viewports-test.sh in the Qt frontend, Floating and
# Docked.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch3d-viewports
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch3d-viewports-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-sketch3d-viewports")
  set_tests_properties(app.ui-macos-sketch3d-viewports PROPERTIES
    TIMEOUT 540 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
