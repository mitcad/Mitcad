# SPDX-License-Identifier: MIT
# A long multiline text panned in the 2D drafting Model tab (mitcad#5321):
# the shared steps of tools/ui-drafting-mtext-pan-test.sh in the Qt
# frontend: a text of 1 000 paragraphs panned down past the window each
# view holds, each frame and view under the test's limit, the text not
# laid out again.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-mtext-pan
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-mtext-pan-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-mtext-pan")
  set_tests_properties(app.ui-macos-drafting-mtext-pan PROPERTIES
    TIMEOUT 400 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
