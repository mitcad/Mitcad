# SPDX-License-Identifier: MIT
# The CNC Libraries window without a design (mitcad#7226): My library and
# Built-in in every tab; the Linux
# test's shared input script (tools/ui-scripts/cam-libraries-no-design.mitcad-ui).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cam-libraries-no-design
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-cam-libraries-test.sh" cam-libraries-no-design
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-cam-libraries-no-design")
  set_tests_properties(app.ui-macos-cam-libraries-no-design PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
