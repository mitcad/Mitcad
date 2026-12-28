# SPDX-License-Identifier: MIT
# A project's Storage as one control (mitcad#2628): the shared steps of
# tools/ui-project-storage-test.sh in the Qt frontend against mitcad-cli's
# stand-in service: Local and Git while MitCad Cloud is off, MitCad Cloud too
# once it is on, in New Project and Project Settings, and the storage change
# Local -> MitCad Cloud asking for the move.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-project-storage
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-project-storage-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-project-storage")
  set_tests_properties(app.ui-macos-project-storage PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
