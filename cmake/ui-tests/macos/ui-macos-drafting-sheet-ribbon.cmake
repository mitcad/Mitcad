# SPDX-License-Identifier: MIT
# The Drafting tab beside the Drawing tab on a sheet (mitcad#6208): the
# shared steps of tools/ui-drafting-sheet-ribbon-test.sh in the Qt frontend,
# in the Floating and the Docked layout.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-sheet-ribbon
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-sheet-ribbon-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-sheet-ribbon")
  set_tests_properties(app.ui-macos-drafting-sheet-ribbon PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
