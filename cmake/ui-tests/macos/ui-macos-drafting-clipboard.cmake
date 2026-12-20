# SPDX-License-Identifier: MIT
# Measure and the clipboard of 2D drafting (mitcad#4750): the shared steps
# of tools/ui-drafting-clipboard-test.sh in the Qt frontend: Distance's
# report, CopyBase of a line picked on Drawing1's sheet, PasteClip into
# Drawing2.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-clipboard
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-clipboard-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-clipboard")
  set_tests_properties(app.ui-macos-drafting-clipboard PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
