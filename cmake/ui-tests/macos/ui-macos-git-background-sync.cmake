# SPDX-License-Identifier: MIT
# Git projects follow their remote by themselves (mitcad#2348): the shared
# steps of tools/ui-git-background-sync-test.sh in the Qt frontend, clones
# of a local bare repository; a clone that is not open takes a newer version
# in the background, one with a change not recorded keeps its mark, and the
# open project with an unsaved design does not take it.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-git-background-sync
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-git-background-sync-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-git-background-sync")
  set_tests_properties(app.ui-macos-git-background-sync PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
