# SPDX-License-Identifier: MIT
# Shape fonts and their substitution (mitcad#4903): the shared steps of
# tools/ui-drafting-fonts-test.sh in the Qt frontend: a drawing's fonts
# substituted or not found reported once in one warning, whose row in the
# message history opens Font Substitutions.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-fonts
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-fonts-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-fonts")
  set_tests_properties(app.ui-macos-drafting-fonts PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
