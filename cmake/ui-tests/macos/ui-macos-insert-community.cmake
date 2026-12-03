# SPDX-License-Identifier: MIT
# Insert from Community (mitcad#2360): the shared steps of
# tools/ui-insert-community-test.sh against mitcad-cli's stand-in service:
# Browse Components' MitCad Cloud tab while MitCad Cloud is on, Show drafts,
# the search, Insert with the part's license and attribution in its
# properties, again from the cache.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-insert-community
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-insert-community-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-insert-community")
  set_tests_properties(app.ui-macos-insert-community PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
