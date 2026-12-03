# SPDX-License-Identifier: MIT
# The Start page's project card (mitcad#2363, mitcad#2387): the shared steps
# of tools/ui-start-project-card-test.sh against mitcad-cli's stand-in
# service: the card of a draft, its tags and description edited in place,
# Publish… and Publish, the card then Published.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-start-project-card
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-start-project-card-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-start-project-card")
  set_tests_properties(app.ui-macos-start-project-card PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
