# SPDX-License-Identifier: MIT
# The drafting command line's input history, U typed, a variable typed and
# Match Properties (mitcad#5228): the shared steps of
# tools/ui-drafting-command-history-test.sh in the Qt frontend: LTSCALE
# typed and changed, a circle drawn, Up recalling C, U undoing the circle
# through the window's Undo, MA copying a line's layer onto another; the
# command history shown and copied (mitcad#5239).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-command-history
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-command-history-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-command-history")
  set_tests_properties(app.ui-macos-drafting-command-history PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
