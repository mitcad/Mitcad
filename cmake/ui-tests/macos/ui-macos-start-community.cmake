# SPDX-License-Identifier: MIT
# The Start page's Community row (mitcad#2335): the shared steps of
# tools/ui-start-community-test.sh against mitcad-cli's stand-in service:
# the row while MitCad Cloud is on, its cards, chips and search, a card's
# details and Copy to My Projects.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-start-community
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-start-community-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-start-community")
  set_tests_properties(app.ui-macos-start-community PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
