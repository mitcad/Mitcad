# SPDX-License-Identifier: MIT
# Publish to Library to MitCad Cloud (mitcad#2907): the shared steps of
# tools/ui-publish-library-cloud-test.sh in the Qt frontend against
# mitcad-cli's stand-in service: the design published to a new library made
# in the documents folder and sent for review, the git section closed until
# opened, a second publication raising the library's version by itself.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-publish-library-cloud
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-publish-library-cloud-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-publish-library-cloud")
  set_tests_properties(app.ui-macos-publish-library-cloud PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
