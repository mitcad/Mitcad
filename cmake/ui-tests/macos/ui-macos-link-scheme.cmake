# SPDX-License-Identifier: MIT
# Whether MitCad Cloud links reach this MitCad (mitcad#2450): the shared
# steps of tools/ui-link-scheme-test.sh with a stand-in for NSWorkspace (a
# file in the test's folder; Launch Services is never changed): the start's
# question with links elsewhere, Don't ask again over a restart,
# Preferences › Links' status line and button, Register with nothing
# registered, MitCad Cloud off.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-link-scheme
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-link-scheme-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-link-scheme")
  set_tests_properties(app.ui-macos-link-scheme PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
