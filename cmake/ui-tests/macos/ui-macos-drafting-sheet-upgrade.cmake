# SPDX-License-Identifier: MIT
# A sheet of before looks the same after the upgrade (mitcad#4734): the
# shared steps of tools/ui-drafting-sheet-upgrade-test.sh in the Qt
# frontend: the upgraded sheet's and the sheet drawn now's pictures show
# the line and the arc where they lie and are the same.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-sheet-upgrade
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-sheet-upgrade-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-sheet-upgrade")
  set_tests_properties(app.ui-macos-drafting-sheet-upgrade PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
