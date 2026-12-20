# SPDX-License-Identifier: MIT
# Texts, multileaders and text styles of 2D drafting (mitcad#4744): the
# shared steps of tools/ui-drafting-text-test.sh in the Qt frontend: Text,
# Text Style, Multiline Text and Multileader in the in-place editor, and
# Edit Text by a double-click.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-text
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-text-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-text")
  set_tests_properties(app.ui-macos-drafting-text PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
