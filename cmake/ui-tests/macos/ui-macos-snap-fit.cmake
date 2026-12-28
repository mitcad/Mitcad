# SPDX-License-Identifier: MIT
# Plastic Feature's Snap Fit (mitcad#6982): the shared steps of
# tools/ui-snap-fit-test.sh in the Qt frontend, Floating and Docked.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-snap-fit
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-snap-fit-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-snap-fit")
  set_tests_properties(app.ui-macos-snap-fit PROPERTIES
    TIMEOUT 540 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
