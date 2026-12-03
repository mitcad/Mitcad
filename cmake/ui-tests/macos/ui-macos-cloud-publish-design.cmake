# SPDX-License-Identifier: MIT
# Publish Design to MitCad Cloud... (mitcad#2470, mitcad#2480): the shared
# steps of tools/ui-cloud-publish-design-test.sh in the Qt frontend against
# mitcad-cli's stand-in service: one design of a project published as a
# project of its own through the Start page's add card, with tags, the
# stand-in holding it alone with the tags, the local project unchanged.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cloud-publish-design
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-cloud-publish-design-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-cloud-publish-design")
  set_tests_properties(app.ui-macos-cloud-publish-design PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
