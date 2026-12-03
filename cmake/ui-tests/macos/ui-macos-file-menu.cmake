# SPDX-License-Identifier: MIT
# The File menu of mitcad#2628: the shared steps of tools/ui-file-menu-test.sh
# against mitcad-cli's stand-in service: the menu with no project, in a
# MitCad Cloud project (Sync, Open in Browser, Close Project) and in a Local
# project.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-file-menu
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-file-menu-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-file-menu")
  set_tests_properties(app.ui-macos-file-menu PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
