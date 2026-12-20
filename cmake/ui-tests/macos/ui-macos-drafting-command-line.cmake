# SPDX-License-Identifier: MIT
# The 2D drafting command line under a drawing's sheet (mitcad#4735): the
# shared steps of tools/ui-drafting-command-line-test.sh in the Qt
# frontend: a user's alias, points, U, Enter, Enter again, Esc and Line's
# option Close typed, each input the model's drafting_command_line on the
# sheet's paper space, each command one undo step.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-command-line
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-command-line-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-command-line")
  set_tests_properties(app.ui-macos-drafting-command-line PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
