# SPDX-License-Identifier: MIT
# The CNC Libraries window (mitcad#7226): its six tabs by place, a design's
# tool marked and given back, items copied to the project; the Linux
# test's shared input script (tools/ui-scripts/cam-libraries.mitcad-ui).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cam-libraries
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-cam-libraries-test.sh" cam-libraries
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-cam-libraries")
  set_tests_properties(app.ui-macos-cam-libraries PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
