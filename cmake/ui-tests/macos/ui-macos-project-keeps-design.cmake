# SPDX-License-Identifier: MIT
# Making a project keeps the open design (mitcad#2461): the shared steps of
# tools/ui-project-keeps-design-test.sh in the Qt frontend, a loose design
# open, New Project opening the project in a new tab.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-project-keeps-design
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-project-keeps-design-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-project-keeps-design")
  set_tests_properties(app.ui-macos-project-keeps-design PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
