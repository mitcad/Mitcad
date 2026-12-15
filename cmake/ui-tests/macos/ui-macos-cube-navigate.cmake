# SPDX-License-Identifier: MIT
# The orientation cube's Pan and Zoom controls (mitcad#3794, mitcad#3947): the
# shared steps of tools/ui-cube-navigate-test.sh in the Qt frontend, in the
# Floating layout (cube default and moved, Cube Size 75 % to 150 %, Compact
# view) and the Docked one.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cube-navigate
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-cube-navigate-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-cube-navigate")
  set_tests_properties(app.ui-macos-cube-navigate PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
