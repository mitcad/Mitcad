# SPDX-License-Identifier: MIT
# The backgrounds of 2D drafting (mitcad#5227): the shared steps of
# tools/ui-drafting-background-test.sh in the Qt frontend, Preferences
# being the Settings window: a dark model space background and a colored
# paper chosen, the ink and the paper following them, the defaults again.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-background
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-background-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-background")
  set_tests_properties(app.ui-macos-drafting-background PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
