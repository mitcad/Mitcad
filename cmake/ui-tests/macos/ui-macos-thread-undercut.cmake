# SPDX-License-Identifier: MIT
# The Undercut controls of Thread and of Hole's tapped threads
# (mitcad#3137, mitcad#3309): the shared steps of
# tools/ui-thread-undercut-test.sh in the Qt frontend, a normal undercut
# on an M6x1 thread at a shoulder and a short recess in an M10x1.5 tapped
# hole, a typed width kept through a size change.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-thread-undercut
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-thread-undercut-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-thread-undercut")
  set_tests_properties(app.ui-macos-thread-undercut PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
