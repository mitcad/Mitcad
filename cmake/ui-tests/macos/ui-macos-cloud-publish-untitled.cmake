# SPDX-License-Identifier: MIT
# Publish Design to MitCad Cloud... of an untitled design (owner
# 26.11.2026): the shared steps of tools/ui-cloud-publish-untitled-test.sh
# against mitcad-cli's stand-in service: no Save question, the design
# published as the project Hook and saved there.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cloud-publish-untitled
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-cloud-publish-untitled-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-cloud-publish-untitled")
  set_tests_properties(app.ui-macos-cloud-publish-untitled PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
