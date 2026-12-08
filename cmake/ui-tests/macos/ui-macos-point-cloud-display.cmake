# SPDX-License-Identifier: MIT
# Point Cloud Display (mitcad#3533): the shared steps of
# tools/ui-point-cloud-display-test.sh in the Qt frontend, a cloud's look
# and its clip by a box, a face, an origin plane, an inclined plane and a
# placed component's sketch plane, turned off and on from the Browser.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-point-cloud-display
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-point-cloud-display-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-point-cloud-display")
  set_tests_properties(app.ui-macos-point-cloud-display PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
