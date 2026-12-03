# SPDX-License-Identifier: MIT
# Move Project to MitCad Cloud... (mitcad#2467, mitcad#2486): the shared
# steps of tools/ui-cloud-move-project-test.sh in the Qt frontend against
# mitcad-cli's stand-in service: a project's design listed on the Start
# page's add card and uploaded with tags, its other files kept on this
# computer, and the band saying where it went.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cloud-move-project
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-cloud-move-project-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-cloud-move-project")
  set_tests_properties(app.ui-macos-cloud-move-project PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
