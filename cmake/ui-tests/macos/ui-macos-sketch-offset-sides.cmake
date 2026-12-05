# SPDX-License-Identifier: MIT
# Sketch Offset's Direction (mitcad#3215) and Edit Offset's between One Side
# and a pair (mitcad#3374): the shared steps of
# tools/ui-sketch-offset-sides-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-offset-sides
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-offset-sides-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-sketch-offset-sides")
  set_tests_properties(app.ui-macos-sketch-offset-sides PROPERTIES
    TIMEOUT 480 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
