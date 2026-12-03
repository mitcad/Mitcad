# SPDX-License-Identifier: MIT
# The Start page's MitCad Cloud card's Activity (mitcad#2347): the shared
# steps of tools/ui-start-activity-test.sh against mitcad-cli's stand-in
# service: the newest entries with the unread count, read marks, a click to
# the publication's page and Show All.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-start-activity
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-start-activity-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-start-activity")
  set_tests_properties(app.ui-macos-start-activity PROPERTIES
    TIMEOUT 240 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
