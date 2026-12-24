# SPDX-License-Identifier: MIT
# The body in the orientation cube's place in its appearance colours, kept
# for every design and over restarts until Restore Orientation Cube
# (mitcad#6379): the shared steps of tools/ui-cube-body-kept-test.sh in the Qt
# frontend, in three runs of the application, the second one Docked.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cube-body-kept
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-cube-body-kept-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-cube-body-kept")
  set_tests_properties(app.ui-macos-cube-body-kept PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
