# SPDX-License-Identifier: MIT
# Suggest with AI in MitCad Cloud's publish form (mitcad#2609): the shared
# steps of tools/ui-cloud-publish-suggest-test.sh in the Qt frontend against
# mitcad-cli's stand-in service: no Suggest with AI without a chat agent,
# live MCP's cloud_publish_suggest filling the add card's publish form with
# its note, an unknown category refused, and Publish publishing what was
# filled.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cloud-publish-suggest
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-cloud-publish-suggest-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-cloud-publish-suggest")
  set_tests_properties(app.ui-macos-cloud-publish-suggest PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
