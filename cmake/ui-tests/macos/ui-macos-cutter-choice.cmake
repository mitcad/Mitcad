# SPDX-License-Identifier: MIT
# The Tool choice in Dogbone and Kerf Cuts (mitcad#7226), and what a changed
# library tool does to a feature made with it; the Linux
# test's shared input script (tools/ui-scripts/cutter-choice.mitcad-ui).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cutter-choice
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-cam-libraries-test.sh" cutter-choice
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-cutter-choice")
  set_tests_properties(app.ui-macos-cutter-choice PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
