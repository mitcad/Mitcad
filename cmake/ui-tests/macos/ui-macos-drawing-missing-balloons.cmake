# SPDX-License-Identifier: MIT
# A Bill of Materials' missing balloons (mitcad#3646): the shared steps of
# tools/ui-drawing-missing-balloons-test.sh in the Qt frontend, in the
# Floating and the Docked layout.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drawing-missing-balloons
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drawing-missing-balloons-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drawing-missing-balloons")
  set_tests_properties(app.ui-macos-drawing-missing-balloons PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
