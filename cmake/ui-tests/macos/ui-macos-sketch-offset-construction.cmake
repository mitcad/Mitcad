# SPDX-License-Identifier: MIT
# Sketch Offset's Maintain Source Construction Mode (mitcad#3835,
# mitcad#3949): the shared steps of
# tools/ui-sketch-offset-construction-test.sh in the Qt frontend, Floating
# from fresh settings, Docked after a restart and Floating again, the check
# kept by OK and not by Cancel.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-offset-construction
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-offset-construction-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-sketch-offset-construction")
  set_tests_properties(app.ui-macos-sketch-offset-construction PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
