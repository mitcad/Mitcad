# SPDX-License-Identifier: MIT
# Rich multiline texts of 2D drafting (mitcad#5222): the shared steps of
# tools/ui-drafting-mtext-rich-test.sh in the Qt frontend: Multiline Text in
# two columns with a list and a stack in the in-place editor, edited shown
# formatted, and a masked text over a line.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-mtext-rich
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-mtext-rich-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-mtext-rich")
  set_tests_properties(app.ui-macos-drafting-mtext-rich PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
