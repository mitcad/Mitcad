# SPDX-License-Identifier: MIT
# Write Block of 2D drafting (mitcad#5223): the shared steps of
# tools/ui-drafting-wblock-test.sh in the Qt frontend: the Drawing tab's
# Write Block… runs the command line's steps, a line written as objects
# with Convert to block, the file chosen in the save dialog, and the file
# inserted into another drawing.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-wblock
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-wblock-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-wblock")
  set_tests_properties(app.ui-macos-drafting-wblock PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
