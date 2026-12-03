# SPDX-License-Identifier: MIT
# The Start page's projects grouped by where they live (mitcad#2336): the
# shared steps of tools/ui-start-groups-test.sh against mitcad-cli's
# stand-in service: the groups, a git project's icon, a cloud folder made
# and renamed, a project moved and moved back by Undo, New Public Project.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-start-groups
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-start-groups-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-start-groups")
  set_tests_properties(app.ui-macos-start-groups PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
