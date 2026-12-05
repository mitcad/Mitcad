# SPDX-License-Identifier: MIT
# The document tabs while a design is lent to Edit in Place (mitcad#3411,
# mitcad#3463): the lent part's tab, the holder's tab, Show holder.mitcad
# and both tabs' × with Continue Editing, Floating and Docked at two window
# sizes, then in windows of their own. The shared steps of
# tools/ui-edit-in-place-tabs-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-edit-in-place-tabs
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-edit-in-place-tabs-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-edit-in-place-tabs")
  set_tests_properties(app.ui-macos-edit-in-place-tabs PROPERTIES
    TIMEOUT 1200 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
