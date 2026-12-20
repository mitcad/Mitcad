# SPDX-License-Identifier: MIT
# The 2D drafting modify commands (mitcad#4741): the shared steps of
# tools/ui-drafting-modify-test.sh in the Qt frontend: Move and Rotate of a
# line selected by a click on the sheet, a polar Array of a circle, and the
# sheet's picture.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-modify
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-modify-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-modify")
  set_tests_properties(app.ui-macos-drafting-modify PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
