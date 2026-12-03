# SPDX-License-Identifier: MIT
# The Start page's Community found and opened without copying (mitcad#2978):
# the shared steps of tools/ui-start-community-open-test.sh against
# mitcad-cli's stand-in service: Browse Community, a publication's Open
# read-only from the cache, an edit refused, Open Project's Browse
# Community.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-start-community-open
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-start-community-open-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-start-community-open")
  set_tests_properties(app.ui-macos-start-community-open PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
