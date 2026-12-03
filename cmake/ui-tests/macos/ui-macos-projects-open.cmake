# SPDX-License-Identifier: MIT
# The Projects panel lists the open projects only (mitcad#2469): the shared
# steps of tools/ui-projects-open-test.sh in the Qt frontend, two projects
# open in two tabs, a loose design, the last design of a project closed.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-projects-open
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-projects-open-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-projects-open")
  set_tests_properties(app.ui-macos-projects-open PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
